use super::*;
use crate::app::render::compute_spreads;
use crate::dom::set_class;

/// Минимальный горизонтальный сдвиг свайпа (px).
const SWIPE_MIN_DX: f64 = 40.0;
/// Свайп засчитывается, только если |dx| > |dy| * ratio (дрожание пальца по вертикали).
const SWIPE_AXIS_RATIO: f64 = 1.15;
/// Доля ширины сцены слева/справа под тап-листание.
const STAGE_EDGE_ZONE: f64 = 0.25;
/// Цели, по которым тап/свайп сцены не обрабатывается.
const STAGE_GESTURE_IGNORE: &str = "button, a, input, textarea, select, label, \
    .chapter-end, .feed-end-page, .chrome-hotspot, .horiz-scroll, .comments-panel, \
    .settings-pop, .chapters-sheet, .mr-top";

const COMMENTS_EDGE_TRIGGER_PX: f64 = 18.0;
/// Порог свайпа вниз по шторке комментариев для её закрытия (px).
const SHEET_CLOSE_SWIPE_PX: f64 = 64.0;
/// Вертикальный свайп для показа/скрытия шапки в Single (Fit::Height) и Double.
const CHROME_SWIPE_MIN_DY: f64 = 55.0;
const CHROME_SWIPE_AXIS_RATIO: f64 = 1.3;
/// Верхняя системная зона (px), в которой свайп вниз не перехватывается.
const CHROME_SWIPE_TOP_SAFE_PX: f64 = 48.0;

impl ReaderApp {
    pub fn container_width(&self) -> i32 {
        let width = self.host.client_width();
        if width > 0 {
            width
        } else {
            dom::window()
                .inner_width()
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(1280.0) as i32
        }
    }

    pub fn container_size(&self) -> (f64, f64) {
        let app_rect = self.dom.app.get_bounding_client_rect();
        let (mut w, mut h) = (app_rect.width(), app_rect.height());
        if w <= 0.0 || h <= 0.0 {
            let host_rect = self.host.get_bounding_client_rect();
            if w <= 0.0 {
                w = host_rect.width();
            }
            if h <= 0.0 {
                h = host_rect.height();
            }
        }
        let win_w = dom::window()
            .inner_width()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(1280.0);
        let win_h = dom::window()
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(900.0);
        if w <= 0.0 {
            w = win_w;
        }
        if h <= 0.0 {
            h = win_h;
        } else if win_h > 0.0 {
            // Учитываем случай, когда :host ограничен min-height: 480px,
            // а реальное окно короче (например, альбомный телефон ~930x410).
            h = h.min(win_h);
        }
        (w, h)
    }

    pub fn can_use_double(&self) -> bool {
        let (width, height) = self.container_size();
        width > 680.0 && height >= 560.0
    }

    pub fn is_tablet_auto_spread_eligible(&self) -> bool {
        if !self.is_touch_ui() {
            return false;
        }
        let (width, height) = self.container_size();
        width.max(height) >= 820.0 && width.min(height) >= 560.0
    }

    pub fn should_auto_spread(&self) -> bool {
        if !self.is_touch_ui()
            || !self.auto_tablet_spread
            || self.double_paused_for_comments
            || !self.can_use_double()
        {
            return false;
        }
        let (width, height) = self.container_size();
        width >= 820.0 && width > height
    }

    pub fn is_phone_touch(&self) -> bool {
        self.is_touch_ui() && !self.can_use_double()
    }

    pub fn is_touch_portrait(&self) -> bool {
        if !self.is_touch_ui() {
            return false;
        }
        let (width, height) = self.container_size();
        !self.can_use_double() || height >= width
    }

    pub fn is_tablet_landscape(&self) -> bool {
        if !self.is_touch_ui() || !self.can_use_double() {
            return false;
        }
        let (width, height) = self.container_size();
        width >= 820.0 && width > height
    }

    pub fn should_block_ghost_chrome_click(&self) -> bool {
        if self.chrome_hidden {
            return true;
        }
        self.chrome_revealed_at_ms > 0.0 && js_sys::Date::now() - self.chrome_revealed_at_ms < 420.0
    }

    fn fullscreen_supported(&self) -> bool {
        document().fullscreen_enabled()
    }

    fn is_fullscreen(&self) -> bool {
        document().fullscreen_element().is_some()
    }

    pub fn refresh_fullscreen_ui(&self) {
        let show = self.is_tablet_landscape() && self.fullscreen_supported();
        set_hidden(&self.dom.fullscreen_btn, !show);
        if !show {
            return;
        }
        let active = self.is_fullscreen();
        let label = if active {
            "Выйти из полного экрана"
        } else {
            "На весь экран"
        };
        let _ = self
            .dom
            .fullscreen_btn
            .set_attribute("aria-pressed", if active { "true" } else { "false" });
        let _ = self.dom.fullscreen_btn.set_attribute("title", label);
        let _ = self.dom.fullscreen_btn.set_attribute("aria-label", label);
        self.dom.fullscreen_btn.set_inner_html(if active {
            icons::icon("minimize")
        } else {
            icons::icon("maximize")
        });
    }

    pub fn toggle_fullscreen(&mut self) {
        if !self.fullscreen_supported() {
            return;
        }
        if self.is_fullscreen() {
            document().exit_fullscreen();
        } else {
            let _ = self.host.request_fullscreen();
        }
        self.refresh_fullscreen_ui();
    }

    pub fn can_pinch_zoom(&self) -> bool {
        if !self.is_touch_ui() || self.end_screen {
            return false;
        }
        match self.mode {
            Mode::Single => !self.is_flow_layout() && self.effective_fit() != Fit::Original,
            Mode::Double => true,
            Mode::Feed => false,
        }
    }

    fn active_single_img(&self) -> Option<&web_sys::HtmlImageElement> {
        let idx = self
            .single_active
            .min(self.dom.single_imgs.len().saturating_sub(1));
        self.dom.single_imgs.get(idx)
    }

    fn active_spread_el(&self) -> Option<HtmlElement> {
        let idx = self
            .spread_active
            .min(self.dom.spread_layers.len().saturating_sub(1));
        self.dom
            .spread_layers
            .get(idx)?
            .query_selector(".spread")
            .ok()
            .flatten()
            .and_then(|el| el.dyn_into::<HtmlElement>().ok())
    }

    fn zoom_viewport_rect(&self) -> web_sys::DomRect {
        if self.mode == Mode::Double {
            self.dom.double_view.get_bounding_client_rect()
        } else {
            self.active_single_viewport().get_bounding_client_rect()
        }
    }

    /// Возвращает `(ren_w, ren_h, max_scale)` для активного изображения или разворота.
    fn zoom_content_bounds(&self) -> (f64, f64, f64) {
        if self.mode == Mode::Double {
            let Some(spread) = self.active_spread_el() else {
                return (0.0, 0.0, 1.0);
            };
            let imgs: Vec<web_sys::HtmlImageElement> = qsa(&spread, ".spread-img")
                .into_iter()
                .filter_map(|el| el.dyn_into::<web_sys::HtmlImageElement>().ok())
                .collect();
            if imgs.is_empty() {
                return (0.0, 0.0, 1.0);
            }
            let mut ren_w = 0.0f64;
            let mut ren_h = 0.0f64;
            let mut max_scale = 1.0f64;
            for img in imgs {
                let nat_w = img.natural_width() as f64;
                let nat_h = img.natural_height() as f64;
                let box_w = img.client_width() as f64;
                let box_h = img.client_height() as f64;
                let (rw, rh, ms) = contain_zoom_bounds(nat_w, nat_h, box_w, box_h);
                ren_w += rw;
                ren_h = ren_h.max(rh);
                max_scale = max_scale.max(ms);
            }
            return (ren_w, ren_h, max_scale);
        }
        let Some(img) = self.active_single_img() else {
            return (0.0, 0.0, 1.0);
        };
        let nat_w = img.natural_width() as f64;
        let nat_h = img.natural_height() as f64;
        let box_w = img.client_width() as f64;
        let box_h = img.client_height() as f64;
        contain_zoom_bounds(nat_w, nat_h, box_w, box_h)
    }

    fn max_zoom_scale(&self) -> f64 {
        self.zoom_content_bounds().2
    }

    fn clamp_zoom_translation(&mut self) {
        if self.zoom_scale <= 1.01 {
            self.zoom_scale = 1.0;
            self.zoom_tx = 0.0;
            self.zoom_ty = 0.0;
            return;
        }
        let (ren_w, ren_h, _) = self.zoom_content_bounds();
        if ren_w <= 0.0 || ren_h <= 0.0 {
            self.zoom_tx = 0.0;
            self.zoom_ty = 0.0;
            return;
        }
        let vp_rect = self.zoom_viewport_rect();
        let max_tx = ((ren_w * self.zoom_scale - vp_rect.width()) * 0.5).max(0.0);
        let max_ty = ((ren_h * self.zoom_scale - vp_rect.height()) * 0.5).max(0.0);
        self.zoom_tx = self.zoom_tx.clamp(-max_tx, max_tx);
        self.zoom_ty = self.zoom_ty.clamp(-max_ty, max_ty);
    }

    fn apply_zoom_transform(&self) {
        let zoomed = self.zoom_scale > 1.01;
        let transform = format!(
            "translate3d({:.1}px, {:.1}px, 0) scale({:.4})",
            self.zoom_tx, self.zoom_ty, self.zoom_scale
        );
        set_class(&self.dom.app, "is-zoomed", zoomed);
        for (idx, img) in self.dom.single_imgs.iter().enumerate() {
            let style = img.style();
            if zoomed && self.mode == Mode::Single && idx == self.single_active {
                let _ = style.set_property("transform-origin", "center center");
                let _ = style.set_property("transform", &transform);
            } else {
                let _ = style.remove_property("transform");
                let _ = style.remove_property("transform-origin");
            }
        }
        for (idx, layer) in self.dom.spread_layers.iter().enumerate() {
            if let Ok(Some(el)) = layer.query_selector(".spread") {
                if let Ok(spread) = el.dyn_into::<HtmlElement>() {
                    let style = spread.style();
                    if zoomed && self.mode == Mode::Double && idx == self.spread_active {
                        let _ = style.set_property("transform-origin", "center center");
                        let _ = style.set_property("transform", &transform);
                    } else {
                        let _ = style.remove_property("transform");
                        let _ = style.remove_property("transform-origin");
                    }
                }
            }
        }
    }

