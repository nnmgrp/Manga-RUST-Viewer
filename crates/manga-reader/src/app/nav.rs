use super::*;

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

    pub fn set_mode_user(&mut self, mode: Mode) {
        self.explicit_mode = Some(mode);
        if self.mode == mode {
            return;
        }
        self.switch_mode(mode, false);
    }

    pub fn switch_mode(&mut self, new_mode: Mode, initial: bool) {
        if self.manifest.is_none() {
            self.mode = new_mode;
            self.refresh_shell_classes();
            self.refresh_controls();
            return;
        }
        let old_mode = self.mode;
        let mut target = new_mode;
        if target == Mode::Double && self.container_width() < 700 {
            target = Mode::Single;
            if !initial {
                self.show_toast("Узкий экран: открыт одностраничный режим");
            }
        }
        if target == Mode::Double {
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
            self.chrome_timer = None;
            self.chrome_token = self.chrome_token.wrapping_add(1);
            self.chrome_hidden = false;
            self.end_screen = false;
        }
        self.mode = target;
        self.refresh_shell_classes();
        match target {
            Mode::Single => {
                self.dom.main.set_scroll_top(0);
                self.dom
                    .single_viewport
                    .set_class_name(&format!("single-viewport {}", self.fit.css()));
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
        let logical = if self.direction == Direction::Rtl {
            -visual_side
        } else {
            visual_side
        };
        self.step_logical(logical);
    }

    pub fn step_logical(&mut self, delta: i32) {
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
                self.change_single_page(next as usize);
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
                if self.spread_busy {
                    self.pending_spread_steps = (self.pending_spread_steps + delta).clamp(-4, 4);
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
                self.request_spread_step(delta);
            }
        }
    }

    pub fn change_single_page(&mut self, page: usize) {
        let total = self.total_pages();
        if total == 0 || page >= total {
            return;
        }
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
            }
            Mode::Double => {
                self.spread_index = self.spread_index_for_page(page);
                self.end_screen = false;
                self.render_spread();
                self.hide_chrome_for_content();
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
        self.pending_spread_steps = 0;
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
    }

    pub fn end_to_comments(&mut self) {
        if !self.comments_enabled {
            return;
        }
        self.cancel_spread_animation();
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
        self.dom
            .single_viewport
            .set_class_name(&format!("single-viewport {}", self.fit.css()));
        self.render_single();
        self.sync_comments_to_current_page(false);
        self.refresh_controls();
        self.refresh_comments_ui();
        self.refresh_overlays();
        self.preload_around();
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
                self.dom.main.set_scroll_top(0);
                self.current_page = 0;
                self.dom
                    .single_viewport
                    .set_class_name(&format!("single-viewport {}", self.fit.css()));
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
        self.dom
            .single_viewport
            .set_class_name(&format!("single-viewport {}", self.fit.css()));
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
        if self.mode == Mode::Feed {
            return;
        }
        match key.as_str() {
            "ArrowLeft" => {
                self.step_visual(-1);
                ev.prevent_default();
            }
            "ArrowRight" => {
                self.step_visual(1);
                ev.prevent_default();
            }
            "PageDown" => {
                self.step_logical(1);
                ev.prevent_default();
            }
            "PageUp" => {
                self.step_logical(-1);
                ev.prevent_default();
            }
            " " => {
                if ev.shift_key() {
                    self.step_logical(-1);
                } else {
                    self.step_logical(1);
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
        host_node.is_same_node(Some(active_node)) || self.host.contains(Some(active_node))
    }

    pub fn on_stage_pointer_down(&mut self, ev: &PointerEvent, mode: Mode) {
        if self.mode != mode || self.mode == Mode::Feed {
            return;
        }
        if ev.button() != 0 {
            return;
        }
        if self.end_screen {
            return;
        }
        if target_inside(
            ev.target().as_ref(),
            "button, a, .chapter-end, .chrome-hotspot",
        ) {
            return;
        }
        self.ptr_start = Some(PtrStart {
            x: ev.client_x() as f64,
            y: ev.client_y() as f64,
            time: js_sys::Date::now(),
            mode: self.mode,
        });
        let _ = self.host.focus();
    }

    pub fn on_stage_pointer_up(&mut self, ev: &PointerEvent) {
        let Some(start) = self.ptr_start.take() else {
            return;
        };
        if self.mode != start.mode || self.mode == Mode::Feed || self.end_screen {
            return;
        }
        let dx = ev.client_x() as f64 - start.x;
        let dy = ev.client_y() as f64 - start.y;
        let dt = js_sys::Date::now() - start.time;
        let horizontal_pan_locked = self.mode == Mode::Single && self.fit == Fit::Original;
        if !horizontal_pan_locked && dx.abs() > 54.0 && dx.abs() > dy.abs() * 1.15 && dt < 800.0 {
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
        if dx.abs() <= 10.0 && dy.abs() <= 10.0 && dt < 500.0 {
            let rect = if self.mode == Mode::Single {
                self.dom.single_view.get_bounding_client_rect()
            } else {
                self.dom.double_view.get_bounding_client_rect()
            };
            if rect.width() > 0.0 {
                let rel = (ev.client_x() as f64 - rect.left()) / rect.width();
                if rel < 0.28 {
                    self.step_visual(-1);
                } else if rel > 0.72 {
                    self.step_visual(1);
                } else if self.mode == Mode::Single {
                    self.toggle_comments();
                }
            }
        }
    }

    pub fn on_horiz_slider_down(&mut self, ev: &PointerEvent) {
        if self.mode != Mode::Single || self.fit != Fit::Original {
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
        if !self.slider_dragging || self.mode != Mode::Single || self.fit != Fit::Original {
            return;
        }
        self.seek_horiz_from_pointer(ev.client_x() as f64);
    }

    pub fn on_horiz_slider_up(&mut self) {
        self.slider_dragging = false;
    }

    fn seek_horiz_from_pointer(&mut self, client_x: f64) {
        let viewport = &self.dom.single_viewport;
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

    pub fn hide_chrome_for_content(&mut self) {
        self.chrome_timer = None;
        self.chrome_hidden = true;
        self.chrome_token = self.chrome_token.wrapping_add(1);
        self.refresh_shell_classes();
    }

    pub fn show_chrome_for_hover(&mut self) {
        if self.mode != Mode::Double || self.end_screen {
            return;
        }
        self.chrome_timer = None;
        self.chrome_hidden = false;
        self.chrome_token = self.chrome_token.wrapping_add(1);
        self.refresh_shell_classes();
    }

    pub fn on_chrome_hotspot_enter(&mut self, ev: &PointerEvent) {
        if self.mode != Mode::Double || self.end_screen {
            return;
        }
        if ev.pointer_type() == "mouse" {
            self.show_chrome_for_hover();
        } else {
            self.show_chrome(true);
        }
    }

    pub fn on_chrome_hotspot_leave(&mut self, ev: &PointerEvent) {
        if self.mode != Mode::Double || ev.pointer_type() != "mouse" {
            return;
        }
        self.schedule_chrome_hover_hide();
    }

    pub fn on_chrome_header_enter(&mut self, ev: &PointerEvent) {
        if self.mode != Mode::Double || ev.pointer_type() != "mouse" || self.end_screen {
            return;
        }
        self.show_chrome_for_hover();
    }

    pub fn on_chrome_header_leave(&mut self, ev: &PointerEvent) {
        if self.mode != Mode::Double || ev.pointer_type() != "mouse" {
            return;
        }
        self.schedule_chrome_hover_hide();
    }

    pub fn schedule_chrome_hover_hide(&mut self) {
        if self.mode != Mode::Double || self.end_screen || self.settings_open || self.chapters_open
        {
            return;
        }
        self.chrome_token = self.chrome_token.wrapping_add(1);
        let token = self.chrome_token;
        let weak = self.self_ref.clone();
        self.chrome_timer = dom::TimeoutGuard::new(140, move || {
            if let Some(rc) = weak.upgrade() {
                if let Ok(mut app) = rc.try_borrow_mut() {
                    app.chrome_hover_hide_fired(token);
                }
            }
        });
    }

    pub fn chrome_hover_hide_fired(&mut self, token: u32) {
        if token != self.chrome_token {
            return;
        }
        if self.mode == Mode::Double
            && !self.end_screen
            && !self.settings_open
            && !self.chapters_open
        {
            self.chrome_hidden = true;
            self.refresh_shell_classes();
        }
    }

    pub fn show_chrome(&mut self, auto_hide: bool) {
        if self.mode != Mode::Double {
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
            self.schedule_chrome_hide();
        } else {
            self.chrome_token = self.chrome_token.wrapping_add(1);
        }
    }

    pub fn schedule_chrome_hide(&mut self) {
        if self.mode != Mode::Double || self.end_screen {
            return;
        }
        self.chrome_token = self.chrome_token.wrapping_add(1);
        let token = self.chrome_token;
        let weak = self.self_ref.clone();
        self.chrome_timer = dom::TimeoutGuard::new(2600, move || {
            if let Some(rc) = weak.upgrade() {
                if let Ok(mut app) = rc.try_borrow_mut() {
                    app.chrome_timer_fired(token);
                }
            }
        });
    }

    pub fn chrome_timer_fired(&mut self, token: u32) {
        if token != self.chrome_token {
            return;
        }
        if self.mode == Mode::Double
            && !self.end_screen
            && !self.settings_open
            && !self.chapters_open
        {
            self.chrome_hidden = true;
            self.refresh_shell_classes();
        }
    }

    pub fn update_nav_shift(&self) {
        let mut shift = 0.0f64;
        if self.mode == Mode::Single && self.comments_open && !self.is_flow_layout() {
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
        if self.mode == Mode::Double && self.container_width() < 700 {
            self.switch_mode(Mode::Single, true);
            self.show_toast("Узкий экран: открыт одностраничный режим");
        } else if self.mode == Mode::Single {
            let state = self.flow_scroll_state();
            self.refresh_shell_classes();
            if let Some(st) = state {
                if st.reading_comments {
                    self.restore_flow_anchor(st);
                }
            }
            if self.fit == Fit::Original {
                let max_left = self
                    .dom
                    .single_viewport
                    .scroll_width()
                    .saturating_sub(self.dom.single_viewport.client_width());
                let left = self.dom.single_viewport.scroll_left();
                if left > max_left {
                    self.dom.single_viewport.set_scroll_left(max_left);
                }
            } else if self.fit == Fit::Width {
                self.dom.single_viewport.set_scroll_left(0);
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
        self.fit = fit;
        self.persist();
        self.dom
            .single_viewport
            .set_class_name(&format!("single-viewport {}", self.fit.css()));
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
        self.comments_layout = layout;
        self.persist();
        let now_flow = self.is_flow_layout();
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