    pub fn reset_zoom(&mut self) {
        self.pinch_start_dist = 0.0;
        self.pan_active = false;
        if self.zoom_scale == 1.0 && self.zoom_tx == 0.0 && self.zoom_ty == 0.0 {
            return;
        }
        self.zoom_scale = 1.0;
        self.zoom_tx = 0.0;
        self.zoom_ty = 0.0;
        self.apply_zoom_transform();
    }

    fn set_input_is_touch(&mut self, is_touch: bool) {
        if self.last_pointer_touch == is_touch {
            return;
        }
        self.last_pointer_touch = is_touch;
        let effective_touch = self.is_touch_ui();
        set_class(&self.dom.app, "is-touch", effective_touch);
        if !self.sync_tablet_auto_spread() {
            self.refresh_controls();
        }
    }

    pub fn sync_tablet_auto_spread(&mut self) -> bool {
        if !self.is_tablet_landscape() {
            self.double_paused_for_comments = false;
        }
        if self.manifest.is_none() {
            if self.mode == Mode::Double && !self.can_use_double() {
                self.mode = Mode::Single;
                self.refresh_shell_classes();
                self.refresh_controls();
                return true;
            }
            return false;
        }
        if !self.can_use_double() && self.mode == Mode::Double {
            self.switch_mode(Mode::Single, true);
            self.show_toast("Узкий экран: открыт одностраничный режим");
            return true;
        }
        if !self.is_touch_ui() || self.mode == Mode::Feed {
            return false;
        }
        let want_double = self.should_auto_spread();
        if want_double && self.mode == Mode::Single {
            self.switch_mode(Mode::Double, true);
            return true;
        }
        if !want_double && self.mode == Mode::Double {
            self.switch_mode(Mode::Single, true);
            return true;
        }
        false
    }

    pub fn set_mode_user(&mut self, mode: Mode) {
        self.explicit_mode = Some(mode);
        self.double_paused_for_comments = false;
        let effective = if self.is_touch_ui() && mode == Mode::Single && self.should_auto_spread() {
            Mode::Double
        } else {
            mode
        };
        if self.mode == effective {
            return;
        }
        self.switch_mode(effective, false);
    }

    pub fn switch_mode(&mut self, new_mode: Mode, initial: bool) {
        if self.manifest.is_none() {
            self.mode = if new_mode == Mode::Double && !self.can_use_double() {
                Mode::Single
            } else if self.is_touch_ui() && new_mode != Mode::Feed {
                if self.should_auto_spread() {
                    Mode::Double
                } else {
                    Mode::Single
                }
            } else {
                new_mode
            };
            self.refresh_shell_classes();
            self.refresh_controls();
            return;
        }
        let old_mode = self.mode;
        let mut target = new_mode;
        if target == Mode::Double && !self.can_use_double() {
            target = Mode::Single;
            if !initial {
                self.show_toast("Узкий экран: открыт одностраничный режим");
            }
        } else if self.is_touch_ui() && target != Mode::Feed {
            target = if self.should_auto_spread() {
                Mode::Double
            } else {
                Mode::Single
            };
        }
        if target == Mode::Double {
            self.cancel_single_animation();
            self.cancel_sheet_anim();
            self.save_comments_scroll();
            if old_mode != Mode::Double {
                self.double_entry_page = self.current_page;
            }
            self.spread_index = self.spread_index_for_page(self.current_page);
            self.end_screen = false;
        } else {
            if old_mode == Mode::Double {
                self.cancel_spread_animation();
            }
            if old_mode == Mode::Single && target != Mode::Single {
                self.cancel_single_animation();
            }
            self.chrome_timer = None;
            self.chrome_token = self.chrome_token.wrapping_add(1);
            self.chrome_hidden = false;
            self.end_screen = false;
        }
        self.mode = target;
        self.reset_zoom();
        self.refresh_shell_classes();
        match target {
            Mode::Single => {
                self.dom.main.set_scroll_top(0);
                self.active_single_viewport()
                    .set_class_name(&format!("single-viewport {}", self.effective_fit().css()));
                if old_mode == Mode::Double {
                    self.current_page = self.double_exit_page();
                }
                self.render_single();
                if self.comments_tab == CommentsTab::Page {
                    self.sync_comments_to_current_page(true);
                }
            }
            Mode::Feed => {
                self.dom.main.set_scroll_top(0);
                self.setup_feed_mode(initial);
                if self.comments_tab == CommentsTab::Page {
                    self.sync_comments_to_current_page(true);
                }
            }
            Mode::Double => {
                self.dom.main.set_scroll_top(0);
                if let Some(spread) = self.spreads.get(self.spread_index) {
                    self.current_page = spread.pages.first().copied().unwrap_or(0);
                }
                self.render_spread();
                self.hide_chrome_for_content();
            }
        }
        if self.comments_open
            && target != Mode::Double
            && self.comments_tab == CommentsTab::Chapter
            && !self.comments_loaded
        {
            self.render_comments_list();
        }
        self.render_end_pages();
        self.refresh_controls();
        self.refresh_comments_ui();
        self.refresh_overlays();
        self.preload_around();
        if target == Mode::Double && !initial && !self.double_dir_warned {
            if let Some(rec) = self.recommended_direction {
                if self.direction != rec {
                    self.double_dir_warned = true;
                    self.show_toast(&format!(
                        "Для этой серии рекомендуется {} — в развороте порядок страниц изменён",
                        rec.label_short()
                    ));
                }
            }
        }
    }

    pub fn spread_index_for_page(&self, page: usize) -> usize {
        self.spreads
            .iter()
            .position(|spread| spread.pages.contains(&page))
            .unwrap_or(0)
    }

    pub fn step_visual(&mut self, visual_side: i32) {
        self.step_visual_with_repeat(visual_side, false);
    }

    pub fn step_visual_with_repeat(&mut self, visual_side: i32, repeat: bool) {
        let logical = if self.direction == Direction::Rtl {
            -visual_side
        } else {
            visual_side
        };
        self.step_logical_with_repeat(logical, repeat);
    }

    pub fn step_logical(&mut self, delta: i32) {
        self.step_logical_with_repeat(delta, false);
    }

    pub fn step_logical_with_repeat(&mut self, delta: i32, repeat: bool) {
        if self.manifest.is_none() {
            return;
        }
        match self.mode {
            Mode::Single => {
                if self.end_screen {
                    if delta < 0 {
                        self.hide_end_screen();
                    } else if delta > 0 {
                        self.open_next_chapter();
                    }
                    return;
                }
                let total = self.total_pages() as i32;
                if total == 0 {
                    return;
                }
                let next = self.current_page as i32 + delta;
                if next < 0 {
                    return;
                }
                if next >= total {
                    if delta > 0 {
                        self.show_end_screen();
                    }
                    return;
                }
                self.request_single_step(delta, repeat);
            }
            Mode::Feed => {
                let total = self.total_pages() as i32;
                if total == 0 {
                    return;
                }
                let next = self.current_page as i32 + delta;
                if next < 0 {
                    return;
                }
                if next >= total {
                    self.show_toast("Конец главы");
                    return;
                }
                self.scroll_feed_to_page(next as usize);
                self.process_feed_scroll();
            }
            Mode::Double => {
                if self.spreads.is_empty() {
                    return;
                }
                if self.end_screen {
                    if delta < 0 {
                        self.hide_end_screen();
                    } else if delta > 0 {
                        self.open_next_chapter();
                    }
                    return;
                }
                let next = self.spread_index as i32 + delta;
                if next < 0 {
                    return;
                }
                if next as usize >= self.spreads.len() {
                    if delta > 0 {
                        self.show_end_screen();
                    }
                    return;
                }
                self.request_spread_step(delta, repeat);
            }
        }
    }

    pub fn change_single_page(&mut self, page: usize) {
        let total = self.total_pages();
        if total == 0 || page >= total {
            return;
        }
        self.cancel_single_animation();
        self.end_screen = false;
        let old = self.current_page;
        if self.is_flow_layout() {
            let state = self.flow_scroll_state();
            self.current_page = page;
            self.render_single();
            self.finish_flow_page_turn(old, page, state);
        } else {
            self.current_page = page;
            self.render_single();
            if old != page {
                self.on_page_changed(old, page);
            }
        }
        if old != page {
            self.hide_chrome_on_page_turn();
        }
        self.refresh_controls();
    }

    pub fn go_to_page(&mut self, page: usize) {
        let total = self.total_pages();
        if total == 0 || page >= total {
            return;
        }
        match self.mode {
            Mode::Single => {
                self.change_single_page(page);
            }
            Mode::Feed => {
                self.scroll_feed_to_page(page);
                self.process_feed_scroll();
                self.hide_chrome_on_page_turn();
            }
            Mode::Double => {
                self.spread_index = self.spread_index_for_page(page);
                self.end_screen = false;
                self.render_spread();
                self.hide_chrome_on_page_turn();
                self.refresh_controls();
            }
        }
    }

    pub fn show_end_screen(&mut self) {
        if self.end_screen {
            // Уже на конце-экране: не спамим событием повторными нажатиями.
            return;
        }
        self.end_screen = true;
        self.cancel_single_animation();
        self.cancel_spread_animation();
        set_class(&self.dom.app, "nav-edge-left", false);
        set_class(&self.dom.app, "nav-edge-right", false);
        self.chrome_timer = None;
        self.chrome_hidden = false;
        self.chrome_token = self.chrome_token.wrapping_add(1);
        let chapter_id = self.manifest.as_ref().map(|m| m.id.trim()).unwrap_or("");
        self.emit(
            "mrv-chapter-end",
            &js_object(&[
                ("chapterId", JsValue::from_str(chapter_id)),
                ("page", JsValue::from((self.current_page + 1) as u32)),
                ("pages", JsValue::from(self.total_pages() as u32)),
                ("hasNext", JsValue::from_bool(self.next_chapter().is_some())),
            ]),
        );
        self.refresh_shell_classes();
        self.refresh_controls();
    }

    pub fn hide_end_screen(&mut self) {
        if !self.end_screen {
            return;
        }
        self.end_screen = false;
        if self.mode == Mode::Double {
            self.hide_chrome_for_content();
            self.refresh_controls();
        } else {
            self.refresh_shell_classes();
            self.refresh_controls();
        }
        self.focus_host_if_safe();
    }

    pub fn end_to_comments(&mut self) {
        if !self.comments_enabled {
            return;
        }
        self.cancel_spread_animation();
        self.cancel_single_animation();
        let last_page = self
            .spreads
            .get(self.spread_index)
            .and_then(|spread| spread.pages.last().copied())
            .unwrap_or(self.current_page);
        self.current_page = last_page;
        self.end_screen = false;
        self.chrome_timer = None;
        self.chrome_token = self.chrome_token.wrapping_add(1);
        self.chrome_hidden = false;
        self.mode = Mode::Single;
        self.comments_tab = CommentsTab::Page;
        self.comments_open = true;
        self.persist();
        self.refresh_shell_classes();
        self.render_end_pages();
        self.active_single_viewport()
            .set_class_name(&format!("single-viewport {}", self.effective_fit().css()));
        self.render_single();
        self.sync_comments_to_current_page(false);
        self.refresh_controls();
        self.refresh_comments_ui();
        self.refresh_overlays();
        self.preload_around();
        self.focus_host_if_safe();
    }

    pub fn end_restart(&mut self) {
        self.end_screen = false;
        match self.mode {
            Mode::Double => {
                self.spread_index = 0;
                self.current_page = self
                    .spreads
                    .first()
                    .and_then(|spread| spread.pages.first().copied())
                    .unwrap_or(0);
                self.render_spread();
                self.hide_chrome_for_content();
                self.refresh_controls();
            }
            Mode::Single => {
                self.cancel_single_animation();
                self.dom.main.set_scroll_top(0);
                self.current_page = 0;
                self.active_single_viewport()
                    .set_class_name(&format!("single-viewport {}", self.effective_fit().css()));
                self.refresh_shell_classes();
                self.render_single();
                if self.comments_tab == CommentsTab::Page {
                    self.sync_comments_to_current_page(false);
                }
                self.refresh_controls();
                self.refresh_comments_ui();
                self.preload_around();
            }
            Mode::Feed => {
                self.scroll_feed_to_page(0);
                self.process_feed_scroll();
                self.refresh_controls();
            }
        }
    }

    pub fn double_exit_page(&self) -> usize {
        if let Some(spread) = self.spreads.get(self.spread_index) {
            if spread.pages.contains(&self.double_entry_page) {
                return self.double_entry_page;
            }
            return spread.pages.first().copied().unwrap_or(self.current_page);
        }
        self.current_page
    }

    pub fn exit_double_to_single(&mut self, open_comments: bool) {
        if self.mode != Mode::Double {
            return;
        }
        self.cancel_spread_animation();
        self.cancel_single_animation();
        let page = self.double_exit_page();
        self.current_page = page;
        self.end_screen = false;
        self.chrome_timer = None;
        self.chrome_token = self.chrome_token.wrapping_add(1);
        self.chrome_hidden = false;
        self.mode = Mode::Single;
        if open_comments {
            self.comments_open = true;
            self.persist();
        }
        self.refresh_shell_classes();
        self.render_end_pages();
        self.active_single_viewport()
            .set_class_name(&format!("single-viewport {}", self.effective_fit().css()));
        self.render_single();
        if self.comments_open {
            self.sync_comments_to_current_page(true);
        } else {
            self.comments_thread_page = self.current_page;
            self.pending_page = None;
        }
        self.refresh_controls();
        self.refresh_comments_ui();
        self.preload_around();
        self.focus_host_if_safe();
    }

    pub fn on_key_down(&mut self, ev: &KeyboardEvent) {
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        if event_in_typing_field(ev) {
            return;
        }
        if !self.keyboard_active() {
            return;
        }
        let key = ev.key();
        if key == "Escape" && self.page_jump_open {
            self.close_page_jump();
            ev.prevent_default();
            return;
        }
        if self.chapters_open {
            if key == "Escape" {
                self.close_chapters();
                ev.prevent_default();
            }
            return;
        }
        if key == "Escape" {
            if self.settings_open {
                self.close_settings();
                ev.prevent_default();
                return;
            }
            if self.open_comment_menu.is_some() {
                self.close_comment_menu();
                ev.prevent_default();
                return;
            }
            if self.mode == Mode::Single && self.end_screen {
                self.hide_end_screen();
                ev.prevent_default();
                return;
            }
            if self.mode == Mode::Double {
                if self.end_screen {
                    if self.comments_enabled {
                        self.end_to_comments();
                    } else {
                        self.hide_end_screen();
                    }
                } else {
                    self.exit_double_to_single(self.comments_enabled);
                }
                ev.prevent_default();
            }
            return;
        }
        if !ev.shift_key() {
            let code = ev.code();
            if code == "BracketLeft" || key == "[" {
                self.open_prev_chapter();
                ev.prevent_default();
                return;
            }
            if code == "BracketRight" || key == "]" {
                self.open_next_chapter();
                ev.prevent_default();
                return;
            }
        }
        if self.mode == Mode::Feed {
            return;
        }
        match key.as_str() {
            "ArrowLeft" => {
                self.step_visual_with_repeat(-1, ev.repeat());
                ev.prevent_default();
            }
            "ArrowRight" => {
                self.step_visual_with_repeat(1, ev.repeat());
                ev.prevent_default();
            }
            "PageDown" => {
                self.step_logical_with_repeat(1, ev.repeat());
                ev.prevent_default();
            }
            "PageUp" => {
                self.step_logical_with_repeat(-1, ev.repeat());
                ev.prevent_default();
            }
            " " => {
                if ev.shift_key() {
                    self.step_logical_with_repeat(-1, ev.repeat());
                } else {
                    self.step_logical_with_repeat(1, ev.repeat());
                }
                ev.prevent_default();
            }
            "Home" => {
                if self.mode == Mode::Single {
                    self.go_to_page(0);
                } else if self.mode == Mode::Double && !self.spreads.is_empty() {
                    self.end_screen = false;
                    self.spread_index = 0;
                    self.render_spread();
                    self.hide_chrome_for_content();
                    self.refresh_controls();
                }
                ev.prevent_default();
            }
            "End" => {
                if self.mode == Mode::Single {
                    let last = self.total_pages().saturating_sub(1);
                    self.go_to_page(last);
                } else if self.mode == Mode::Double && !self.spreads.is_empty() {
                    self.end_screen = false;
                    self.spread_index = self.spreads.len() - 1;
                    self.render_spread();
                    self.hide_chrome_for_content();
                    self.refresh_controls();
                }
                ev.prevent_default();
            }
            _ => {}
        }
    }

    pub fn keyboard_active(&self) -> bool {
        if self.standalone {
            return true;
        }
        let Some(active) = document().active_element() else {
            return false;
        };
        let host_node: &web_sys::Node = self.host.unchecked_ref();
        let active_node: &web_sys::Node = active.unchecked_ref();
        if host_node.is_same_node(Some(active_node)) {
            return true;
        }
        // Фокус внутри shadow-дерева читалки (не поле ввода — typing отсекается
        // отдельно в event_in_typing_field) разрешаем: панель комментариев
        // не должна блокировать листание с клавиатуры.
        if let Some(active_in_shadow) = self.shadow.active_element() {
            let inner: &web_sys::Node = active_in_shadow.unchecked_ref();
            if self.dom.app.contains(Some(inner)) {
                return true;
            }
        }
        self.host.contains(Some(active_node))
    }

    /// Вернуть фокус на host, если он не в поле ввода (и в документе, и в shadow).
    pub fn focus_host_if_safe(&self) {
        if let Some(active) = document().active_element() {
            if active.closest(TYPING_SELECTOR).ok().flatten().is_some() {
                return;
            }
        }
        if let Some(active) = self.shadow.active_element() {
            if active.closest(TYPING_SELECTOR).ok().flatten().is_some() {
                return;
            }
        }
        let opts = web_sys::FocusOptions::new();
        opts.set_prevent_scroll(true);
        let _ = self.host.focus_with_options(&opts);
    }

    fn should_ignore_stage_pointer(&self, ev: &PointerEvent) -> bool {
        if self.mode != Mode::Feed && ev.pointer_type() == "touch" {
            return true;
        }
        self.last_touch_start_ms > 0.0 && js_sys::Date::now() - self.last_touch_start_ms < 500.0
    }

    pub fn on_stage_pointer_down(&mut self, ev: &PointerEvent, mode: Mode) {
        if ev.pointer_type() != "mouse" {
            // Защита от «залипания» шапки на планшетах (десктопный Chrome может присылать
            // синтетические mouse-подобные состояния после тача или пера).
            self.chrome_pointer_in_zone = false;
            self.set_input_is_touch(true);
        } else if render::has_fine_hover_pointer()
            && (self.last_touch_start_ms == 0.0
                || js_sys::Date::now() - self.last_touch_start_ms >= 500.0)
        {
            self.set_input_is_touch(false);
        }
        if self.mode != mode {
            return;
        }
        if self.should_ignore_stage_pointer(ev) {
            return;
        }
        if !ev.is_primary() {
            // Второй палец (пинч / мультитач): текущий жест больше не тап и не свайп.
            self.ptr_start = None;
            self.ptr_multi = true;
            return;
        }
        self.ptr_multi = false;
        self.ptr_start = None;
        if ev.button() != 0 {
            return;
        }
        if self.end_screen {
            return;
        }
        if target_inside(ev.target().as_ref(), STAGE_GESTURE_IGNORE) {
            return;
        }
        self.ptr_start = Some(PtrStart {
            id: ev.pointer_id(),
            x: ev.client_x() as f64,
            y: ev.client_y() as f64,
            time: js_sys::Date::now(),
            mode: self.mode,
        });
        self.focus_host_if_safe();
    }

    pub fn on_stage_pointer_cancel(&mut self, ev: &PointerEvent) {
        if self.should_ignore_stage_pointer(ev) {
            return;
        }
        // Браузер забрал жест (прокрутка/зум): состояние сбрасываем полностью.
        self.ptr_start = None;
        if ev.is_primary() {
            self.ptr_multi = false;
        }
    }

    pub fn on_stage_pointer_up(&mut self, ev: &PointerEvent) {
        if self.should_ignore_stage_pointer(ev) {
            return;
        }
        if !ev.is_primary() {
            return;
        }
        if self.ptr_multi {
            self.ptr_multi = false;
            self.ptr_start = None;
            return;
        }
        let Some(start) = self.ptr_start.take() else {
            return;
        };
        if start.id != ev.pointer_id() || self.mode != start.mode || self.end_screen {
            return;
        }
        let is_touch = ev.pointer_type() == "touch";
        self.finish_stage_gesture(
            start.x,
            start.y,
            start.time,
            start.mode,
            ev.client_x() as f64,
            ev.client_y() as f64,
            is_touch,
        );
    }

    pub fn on_stage_touch_start(&mut self, ev: &web_sys::TouchEvent, mode: Mode) {
        let now = js_sys::Date::now();
        self.last_touch_start_ms = now;
        self.chrome_pointer_in_zone = false;
        self.set_input_is_touch(true);
        if self.mode != mode {
            return;
        }
        let touches = ev.touches();
        if touches.length() >= 2 {
            // Второй палец: отменяем обычный свайп; на таче запускаем пинч-зум до 1:1.
            self.touch_multi = true;
            self.touch_state = None;
            self.pan_active = false;
            if self.can_pinch_zoom() && !target_inside(ev.target().as_ref(), STAGE_GESTURE_IGNORE) {
                if let (Some(t0), Some(t1)) = (touches.get(0), touches.get(1)) {
                    let x0 = t0.client_x() as f64;
                    let y0 = t0.client_y() as f64;
                    let x1 = t1.client_x() as f64;
                    let y1 = t1.client_y() as f64;
                    let dist = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
                    self.pinch_start_dist = dist;
                    self.pinch_start_scale = self.zoom_scale;
                    self.pinch_start_tx = self.zoom_tx;
                    self.pinch_start_ty = self.zoom_ty;
                    self.pinch_start_mid_x = (x0 + x1) * 0.5;
                    self.pinch_start_mid_y = (y0 + y1) * 0.5;
                }
            }
            return;
        }
        if touches.length() == 1 {
            // Защита от залипшего touch_multi после пропущенного touchend (случайное касание ладонью).
            self.touch_multi = false;
            self.pinch_start_dist = 0.0;
        }
        if self.touch_multi || self.end_screen {
            self.touch_state = None;
            return;
        }
        if target_inside(ev.target().as_ref(), STAGE_GESTURE_IGNORE) {
            self.touch_state = None;
            return;
        }
        let Some(touch) = touches.get(0) else {
            return;
        };
        let tx = touch.client_x() as f64;
        let ty = touch.client_y() as f64;
        if self.can_pinch_zoom() && self.zoom_scale > 1.01 {
            self.pan_active = false;
            self.pan_last_x = tx;
            self.pan_last_y = ty;
        }
        self.touch_state = Some(TouchState {
            id: touch.identifier(),
            x: tx,
            y: ty,
            time: now,
            mode: self.mode,
            axis_lock: None,
        });
        self.focus_host_if_safe();
    }

    pub fn on_stage_touch_move(&mut self, ev: &web_sys::TouchEvent) {
        let touches = ev.touches();
        if touches.length() >= 2 {
            self.touch_multi = true;
            self.touch_state = None;
            self.pan_active = false;
            if self.can_pinch_zoom() {
                if ev.cancelable() {
                    ev.prevent_default();
                }
                if let (Some(t0), Some(t1)) = (touches.get(0), touches.get(1)) {
                    let x0 = t0.client_x() as f64;
                    let y0 = t0.client_y() as f64;
                    let x1 = t1.client_x() as f64;
                    let y1 = t1.client_y() as f64;
                    let dist = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
                    let mid_x = (x0 + x1) * 0.5;
                    let mid_y = (y0 + y1) * 0.5;
                    if self.pinch_start_dist <= 1.0 {
                        self.pinch_start_dist = dist;
                        self.pinch_start_scale = self.zoom_scale;
                        self.pinch_start_tx = self.zoom_tx;
                        self.pinch_start_ty = self.zoom_ty;
                        self.pinch_start_mid_x = mid_x;
                        self.pinch_start_mid_y = mid_y;
                        return;
                    }
                    let max_scale = self.max_zoom_scale();
                    let next_scale = (self.pinch_start_scale * (dist / self.pinch_start_dist))
                        .clamp(1.0, max_scale);
                    if next_scale <= 1.01 {
                        self.zoom_scale = 1.0;
                        self.zoom_tx = 0.0;
                        self.zoom_ty = 0.0;
                    } else {
                        let vp_rect = self.zoom_viewport_rect();
                        let cx = vp_rect.left() + vp_rect.width() * 0.5;
                        let cy = vp_rect.top() + vp_rect.height() * 0.5;
                        let factor = next_scale / self.pinch_start_scale.max(0.01);
                        let rel_x = self.pinch_start_mid_x - cx;
                        let rel_y = self.pinch_start_mid_y - cy;
                        let pan_dx = mid_x - self.pinch_start_mid_x;
                        let pan_dy = mid_y - self.pinch_start_mid_y;
                        self.zoom_scale = next_scale;
                        self.zoom_tx =
                            self.pinch_start_tx * factor + rel_x * (1.0 - factor) + pan_dx;
                        self.zoom_ty =
                            self.pinch_start_ty * factor + rel_y * (1.0 - factor) + pan_dy;
                        self.clamp_zoom_translation();
                    }
                    self.apply_zoom_transform();
                }
            }
            return;
        }
        if self.touch_multi {
            return;
        }
        let Some(mut state) = self.touch_state else {
            return;
        };
        if self.mode != state.mode || self.end_screen {
            return;
        }
        let eff_fit = self.effective_fit();
        if self.mode == Mode::Single && eff_fit == Fit::Original {
            // В 1:1 панорамирование полностью отдаём браузеру.
            return;
        }
        let Some(touch) = find_touch(&touches, state.id) else {
            return;
        };
        let cx = touch.client_x() as f64;
        let cy = touch.client_y() as f64;
        if self.can_pinch_zoom() && self.zoom_scale > 1.01 {
            if ev.cancelable() {
                ev.prevent_default();
            }
            let total_dx = (cx - state.x).abs();
            let total_dy = (cy - state.y).abs();
            if total_dx > 6.0 || total_dy > 6.0 {
                self.pan_active = true;
            }
            if self.pan_active {
                self.zoom_tx += cx - self.pan_last_x;
                self.zoom_ty += cy - self.pan_last_y;
                self.clamp_zoom_translation();
                self.apply_zoom_transform();
            }
            self.pan_last_x = cx;
            self.pan_last_y = cy;
            return;
        }
        let dx = cx - state.x;
        let dy = cy - state.y;
        let abs_dx = dx.abs();
        let abs_dy = dy.abs();

        let allow_vertical_scroll =
            (self.mode == Mode::Single && eff_fit == Fit::Width) || self.is_flow_layout();
        if allow_vertical_scroll {
            if state.axis_lock.is_none() {
                if abs_dx > 10.0 && abs_dx > abs_dy * 1.25 {
                    state.axis_lock = Some(TouchAxisLock::Horizontal);
                } else if abs_dy > 10.0 && abs_dy > abs_dx * 1.25 {
                    state.axis_lock = Some(TouchAxisLock::Vertical);
                }
            }
            if state.axis_lock == Some(TouchAxisLock::Horizontal) && ev.cancelable() {
                ev.prevent_default();
            }
        } else {
            // Single (Fit::Height, не layout-flow) и Double: сразу блокируем нативный
            // сдвиг страницы/адресной строки в Chrome на планшете с первого touchmove.
            if touches.length() == 1 && state.y >= CHROME_SWIPE_TOP_SAFE_PX && ev.cancelable() {
                ev.prevent_default();
            }
            if state.axis_lock.is_none() {
                if abs_dx > 8.0 && abs_dx > abs_dy * 1.1 {
                    state.axis_lock = Some(TouchAxisLock::Horizontal);
                } else if abs_dy > 10.0
                    && abs_dy > abs_dx * 1.2
                    && state.y >= CHROME_SWIPE_TOP_SAFE_PX
                {
                    state.axis_lock = Some(TouchAxisLock::Vertical);
                }
            }
        }
        self.touch_state = Some(state);
    }

    pub fn on_stage_touch_end(&mut self, ev: &web_sys::TouchEvent) {
        let now = js_sys::Date::now();
        self.last_touch_start_ms = now;
        if self.touch_multi {
            if self.pinch_start_dist > 0.0 {
                self.pinch_cooldown_until_ms = now + 180.0;
                self.pinch_start_dist = 0.0;
            }
            if ev.touches().length() == 0 {
                self.touch_multi = false;
                self.touch_state = None;
                self.pan_active = false;
            }
            return;
        }
        let Some(state) = self.touch_state else {
            return;
        };
        let Some(touch) = find_touch(&ev.changed_touches(), state.id) else {
            return;
        };
        self.touch_state = None;
        let was_panning = self.pan_active;
        self.pan_active = false;
        if self.mode != state.mode || self.end_screen {
            return;
        }
        if now < self.pinch_cooldown_until_ms {
            return;
        }
        let end_x = touch.client_x() as f64;
        let end_y = touch.client_y() as f64;
        let prev_hidden = self.chrome_hidden;
        if self.can_pinch_zoom() && self.zoom_scale > 1.01 {
            if !was_panning {
                let dt = now - state.time;
                if (end_x - state.x).abs() < 10.0
                    && (end_y - state.y).abs() < 10.0
                    && dt < 500.0
                    && !self.close_sheet_on_stage_tap()
                {
                    self.toggle_chrome_from_tap();
                }
            }
            if prev_hidden && !self.chrome_hidden && ev.cancelable() {
                ev.prevent_default();
            }
            return;
        }
        self.finish_stage_gesture(state.x, state.y, state.time, state.mode, end_x, end_y, true);
        if prev_hidden && !self.chrome_hidden && ev.cancelable() {
            ev.prevent_default();
        }
    }

    pub fn on_stage_touch_cancel(&mut self, ev: &web_sys::TouchEvent) {
        self.touch_state = None;
        self.pan_active = false;
        if self.pinch_start_dist > 0.0 {
            self.pinch_cooldown_until_ms = js_sys::Date::now() + 180.0;
            self.pinch_start_dist = 0.0;
        }
        if ev.touches().length() == 0 {
            self.touch_multi = false;
        }
    }

    fn finish_stage_gesture(
        &mut self,
        start_x: f64,
        start_y: f64,
        start_time: f64,
        _start_mode: Mode,
        end_x: f64,
        end_y: f64,
        is_touch: bool,
    ) {
        let dx = end_x - start_x;
        let dy = end_y - start_y;
        let dt = js_sys::Date::now() - start_time;
        let is_tap = dx.abs() < 10.0 && dy.abs() < 10.0 && dt < 500.0;
        if self.mode == Mode::Feed {
            if is_tap && !self.close_sheet_on_stage_tap() {
                if is_touch {
                    self.toggle_chrome_from_tap();
                } else {
                    let rect = self.dom.feed_scroll.get_bounding_client_rect();
                    if end_y - rect.top() < 110.0 {
                        self.toggle_chrome_from_tap();
                    } else if rect.width() > 0.0 {
                        let rel = (end_x - rect.left()) / rect.width();
                        if (STAGE_EDGE_ZONE..=1.0 - STAGE_EDGE_ZONE).contains(&rel) {
                            self.toggle_chrome_from_tap();
                        }
                    }
                }
            }
            return;
        }
        let eff_fit = self.effective_fit();
        let horizontal_pan_locked = self.mode == Mode::Single && eff_fit == Fit::Original;
        if !horizontal_pan_locked
            && dx.abs() >= SWIPE_MIN_DX
            && dx.abs() > dy.abs() * SWIPE_AXIS_RATIO
            && (dt < 1500.0 || dx.abs() >= 70.0)
        {
            let logical = if self.direction == Direction::Rtl {
                if dx > 0.0 {
                    1
                } else {
                    -1
                }
            } else if dx > 0.0 {
                -1
            } else {
                1
            };
            self.step_logical(logical);
            return;
        }
        let can_vertical_chrome_swipe = self.is_chrome_overlay()
            && !self.is_flow_layout()
            && !self.chrome_pinned_open()
            && !(self.comments_open && self.is_sheet_layout())
            && ((self.mode == Mode::Single && eff_fit == Fit::Height) || self.mode == Mode::Double);
        if can_vertical_chrome_swipe
            && start_y >= CHROME_SWIPE_TOP_SAFE_PX
            && dy.abs() >= CHROME_SWIPE_MIN_DY
            && dy.abs() > dx.abs() * CHROME_SWIPE_AXIS_RATIO
            && dt < 800.0
        {
            if dy > 0.0 && self.chrome_hidden {
                self.set_chrome_hidden_from_gesture(false);
            } else if dy < 0.0 && !self.chrome_hidden && !self.comments_open {
                self.set_chrome_hidden_from_gesture(true);
            }
            return;
        }
        if is_tap {
            if self.close_sheet_on_stage_tap() {
                return;
            }
            if is_touch {
                self.toggle_chrome_from_tap();
                return;
            }
            let rect = if self.mode == Mode::Single {
                self.dom.single_view.get_bounding_client_rect()
            } else {
                self.dom.double_view.get_bounding_client_rect()
            };
            if end_y - rect.top() < 110.0 {
                self.toggle_chrome_from_tap();
            } else if rect.width() > 0.0 {
                let rel = (end_x - rect.left()) / rect.width();
                if rel < STAGE_EDGE_ZONE {
                    self.step_visual(-1);
                } else if rel > 1.0 - STAGE_EDGE_ZONE {
                    self.step_visual(1);
                } else if self.is_chrome_overlay() {
                    self.toggle_chrome_from_tap();
                } else if self.mode == Mode::Single {
                    self.toggle_comments();
                }
            }
        }
    }

    /// Тап по сцене при открытой мобильной шторке комментариев закрывает её.
    fn close_sheet_on_stage_tap(&mut self) -> bool {
        if self.comments_open && self.is_sheet_layout() {
            self.set_comments_open_user(false);
            return true;
        }
        false
    }

    /// Тап по центральной зоне: тумблер автоскрытия шапки (Single / Double / Feed).
    fn toggle_chrome_from_tap(&mut self) {
        if !self.is_chrome_overlay() || self.chrome_pinned_open() {
            return;
        }
        let hidden = !self.chrome_hidden;
        self.set_chrome_hidden_from_gesture(hidden);
    }

    /// Показать/скрыть шапку по мобильному жесту (тап, скролл ленты, вертикальный свайп).
    pub(crate) fn set_chrome_hidden_from_gesture(&mut self, hidden: bool) {
        if !self.is_chrome_overlay() || self.chrome_pinned_open() {
            return;
        }
        if !hidden && self.chrome_hidden && self.is_touch_ui() {
            self.chrome_revealed_at_ms = js_sys::Date::now();
        }
        self.chrome_timer = None;
        self.chrome_pointer_in_zone = false;
        self.chrome_token = self.chrome_token.wrapping_add(1);
        self.chrome_hidden = hidden;
        self.refresh_shell_classes();
    }

    /// Автоматически скрывает overlay-шапку при перелистывании страницы, если
    /// курсор мыши не удерживает верхнюю зону и не открыты служебные поповеры.
    pub(crate) fn hide_chrome_on_page_turn(&mut self) {
        if self.is_chrome_overlay() && !self.chrome_pinned_open() && !self.chrome_pointer_in_zone {
            self.set_chrome_hidden_from_gesture(true);
        }
    }

    pub fn cancel_sheet_anim(&mut self) {
        self.sheet_token = self.sheet_token.wrapping_add(1);
        self.sheet_timer = None;
        self.sheet_drag = None;
        let style = self.dom.comments_panel.style();
        let _ = style.remove_property("transform");
        let _ = style.remove_property("transition");
        let _ = style.remove_property("opacity");
        set_class(&self.dom.comments_panel, "sheet-dragging", false);
        set_class(&self.dom.comments_panel, "sheet-closing", false);
    }

    pub fn on_sheet_pointer_down(&mut self, ev: &PointerEvent) {
        if !self.comments_open || !self.is_sheet_layout() {
            return;
        }
        if self
            .dom
            .comments_panel
            .class_list()
            .contains("sheet-closing")
        {
            return;
        }
        if !ev.is_primary() || ev.button() != 0 {
            self.sheet_drag = None;
            return;
        }
        if target_inside(
            ev.target().as_ref(),
            "button, a, input, textarea, select, label",
        ) {
            return;
        }
        let from_head = event_path_inside(ev, ".cp-head");
        let from_scroll = event_path_inside(ev, ".cp-scroll");
        if !from_head && !(from_scroll && self.dom.cp_scroll.scroll_top() <= 0) {
            return;
        }
        self.sheet_token = self.sheet_token.wrapping_add(1);
        self.sheet_timer = None;
        let style = self.dom.comments_panel.style();
        let _ = style.remove_property("transform");
        let _ = style.remove_property("transition");
        let _ = style.remove_property("opacity");
        set_class(&self.dom.comments_panel, "sheet-dragging", false);
        self.sheet_drag = Some(SheetDrag {
            id: ev.pointer_id(),
            start_x: ev.client_x() as f64,
            start_y: ev.client_y() as f64,
            dy: 0.0,
            from_head,
            active: false,
        });
    }

    pub fn on_sheet_pointer_move(&mut self, ev: &PointerEvent) {
        if !ev.is_primary() {
            return;
        }
        let Some((drag_id, start_x, start_y, from_head, mut active)) =
            self.sheet_drag.as_ref().map(|drag| {
                (
                    drag.id,
                    drag.start_x,
                    drag.start_y,
                    drag.from_head,
                    drag.active,
                )
            })
        else {
            return;
        };
        if drag_id != ev.pointer_id() {
            return;
        }
        if !self.comments_open || !self.is_sheet_layout() {
            self.cancel_sheet_anim();
            return;
        }
        let dx = ev.client_x() as f64 - start_x;
        let dy = ev.client_y() as f64 - start_y;
        if !active {
            if !from_head && dy < -6.0 {
                self.sheet_drag = None;
                return;
            }
            if dy > 6.0 && dy > dx.abs() * 1.2 {
                if !from_head && self.dom.cp_scroll.scroll_top() > 0 {
                    self.sheet_drag = None;
                    return;
                }
                active = true;
                set_class(&self.dom.comments_panel, "sheet-dragging", true);
                let _ = self
                    .dom
                    .comments_panel
                    .style()
                    .set_property("transition", "none");
            } else {
                return;
            }
        }
        let offset = dy.max(0.0);
        if let Some(drag) = self.sheet_drag.as_mut() {
            drag.active = active;
            drag.dy = offset;
        }
        let _ = self
            .dom
            .comments_panel
            .style()
            .set_property("transform", &format!("translateY({offset:.1}px)"));
        if from_head {
            ev.prevent_default();
        }
    }

    pub fn on_sheet_pointer_up(&mut self, ev: &PointerEvent) {
        let matches = self
            .sheet_drag
            .as_ref()
            .map(|drag| drag.id == ev.pointer_id())
            .unwrap_or(false);
        if !matches {
            return;
        }
        let Some(drag) = self.sheet_drag.take() else {
            return;
        };
        if !drag.active {
            return;
        }
        if drag.dy >= SHEET_CLOSE_SWIPE_PX {
            if super::render::prefers_reduced_motion() {
                self.cancel_sheet_anim();
                self.set_comments_open_user(false);
                return;
            }
            self.sheet_token = self.sheet_token.wrapping_add(1);
            let token = self.sheet_token;
            let panel = &self.dom.comments_panel;
            set_class(panel, "sheet-dragging", false);
            set_class(panel, "sheet-closing", true);
            let style = panel.style();
            let _ = style.set_property(
                "transition",
                "transform 0.2s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.2s ease",
            );
            let _ = style.set_property("transform", "translateY(100%)");
            let _ = style.set_property("opacity", "0");
            let weak = self.self_ref.clone();
            self.sheet_timer = dom::TimeoutGuard::new(210, move || {
                let Some(rc) = weak.upgrade() else {
                    return;
                };
                if let Ok(mut app) = rc.try_borrow_mut() {
                    app.finish_sheet_close(token);
                };
            });
        } else {
            self.sheet_token = self.sheet_token.wrapping_add(1);
            let token = self.sheet_token;
            let panel = &self.dom.comments_panel;
            set_class(panel, "sheet-dragging", false);
            let style = panel.style();
            let _ = style.set_property(
                "transition",
                "transform 0.18s cubic-bezier(0.22, 1, 0.36, 1)",
            );
            let _ = style.set_property("transform", "translateY(0px)");
            let weak = self.self_ref.clone();
            self.sheet_timer = dom::TimeoutGuard::new(200, move || {
                let Some(rc) = weak.upgrade() else {
                    return;
                };
                if let Ok(mut app) = rc.try_borrow_mut() {
                    app.finish_sheet_snap(token);
                };
            });
        }
    }

    pub fn on_sheet_pointer_cancel(&mut self, ev: &PointerEvent) {
        let matches = self
            .sheet_drag
            .as_ref()
            .map(|drag| drag.id == ev.pointer_id())
            .unwrap_or(false);
        if matches {
            self.cancel_sheet_anim();
        }
    }

    fn finish_sheet_close(&mut self, token: u32) {
        if self.sheet_token != token {
            return;
        }
        let style = self.dom.comments_panel.style();
        let _ = style.remove_property("transform");
        let _ = style.remove_property("transition");
        let _ = style.remove_property("opacity");
        set_class(&self.dom.comments_panel, "sheet-dragging", false);
        set_class(&self.dom.comments_panel, "sheet-closing", false);
        if self.comments_open && self.mode != Mode::Double {
            self.close_comments_overlay();
        }
    }

    fn finish_sheet_snap(&mut self, token: u32) {
        if self.sheet_token != token {
            return;
        }
        let style = self.dom.comments_panel.style();
        let _ = style.remove_property("transform");
        let _ = style.remove_property("transition");
        let _ = style.remove_property("opacity");
        set_class(&self.dom.comments_panel, "sheet-dragging", false);
    }

    pub fn on_horiz_slider_down(&mut self, ev: &PointerEvent) {
        if self.mode != Mode::Single || self.effective_fit() != Fit::Original {
            return;
        }
        if ev.button() != 0 {
            return;
        }
        self.slider_dragging = true;
        self.seek_horiz_from_pointer(ev.client_x() as f64);
        let _ = ev.prevent_default();
    }

    pub fn on_horiz_slider_move(&mut self, ev: &PointerEvent) {
        if !self.slider_dragging
            || self.mode != Mode::Single
            || self.effective_fit() != Fit::Original
        {
            return;
        }
        self.seek_horiz_from_pointer(ev.client_x() as f64);
    }

    pub fn on_horiz_slider_up(&mut self) {
        self.slider_dragging = false;
    }

    fn seek_horiz_from_pointer(&mut self, client_x: f64) {
        let viewport = self.active_single_viewport();
        let track = &self.dom.horiz_progress;
        let track_rect = track.get_bounding_client_rect();
        if track_rect.width() <= 0.0 {
            return;
        }
        let rel = ((client_x - track_rect.left()) / track_rect.width()).clamp(0.0, 1.0);
        let max_left = (viewport.scroll_width() - viewport.client_width()).max(0);
        viewport.set_scroll_left((rel * max_left as f64).round() as i32);
        self.update_horiz_slider();
    }

    pub fn is_chrome_overlay(&self) -> bool {
        if self.mode == Mode::Double {
            return true;
        }
        self.chrome_mode == ChromeMode::Auto && !self.is_flow_layout()
    }

    pub fn chrome_pinned_open(&self) -> bool {
        self.settings_open
            || self.chapters_open
            || self.page_jump_open
            || self.end_screen
            || self.loading
            || self.error.is_some()
    }

    pub fn set_chrome_mode_user(&mut self, mode: ChromeMode) {
        if self.mode == Mode::Double {
            return;
        }
        if self.chrome_mode == mode {
            return;
        }
        self.chrome_mode = mode;
        self.chrome_timer = None;
        self.chrome_pointer_in_zone = false;
        self.chrome_hidden = false;
        self.persist();
        self.refresh_shell_classes();
        self.refresh_controls();
        if self.is_chrome_overlay() && !self.chrome_pinned_open() {
            self.schedule_chrome_hide_delay(1200);
        }
    }

    pub fn set_progress_pos_user(&mut self, pos: ProgressPos) {
        if self.progress_pos == pos {
            return;
        }
        self.progress_pos = pos;
        self.persist();
        self.refresh_shell_classes();
        self.refresh_controls();
    }

    fn update_nav_edge_hover(&self, ev: &PointerEvent) {
        if ev.pointer_type() == "touch"
            || !matches!(self.mode, Mode::Single | Mode::Double)
            || self.end_screen
            || self.settings_open
            || self.chapters_open
            || self.page_jump_open
            || self.is_narrow()
            || (self.comments_open && event_path_inside(ev, ".comments-panel"))
        {
            set_class(&self.dom.app, "nav-edge-left", false);
            set_class(&self.dom.app, "nav-edge-right", false);
            return;
        }
        let rect = if self.mode == Mode::Single {
            self.dom.single_view.get_bounding_client_rect()
        } else {
            self.dom.double_view.get_bounding_client_rect()
        };
        if rect.width() <= 0.0 {
            set_class(&self.dom.app, "nav-edge-left", false);
            set_class(&self.dom.app, "nav-edge-right", false);
            return;
        }
        let rel = (ev.client_x() as f64 - rect.left()) / rect.width();
        let in_y = (ev.client_y() as f64) >= rect.top() && (ev.client_y() as f64) <= rect.bottom();
        let left = in_y && rel >= 0.0 && rel < STAGE_EDGE_ZONE;
        let right = in_y && rel > 1.0 - STAGE_EDGE_ZONE && rel <= 1.0;
        set_class(&self.dom.app, "nav-edge-left", left);
        set_class(&self.dom.app, "nav-edge-right", right);
    }

    pub fn on_chrome_pointer_move(&mut self, ev: &PointerEvent) {
        self.update_nav_edge_hover(ev);
        if ev.pointer_type() != "mouse" {
            self.chrome_pointer_in_zone = false;
            self.set_input_is_touch(true);
            return;
        }
        if render::has_fine_hover_pointer()
            && (self.last_touch_start_ms == 0.0
                || js_sys::Date::now() - self.last_touch_start_ms >= 500.0)
        {
            self.set_input_is_touch(false);
        }
        if !self.is_chrome_overlay() {
            return;
        }
        let app_top = self.dom.app.get_bounding_client_rect().top();
        let rel_y = ev.client_y() as f64 - app_top;
        if rel_y > COMMENTS_EDGE_TRIGGER_PX && event_path_inside(ev, ".comments-panel") {
            if self.chrome_pointer_in_zone {
                self.chrome_pointer_in_zone = false;
                self.schedule_chrome_hide_delay(CHROME_HIDE_DELAY_MS);
            }
            return;
        }
        let in_top_ui = event_path_inside(ev, ".mr-top");

        if in_top_ui || rel_y <= CHROME_REVEAL_PX {
            self.chrome_pointer_in_zone = true;
            self.chrome_timer = None;
            if self.chrome_hidden {
                self.chrome_hidden = false;
                self.refresh_shell_classes();
            }
        } else if self.chrome_pointer_in_zone && rel_y > CHROME_KEEP_PX {
            self.chrome_pointer_in_zone = false;
            self.schedule_chrome_hide_delay(CHROME_HIDE_DELAY_MS);
        }
    }

    pub fn on_chrome_pointer_leave(&mut self, ev: &PointerEvent) {
        set_class(&self.dom.app, "nav-edge-left", false);
        set_class(&self.dom.app, "nav-edge-right", false);
        if !self.is_chrome_overlay() || ev.pointer_type() != "mouse" {
            return;
        }
        self.chrome_pointer_in_zone = false;
        self.schedule_chrome_hide_delay(CHROME_HIDE_DELAY_MS);
    }

    pub fn schedule_chrome_hide_delay(&mut self, ms: i32) {
        if !self.is_chrome_overlay() || self.chrome_pinned_open() {
            self.chrome_timer = None;
            return;
        }
        self.chrome_token = self.chrome_token.wrapping_add(1);
        let token = self.chrome_token;
        let weak = self.self_ref.clone();
        self.chrome_timer = dom::TimeoutGuard::new(ms, move || {
            if let Some(rc) = weak.upgrade() {
                if let Ok(mut app) = rc.try_borrow_mut() {
                    if app.chrome_token == token
                        && app.is_chrome_overlay()
                        && !app.chrome_pointer_in_zone
                        && !app.chrome_pinned_open()
                    {
                        app.chrome_hidden = true;
                        app.refresh_shell_classes();
                    }
                }
            }
        });
    }

    pub fn hide_chrome_for_content(&mut self) {
        self.chrome_timer = None;
        self.chrome_hidden = true;
        self.chrome_token = self.chrome_token.wrapping_add(1);
        self.refresh_shell_classes();
    }

    pub fn show_chrome(&mut self, auto_hide: bool) {
        if !self.is_chrome_overlay() {
            return;
        }
        if self.end_screen {
            self.chrome_timer = None;
            self.chrome_hidden = false;
            self.refresh_shell_classes();
            return;
        }
        self.chrome_timer = None;
        self.chrome_hidden = false;
        self.refresh_shell_classes();
        if auto_hide {
            self.schedule_chrome_hide_delay(2600);
        } else {
            self.chrome_token = self.chrome_token.wrapping_add(1);
        }
    }

    pub fn update_nav_shift(&self) {
        let mut shift = 0.0f64;
        if self.mode == Mode::Single
            && self.comments_open
            && !self.is_flow_layout()
            && !self.is_sheet_layout()
        {
            let view = self.dom.single_view.get_bounding_client_rect();
            let panel = self.dom.comments_panel.get_bounding_client_rect();
            if view.width() > 1.0 && panel.width() > 1.0 {
                let vertical_overlap =
                    view.bottom() > panel.top() + 1.0 && panel.bottom() > view.top() + 1.0;
                let overlap = view.right() - panel.left();
                if vertical_overlap && overlap > 1.0 && view.left() < panel.right() {
                    let nav_side = if self.container_width() <= 560 {
                        8.0
                    } else {
                        14.0
                    };
                    let desired = (overlap + 8.0 - nav_side).max(0.0);
                    let max_shift = (view.width() - 2.0 * nav_side - 96.0).max(0.0);
                    shift = desired.min(max_shift);
                }
            }
        }
        let _ = self
            .dom
            .app
            .style()
            .set_property("--nav-right-shift", &format!("{shift:.1}px"));
    }

    pub fn on_resize(&mut self) {
        let was_narrow = self
            .dom
            .layout_opts
            .iter()
            .find(|(layout, _)| *layout == CommentsLayout::Pinned)
            .map(|(_, btn)| btn.has_attribute("disabled"))
            .unwrap_or(false);
        if self.sync_tablet_auto_spread() {
            if !self.is_sheet_layout() {
                self.cancel_sheet_anim();
            }
            return;
        } else if self.mode == Mode::Single {
            let state = self.flow_scroll_state();
            let eff_fit = self.effective_fit();
            self.active_single_viewport()
                .set_class_name(&format!("single-viewport {}", eff_fit.css()));
            if !self.can_pinch_zoom() {
                self.reset_zoom();
            } else if self.zoom_scale > 1.01 {
                self.clamp_zoom_translation();
                self.apply_zoom_transform();
            }
            self.refresh_shell_classes();
            if let Some(st) = state {
                if st.reading_comments {
                    self.restore_flow_anchor(st);
                }
            }
            if eff_fit == Fit::Original {
                let viewport = self.active_single_viewport();
                let max_left = viewport
                    .scroll_width()
                    .saturating_sub(viewport.client_width());
                let left = viewport.scroll_left();
                if left > max_left {
                    viewport.set_scroll_left(max_left);
                }
            } else if eff_fit == Fit::Width {
                self.active_single_viewport().set_scroll_left(0);
                self.update_horiz_slider();
            }
            self.update_horiz_slider();
        } else if self.mode == Mode::Feed {
            let was_flow = self.dom.app.class_list().contains("layout-flow");
            self.refresh_shell_classes();
            if was_flow != self.is_flow_layout() {
                self.dom.main.set_scroll_top(0);
                self.dom.feed_scroll.set_scroll_top(0);
                self.scroll_feed_to_page(self.current_page);
            }
            self.process_feed_scroll();
        } else {
            if !self.can_pinch_zoom() {
                self.reset_zoom();
            } else if self.zoom_scale > 1.01 {
                self.clamp_zoom_translation();
                self.apply_zoom_transform();
            }
            self.refresh_shell_classes();
        }
        self.refresh_fullscreen_ui();
        if was_narrow != self.is_narrow() {
            if !self.is_sheet_layout() {
                self.cancel_sheet_anim();
            }
            self.refresh_controls();
        }
    }

    pub fn set_fit_user(&mut self, fit: Fit) {
        if self.fit == fit {
            return;
        }
        let state = if self.is_flow_layout() {
            self.flow_scroll_state()
        } else {
            None
        };
        self.cancel_single_animation();
        self.fit = fit;
        self.persist();
        self.active_single_viewport()
            .set_class_name(&format!("single-viewport {}", self.effective_fit().css()));
        if self.mode == Mode::Single {
            self.render_single();
            if let Some(st) = state {
                self.restore_flow_anchor(st);
            }
            self.update_horiz_slider();
        }
        self.refresh_controls();
    }

    pub fn set_theme_user(&mut self, theme: Theme) {
        self.theme = theme;
        self.persist();
        self.refresh_shell_classes();
        self.refresh_controls();
    }

    pub fn set_direction_user(&mut self, direction: Direction) {
        if self.direction == direction {
            return;
        }
        self.direction = direction;
        self.double_dir_warned = false;
        let default_dir = self
            .recommended_direction
            .or(self.explicit_direction)
            .unwrap_or(Direction::Rtl);
        if let Some(key) = self.current_series_key.clone() {
            if direction == default_dir {
                self.series_directions.remove(&key);
            } else {
                if !self.series_directions.contains_key(&key) && self.series_directions.len() >= 150
                {
                    if let Some(evict) = self.series_directions.keys().next().cloned() {
                        self.series_directions.remove(&evict);
                    }
                }
                self.series_directions.insert(key, direction);
            }
            self.persist();
        }
        self.refresh_shell_classes();
        self.refresh_controls();
        if let Some(rec) = self.recommended_direction {
            if direction != rec {
                if self.mode == Mode::Double {
                    self.double_dir_warned = true;
                    self.show_toast(&format!(
                        "Для этой серии рекомендуется {} — в развороте порядок страниц изменён",
                        rec.label_short()
                    ));
                } else if self.current_series_key.is_some() {
                    self.show_toast(&format!(
                        "Сохранено для этой серии (автор задумал {})",
                        rec.label_short()
                    ));
                } else {
                    self.show_toast(&format!(
                        "Включено {} (автор задумал {})",
                        direction.label_short(),
                        rec.label_short()
                    ));
                }
            } else {
                self.show_toast(&format!(
                    "Возвращено направление автора ({})",
                    rec.label_short()
                ));
            }
        }
    }

    pub fn set_comments_layout_user(&mut self, layout: CommentsLayout) {
        let was_flow = self.is_flow_layout();
        self.cancel_sheet_anim();
        self.comments_layout = layout;
        self.persist();
        let now_flow = self.is_flow_layout();
        if was_flow != now_flow {
            self.cancel_single_animation();
        }
        if self.mode == Mode::Feed {
            if was_flow || now_flow {
                let page = self.current_page;
                self.dom.main.set_scroll_top(0);
                self.dom.feed_scroll.set_scroll_top(0);
                self.refresh_shell_classes();
                self.scroll_feed_to_page(page);
                self.process_feed_scroll();
            } else {
                self.refresh_shell_classes();
            }
        } else {
            self.dom.main.set_scroll_top(0);
            self.refresh_shell_classes();
        }
        self.refresh_controls();
    }
}

const TYPING_SELECTOR: &str =
    "input, textarea, select, [contenteditable]:not([contenteditable=\"false\"])";

impl ReaderApp {
    pub fn refresh_page_jump(&mut self) {
        let total = self.total_pages();
        let visible = total > 0 && !self.loading && self.error.is_none() && !self.end_screen;
        if !visible {
            self.page_jump_open = false;
        }
        set_hidden(&self.dom.page_jump_wrap, !visible);
        set_hidden(&self.dom.page_jump_pop, !self.page_jump_open);
        set_class(&self.dom.page_jump, "open", self.page_jump_open);
        let _ = self.dom.page_jump.set_attribute(
            "aria-expanded",
            if self.page_jump_open { "true" } else { "false" },
        );
        if total == 0 {
            set_text(&self.dom.page_jump_face, "– / –");
            set_text(&self.dom.page_jump_total, "–");
            return;
        }
        let (face, cur_one_based) = if self.mode == Mode::Double {
            if let Some(spread) = self.spreads.get(self.spread_index) {
                let start = spread.pages.first().copied().unwrap_or(0) + 1;
                let end = spread.pages.last().copied().unwrap_or(0) + 1;
                let label = if start == end {
                    format!("{start} / {total}")
                } else {
                    format!("{start}–{end} / {total}")
                };
                (label, start)
            } else {
                let cur = self.current_page.min(total - 1) + 1;
                (format!("{cur} / {total}"), cur)
            }
        } else {
            let cur = (self.current_page + 1).min(total);
            (format!("{cur} / {total}"), cur)
        };
        set_text(&self.dom.page_jump_face, &face);
        set_text(&self.dom.page_jump_total, &total.to_string());
        let _ = self.dom.page_jump_input.set_attribute("min", "1");
        let _ = self
            .dom
            .page_jump_input
            .set_attribute("max", &total.to_string());
        let _ = self.dom.page_jump_range.set_attribute("min", "1");
        let _ = self
            .dom
            .page_jump_range
            .set_attribute("max", &total.to_string());
        self.dom
            .page_jump_input
            .set_value(&cur_one_based.to_string());
        self.dom
            .page_jump_range
            .set_value(&cur_one_based.to_string());
        self.refresh_page_jump_grid(total, cur_one_based);
    }

    fn refresh_page_jump_grid(&mut self, total: usize, current: usize) {
        let grid = self.dom.page_jump_grid.clone();
        if grid.child_element_count() as usize != total {
            grid.set_inner_html("");
            for idx in 0..total {
                let item = dom::button("page-jump-num");
                set_text(&item, &(idx + 1).to_string());
                let _ = item.set_attribute("data-page", &idx.to_string());
                let _ = grid.append_child(&item);
            }
        }
        let active_index = current.saturating_sub(1);
        for (idx, el) in qsa(&grid, ".page-jump-num").into_iter().enumerate() {
            let active = idx == active_index;
            set_class(&el, "active", active);
            let _ = el.set_attribute("aria-current", if active { "page" } else { "false" });
        }
        if self.page_jump_open && total > 0 {
            // Прокручиваем только сетку (без scrollIntoView, чтобы не задеть
            // прокрутку сцены/страницы хоста): 5 колонок, ячейка 28px + gap 4px.
            let row = (active_index / 5) as i32;
            let row_h = 32;
            let top = row * row_h;
            let view_top = grid.scroll_top();
            let view_h = grid.client_height();
            if top < view_top {
                grid.set_scroll_top(top);
            } else if view_h > 0 && top + row_h > view_top + view_h {
                grid.set_scroll_top(top + row_h - view_h);
            }
        }
    }

    pub fn toggle_page_jump(&mut self) {
        if self.page_jump_open {
            self.close_page_jump();
        } else {
            self.open_page_jump();
        }
    }

    pub fn open_page_jump(&mut self) {
        if self.total_pages() == 0 || self.loading || self.error.is_some() || self.end_screen {
            return;
        }
        if self.settings_open {
            self.settings_open = false;
            self.settings_appearance = false;
        }
        self.page_jump_open = true;
        self.refresh_controls();
        let opts = web_sys::FocusOptions::new();
        opts.set_prevent_scroll(true);
        let _ = self.dom.page_jump_input.focus_with_options(&opts);
        self.dom.page_jump_input.select();
    }

    pub fn close_page_jump(&mut self) {
        if !self.page_jump_open {
            return;
        }
        self.page_jump_open = false;
        self.refresh_controls();
        self.focus_host_if_safe();
    }

    pub fn commit_page_jump_input(&mut self) {
        let raw = self.dom.page_jump_input.value();
        let Ok(num) = raw.trim().parse::<usize>() else {
            return;
        };
        self.jump_to_page_number(num);
        self.close_page_jump();
    }

    pub fn jump_from_range(&mut self) {
        let raw = self.dom.page_jump_range.value();
        let Ok(num) = raw.trim().parse::<usize>() else {
            return;
        };
        self.jump_to_page_number(num);
    }

    pub fn jump_to_page_index_and_close(&mut self, index: usize) {
        self.scroll_page_jump_to(index);
        self.close_page_jump();
    }

    fn jump_to_page_number(&mut self, one_based: usize) {
        let total = self.total_pages();
        if total == 0 {
            return;
        }
        let idx = one_based.clamp(1, total) - 1;
        self.scroll_page_jump_to(idx);
    }

    fn scroll_page_jump_to(&mut self, index: usize) {
        let total = self.total_pages();
        if total == 0 {
            return;
        }
        let idx = index.min(total - 1);
        self.go_to_page(idx);
        self.refresh_controls();
    }

    pub fn open_settings_appearance(&mut self) {
        self.settings_appearance = true;
        self.refresh_controls();
    }

    pub fn back_to_settings_main(&mut self) {
        if !self.settings_appearance {
            return;
        }
        self.settings_appearance = false;
        self.refresh_controls();
    }

    pub fn set_feed_width_user(&mut self, width: FeedWidth) {
        if self.feed_width == width {
            return;
        }
        self.feed_width = width;
        self.persist();
        self.refresh_shell_classes();
        self.refresh_controls();
    }

    pub fn set_cover_alone_user(&mut self, alone: bool) {
        if self.cover_alone == alone {
            self.refresh_controls();
            return;
        }
        self.cover_alone = alone;
        if self.mode == Mode::Double {
            if self.manifest.is_none() {
                self.refresh_controls();
                return;
            }
            let old_page = self.current_page;
            self.cancel_spread_animation();
            self.reset_spread_layers();
            let pages = self.manifest.as_ref().map(|m| m.pages.clone());
            if let Some(pages) = pages {
                self.spreads = compute_spreads(&pages, self.cover_alone);
            }
            if !self.spreads.is_empty() {
                let index = self.spread_index_for_page(old_page);
                self.spread_index = index;
                self.end_screen = false;
                self.current_page = self.spreads[index]
                    .pages
                    .first()
                    .copied()
                    .unwrap_or(old_page);
                self.render_spread();
            }
        }
        self.refresh_controls();
    }

    pub fn set_auto_tablet_spread_user(&mut self, enabled: bool) {
        if self.auto_tablet_spread == enabled {
            return;
        }
        self.auto_tablet_spread = enabled;
        self.persist();
        if !self.sync_tablet_auto_spread() {
            self.refresh_controls();
        }
    }

    pub fn set_stage_preset_user(&mut self, preset: &str) {
        if preset == "default" {
            self.stage_bg = None;
        } else {
            if stage_preset_gradient(preset).is_none() {
                return;
            }
            self.stage_bg = Some(format!("preset:{preset}"));
        }
        self.persist();
        self.apply_appearance();
        self.refresh_appearance_controls();
    }

    pub fn on_stage_color_input(&mut self) {
        let raw = self.dom.stage_color.value();
        if let Some(color) = parse_hex_color(&raw) {
            self.stage_bg = Some(color);
            self.persist();
            self.apply_appearance();
            self.refresh_appearance_controls();
        }
    }

    pub fn on_stage_hex_change(&mut self) {
        let raw = self.dom.stage_hex.value();
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            self.stage_bg = None;
            self.persist();
            self.apply_appearance();
            self.refresh_appearance_controls();
            return;
        }
        if let Some(color) = parse_hex_color(trimmed) {
            self.stage_bg = Some(color);
            self.persist();
            self.apply_appearance();
            self.refresh_appearance_controls();
        } else {
            let current = self
                .stage_bg
                .as_deref()
                .filter(|value| value.starts_with('#'))
                .unwrap_or("");
            self.dom.stage_hex.set_value(current);
        }
    }

    pub fn on_stage_alpha_input(&mut self) {
        let raw = self.dom.stage_alpha.value();
        let Ok(value) = raw.trim().parse::<u8>() else {
            return;
        };
        self.stage_bg_alpha = value.min(100);
        self.persist();
        self.apply_appearance();
        self.refresh_appearance_controls();
    }

    pub fn on_brightness_input(&mut self) {
        let raw = self.dom.brightness.value();
        let Ok(value) = raw.trim().parse::<u8>() else {
            return;
        };
        self.page_brightness = value.clamp(60, 100);
        self.persist();
        self.apply_appearance();
        self.refresh_appearance_controls();
    }

    pub fn on_sepia_input(&mut self) {
        let raw = self.dom.sepia.value();
        let Ok(value) = raw.trim().parse::<u8>() else {
            return;
        };
        self.page_sepia = value.clamp(0, 60);
        self.persist();
        self.apply_appearance();
        self.refresh_appearance_controls();
    }

    pub fn reset_appearance_user(&mut self) {
        self.stage_bg = None;
        self.stage_bg_alpha = 100;
        self.page_brightness = 100;
        self.page_sepia = 0;
        if matches!(self.theme, Theme::Sepia | Theme::Amoled) {
            self.theme = Theme::Auto;
        }
        self.persist();
        self.refresh_shell_classes();
        self.refresh_controls();
    }
}

/// Событие пришло из элемента внутри `selector`? Учитываем Shadow DOM:
/// `ev.target()` может быть ретаргетирован, поэтому проверяем весь `composed_path()`.
fn event_path_inside(ev: &PointerEvent, selector: &str) -> bool {
    if target_inside(ev.target().as_ref(), selector) {
        return true;
    }
    let path = ev.composed_path();
    for i in 0..path.length() {
        let item = path.get(i);
        let Some(el) = item.dyn_ref::<web_sys::Element>() else {
            continue;
        };
        if el.closest(selector).ok().flatten().is_some() {
            return true;
        }
    }
    false
}

/// Событие пришло из поля ввода? Слушатель keydown висит на `window`, а события
/// из Shadow DOM ретаргетируются к хосту `<manga-reader>`, поэтому `ev.target()`
/// не показывает textarea — проверяем `composed_path()` (реальный путь события).
fn event_in_typing_field(ev: &KeyboardEvent) -> bool {
    if let Some(target) = ev.target() {
        if target_inside(Some(&target), TYPING_SELECTOR) {
            return true;
        }
    }
    let path = ev.composed_path();
    for i in 0..path.length() {
        let item = path.get(i);
        let Some(el) = item.dyn_ref::<web_sys::Element>() else {
            continue;
        };
        if el.closest(TYPING_SELECTOR).ok().flatten().is_some() {
            return true;
        }
    }
    false
}

fn find_touch(list: &web_sys::TouchList, id: i32) -> Option<web_sys::Touch> {
    for i in 0..list.length() {
        if let Some(t) = list.get(i) {
            if t.identifier() == id {
                return Some(t);
            }
        }
    }
    None
}

/// Вычисляет реальные размеры отрисованного изображения внутри контейнера с `object-fit: contain`
/// и максимальный коэффициент масштабирования до CSS 1:1 (ограниченный диапазоном 1.0..=4.0).
pub(crate) fn contain_zoom_bounds(
    nat_w: f64,
    nat_h: f64,
    box_w: f64,
    box_h: f64,
) -> (f64, f64, f64) {
    if nat_w <= 0.0 || nat_h <= 0.0 || box_w <= 0.0 || box_h <= 0.0 {
        return (box_w.max(0.0), box_h.max(0.0), 1.0);
    }
    let scale = (box_w / nat_w).min(box_h / nat_h);
    let ren_w = nat_w * scale;
    let ren_h = nat_h * scale;
    let max_scale = (1.0 / scale).clamp(1.0, 4.0);
    (ren_w, ren_h, max_scale)
}

#[cfg(test)]
mod tests {
    use super::contain_zoom_bounds;

    #[test]
    fn contain_zoom_bounds_handles_portrait_and_landscape_fit_height() {
        let (rw, rh, ms) = contain_zoom_bounds(2000.0, 2832.0, 764.0, 1200.0);
        assert!((rw - 764.0).abs() < 0.01);
        assert!((rh - 1081.824).abs() < 0.1);
        assert!((ms - 2000.0 / 764.0).abs() < 0.01);

        // Узкий скан в широком альбомном окне: раньше nat_w/box_w давал <1.0 и блокировал зум.
        let (lrw, lrh, lms) = contain_zoom_bounds(1200.0, 1706.0, 1309.0, 647.0);
        assert!((lrh - 647.0).abs() < 0.01);
        assert!((lrw - 455.10).abs() < 0.1);
        assert!((lms - 1706.0 / 647.0).abs() < 0.01);

        // Верхний предел 4.0 и безопасный fallback при нулях.
        let (_, _, capped) = contain_zoom_bounds(3500.0, 4000.0, 900.0, 600.0);
        assert!((capped - 4.0).abs() < 0.001);
        assert_eq!(
            contain_zoom_bounds(0.0, 100.0, 800.0, 600.0),
            (800.0, 600.0, 1.0)
        );
    }
}
