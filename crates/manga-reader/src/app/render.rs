use super::*;
use crate::dom::{set_class, set_hidden, set_pressed, set_text};

impl ReaderApp {
    /// Узкая ширина читалки: боковая колонка комментариев рядом со страницей не помещается.
    pub fn is_narrow(&self) -> bool {
        self.container_width() < 720
    }

    /// «Снизу»: комментарии идут потоком под сценой (на любой ширине).
    pub fn is_flow_layout(&self) -> bool {
        self.mode != Mode::Double && self.comments_layout == CommentsLayout::Bottom
    }

    /// На узком экране «Авто» / «Всплывающие» / «Сбоку» показываются как
    /// оверлейная шторка снизу. Сохранённый выбор пользователя не меняется.
    pub fn is_sheet_layout(&self) -> bool {
        self.mode != Mode::Double
            && self.comments_layout != CommentsLayout::Bottom
            && (self.is_narrow() || self.is_touch_portrait())
    }

    pub fn update_flow_metrics(&self) {
        if self.mode == Mode::Single || self.mode == Mode::Feed {
            let height = self.dom.main.client_height().max(200);
            let _ = self
                .dom
                .app
                .style()
                .set_property("--flow-stage-h", &format!("{height}px"));
        }
    }

    pub fn refresh_shell_classes(&self) {
        let mut cls = String::from("mr-app ");
        cls.push_str(self.mode.css());
        if self.comments_open && self.mode != Mode::Double {
            cls.push_str(" comments-open");
        }
        cls.push(' ');
        if self.is_flow_layout() {
            cls.push_str("layout-flow");
        } else if self.is_sheet_layout() {
            cls.push_str("layout-sheet");
        } else {
            cls.push_str(self.comments_layout.css());
        }
        if self.stage_bg.is_some() && self.stage_bg_alpha > 0 {
            cls.push_str(" has-stage-bg");
        }
        cls.push_str(if self.direction == Direction::Rtl {
            " dir-rtl"
        } else {
            " dir-ltr"
        });
        cls.push(' ');
        cls.push_str(self.progress_pos.css());
        if self.is_chrome_overlay() {
            cls.push_str(" chrome-overlay");
            if self.chrome_hidden && !self.chrome_pinned_open() {
                cls.push_str(" chrome-hidden");
            }
        }
        if self.settings_open {
            cls.push_str(" settings-open");
        }
        if self.end_screen {
            cls.push_str(" end-open");
        }
        if self.is_touch_ui() {
            cls.push_str(" is-touch");
        }
        if self.is_phone_touch() {
            cls.push_str(" is-phone");
        }
        if self.is_touch_portrait() {
            cls.push_str(" is-touch-portrait");
        }
        if self.is_tablet_landscape() {
            cls.push_str(" is-tablet-landscape");
        }
        if self.zoom_scale > 1.01 {
            cls.push_str(" is-zoomed");
        }
        self.dom.app.set_class_name(&cls);
        let _ = self.root.set_attribute("data-theme", self.theme.css());
        self.apply_appearance();
        if self.is_flow_layout() {
            self.update_flow_metrics();
        }
        self.update_nav_shift();
    }

    pub fn apply_appearance(&self) {
        let style = self.dom.app.style();
        let resolved = self.stage_bg.as_deref().and_then(|value| {
            if let Some(id) = value.strip_prefix("preset:") {
                stage_preset_gradient(id).map(str::to_string)
            } else {
                parse_hex_color(value)
            }
        });
        match resolved {
            Some(css) => {
                let _ = style.set_property("--stage-custom", &css);
            }
            None => {
                let _ = style.remove_property("--stage-custom");
            }
        }
        let alpha = if self.stage_bg.is_some() {
            self.stage_bg_alpha as f64 / 100.0
        } else {
            0.0
        };
        let _ = style.set_property("--stage-custom-alpha", &format!("{alpha:.2}"));
        let jump_palette = if self.stage_bg_alpha >= 35 {
            match self.stage_bg.as_deref() {
                Some(value) if value.starts_with("preset:") => Some(("#f2f3f6", "#0b0c10")),
                Some(value) => relative_luminance(value).map(|lum| {
                    if lum < 0.45 {
                        ("#f2f3f6", "#0b0c10")
                    } else {
                        ("#15171c", "#ffffff")
                    }
                }),
                None => None,
            }
        } else {
            None
        };
        match jump_palette {
            Some((color, halo)) => {
                let _ = style.set_property("--jump-color", color);
                let _ = style.set_property("--jump-halo", halo);
            }
            None => {
                let _ = style.remove_property("--jump-color");
                let _ = style.remove_property("--jump-halo");
            }
        }
        let mut filters: Vec<String> = Vec::new();
        if self.page_brightness < 100 {
            filters.push(format!(
                "brightness({:.2})",
                self.page_brightness as f64 / 100.0
            ));
        }
        if self.page_sepia > 0 {
            filters.push(format!("sepia({:.2})", self.page_sepia as f64 / 100.0));
        }
        if filters.is_empty() {
            let _ = style.remove_property("--page-filter");
        } else {
            let _ = style.set_property("--page-filter", &filters.join(" "));
        }
        let _ = style.set_property("--feed-max-w", self.feed_width.css());
        set_class(
            &self.dom.app,
            "has-stage-bg",
            self.stage_bg.is_some() && self.stage_bg_alpha > 0,
        );
    }

    pub fn refresh_appearance_controls(&mut self) {
        set_hidden(&self.dom.settings_main, self.settings_appearance);
        set_hidden(&self.dom.settings_appearance, !self.settings_appearance);
        let has_custom = matches!(self.theme, Theme::Sepia | Theme::Amoled)
            || self.stage_bg.is_some()
            || self.page_brightness < 100
            || self.page_sepia > 0;
        set_class(&self.dom.sp_appearance_btn, "has-custom", has_custom);
        set_hidden(&self.dom.feed_width_section, self.mode != Mode::Feed);
        set_hidden(&self.dom.cover_alone_section, self.mode != Mode::Double);
        set_hidden(
            &self.dom.auto_tablet_spread_section,
            !self.is_tablet_auto_spread_eligible(),
        );
        for (width, btn) in &self.dom.feed_width_opts {
            set_pressed(btn, *width == self.feed_width);
        }
        for (alone, btn) in &self.dom.cover_alone_opts {
            set_pressed(btn, *alone == self.cover_alone);
        }
        for (enabled, btn) in &self.dom.auto_tablet_spread_opts {
            set_pressed(btn, *enabled == self.auto_tablet_spread);
        }
        for (pos, btn) in &self.dom.progress_opts {
            set_pressed(btn, *pos == self.progress_pos);
        }
        for el in qsa(&self.dom.stage_presets, ".sp-preset") {
            let id = el.get_attribute("data-preset").unwrap_or_default();
            let active = match self.stage_bg.as_deref() {
                None => id == "default",
                Some(value) => value == format!("preset:{id}"),
            };
            set_class(&el, "active", active);
            let _ = el.set_attribute("aria-pressed", if active { "true" } else { "false" });
        }
        let hex_value = self
            .stage_bg
            .as_deref()
            .filter(|value| value.starts_with('#'));
        self.dom
            .stage_color
            .set_value(hex_value.unwrap_or("#101010"));
        self.dom.stage_hex.set_value(hex_value.unwrap_or(""));
        self.dom
            .stage_alpha
            .set_value(&self.stage_bg_alpha.to_string());
        set_text(
            &self.dom.stage_alpha_val,
            &format!("{}%", self.stage_bg_alpha),
        );
        self.dom
            .brightness
            .set_value(&self.page_brightness.to_string());
        set_text(
            &self.dom.brightness_val,
            &format!("{}%", self.page_brightness),
        );
        self.dom.sepia.set_value(&self.page_sepia.to_string());
        set_text(&self.dom.sepia_val, &format!("{}%", self.page_sepia));
    }

    pub fn effective_fit(&self) -> Fit {
        if self.is_touch_portrait() {
            Fit::Height
        } else {
            self.fit
        }
    }

    pub fn refresh_controls(&mut self) {
        let hide_double = self.is_touch_ui() || !self.can_use_double();
        for (mode, btn) in &self.dom.mode_btns {
            let active = *mode == self.mode
                || (hide_double && self.mode == Mode::Double && *mode == Mode::Single);
            set_pressed(btn, active);
        }
        let active_seg = if self.mode == Mode::Feed {
            "feed"
        } else {
            "single"
        };
        let _ = self.dom.mode_seg.set_attribute("data-active", active_seg);
        self.refresh_fullscreen_ui();
        for (fit, btn) in &self.dom.fit_btns {
            set_pressed(btn, *fit == self.fit);
        }
        for (theme, btn) in &self.dom.theme_opts {
            set_pressed(btn, *theme == self.theme);
        }
        for (chrome_mode, btn) in &self.dom.chrome_opts {
            set_pressed(btn, *chrome_mode == self.chrome_mode);
            if self.mode == Mode::Double {
                // В Double автоскрытие всегда активно: кнопка реально
                // блокируется, чтобы не создавать ложного «закреплённого» состояния.
                let _ = btn.set_attribute("disabled", "");
                let _ = btn.set_attribute(
                    "title",
                    "В двустраничном режиме панель всегда автоскрывается",
                );
            } else {
                let _ = btn.remove_attribute("disabled");
                let _ = btn.remove_attribute("title");
            }
        }
        let narrow = self.is_narrow();
        for (layout, btn) in &self.dom.layout_opts {
            set_pressed(btn, *layout == self.comments_layout);
            if *layout == CommentsLayout::Pinned {
                if narrow {
                    // Колонка сбоку не помещается: показываем шторку, выбор не трогаем.
                    let _ = btn.set_attribute("disabled", "");
                    let _ = btn.set_attribute("title", "Доступно на широком экране");
                } else {
                    let _ = btn.remove_attribute("disabled");
                    let _ = btn.remove_attribute("title");
                }
            }
        }
        for (dir, btn) in &self.dom.dir_opts {
            set_pressed(btn, *dir == self.direction);
        }
        if let Some(rec) = self.recommended_direction {
            let mismatch = self.direction != rec;
            set_hidden(&self.dom.dir_hint, false);
            let hint = if mismatch {
                format!(
                    "Автор задумал: {} · выбрано {}",
                    rec.label_long(),
                    self.direction.label_short()
                )
            } else {
                format!("Автор задумал: {}", rec.label_long())
            };
            set_text(&self.dom.dir_hint, &hint);
            set_class(&self.dom.dir_hint, "mismatch", mismatch);
        } else {
            set_hidden(&self.dom.dir_hint, true);
            set_text(&self.dom.dir_hint, "");
            set_class(&self.dom.dir_hint, "mismatch", false);
        }
        let (left_label, right_label) = if self.direction == Direction::Rtl {
            ("Следующая страница", "Предыдущая страница")
        } else {
            ("Предыдущая страница", "Следующая страница")
        };
        for btn in &self.dom.nav_lefts {
            let _ = btn.set_attribute("aria-label", left_label);
            let _ = btn.set_attribute("title", left_label);
        }
        for btn in &self.dom.nav_rights {
            let _ = btn.set_attribute("aria-label", right_label);
            let _ = btn.set_attribute("title", right_label);
        }
        set_hidden(&self.dom.settings_pop, !self.settings_open);
        set_class(&self.dom.settings_wrap, "open", self.settings_open);
        let _ = self.dom.settings_toggle.set_attribute(
            "aria-expanded",
            if self.settings_open { "true" } else { "false" },
        );
        self.refresh_appearance_controls();

        let total = self.total_pages();
        if total == 0 {
            let _ = self.dom.progress_fill.style().set_property("width", "0%");
        } else if self.mode == Mode::Double {
            if let Some(spread) = self.spreads.get(self.spread_index) {
                let end = spread.pages.last().copied().unwrap_or(0) + 1;
                let pct = (end as f64 / total as f64 * 100.0).clamp(0.0, 100.0);
                let _ = self
                    .dom
                    .progress_fill
                    .style()
                    .set_property("width", &format!("{pct:.2}%"));
            }
        } else {
            let current = (self.current_page + 1).min(total);
            let pct = (current as f64 / total as f64 * 100.0).clamp(0.0, 100.0);
            let _ = self
                .dom
                .progress_fill
                .style()
                .set_property("width", &format!("{pct:.2}%"));
        }
        self.refresh_page_jump();
        self.refresh_end_visibility();
        self.refresh_chapters_ui();
        self.refresh_comments_ui();
        // Событие хосту о смене страницы — с дедупликацией внутри.
        self.emit_page_change();
    }

    pub fn refresh_overlays(&self) {
        set_hidden(&self.dom.loading_overlay, !self.loading);
        let has_error = self.error.is_some();
        set_hidden(&self.dom.error_overlay, !has_error);
        if let Some(err) = &self.error {
            set_text(&self.dom.error_text, err);
        }
        self.refresh_end_visibility();
    }

    pub fn apply_manifest(
        &mut self,
        manifest: Manifest,
        comments_url: Option<String>,
        comments_api: Option<String>,
        chapters_url: Option<String>,
    ) -> bool {
        if manifest.pages.is_empty() {
            self.apply_load_error("В манифесте нет страниц для отображения.".to_string());
            return false;
        }
        let chapter_id = manifest.id.trim().to_string();
        let series = manifest.series.trim().to_string();
        let title = manifest.title.trim().to_string();
        let badge = manifest.chapter_label.trim().to_string();
        let default_mode = manifest
            .default_mode
            .as_deref()
            .and_then(Mode::parse)
            .unwrap_or(Mode::Single);
        let manifest_dir = manifest
            .reading_direction
            .as_deref()
            .and_then(Direction::parse);
        self.current_series_key = compute_series_key(&manifest, chapters_url.as_deref());
        self.recommended_direction = manifest_dir;
        self.double_dir_warned = false;
        let saved_dir = self
            .current_series_key
            .as_deref()
            .and_then(|key| self.series_directions.get(key).copied());
        self.direction = saved_dir
            .or(self.explicit_direction)
            .or(manifest_dir)
            .unwrap_or(Direction::Rtl);

        let cover_alone = manifest.cover_alone.unwrap_or(true);
        self.cover_alone = cover_alone;
        self.cancel_spread_animation();
        self.cancel_single_animation();
        self.cancel_sheet_anim();
        self.feed_last_scroll_y = 0;
        self.feed_scroll_accum = 0;
        self.spreads = compute_spreads(&manifest.pages, cover_alone);
        self.page_urls = manifest.pages.iter().map(|p| p.url.clone()).collect();
        if self.current_page >= self.page_urls.len() {
            self.current_page = 0;
        }
        self.comments_url = comments_url;
        self.comments_api = comments_api;
        self.comments_sending = false;
        self.comments_next_cursor = None;
        self.comments_loading_more = false;
        self.comments_debounce_timer = None;
        self.comments_req_token = self.comments_req_token.wrapping_add(1);
        self.comments_supports_pages = false;
        self.comments_page_counts.clear();
        self.comments_chapter_count = None;
        self.comments_loaded_scope = None;
        self.comments_liking.clear();
        self.can_moderate = false;
        self.open_comment_menu = None;
        self.confirm_comment_action = None;
        self.comments_loading = self.comments_api.is_some() || self.comments_url.is_some();
        self.comments_loaded = false;
        self.comments_error = None;
        self.comments = CommentsData::default();
        self.chapters_loading = chapters_url.is_some();
        self.chapters_loaded = chapters_url.is_none();
        self.chapters_error = None;
        self.chapters_open = false;
        self.chapters_finished = false;
        self.forum_url_template = None;
        self.forum_base_url = None;
        self.forum_enabled = None;
        self.hide_forum = None;
        self.auth_config = None;
        self.chapters.clear();
        self.comments_thread_page = 0;
        self.pending_page = None;
        self.comments_scroll_mem.clear();
        self.chapter_scroll = 0;
        self.likes.clear();
        self.spread_index = 0;
        self.double_entry_page = 0;
        self.end_screen = false;
        self.chrome_hidden = false;
        self.loading = false;
        self.error = None;

        if series.is_empty() {
            set_hidden(&self.dom.series, true);
            set_text(&self.dom.series, "");
        } else {
            set_hidden(&self.dom.series, false);
            set_text(&self.dom.series, &series);
        }
        set_text(
            &self.dom.chapter_title,
            if title.is_empty() {
                "Без названия"
            } else {
                &title
            },
        );
        if badge.is_empty() {
            set_hidden(&self.dom.chapter_capsule_label, true);
            set_text(&self.dom.chapter_capsule_label, "");
        } else {
            set_hidden(&self.dom.chapter_capsule_label, false);
            set_text(&self.dom.chapter_capsule_label, &badge);
        }
        if self.standalone {
            let doc_title = match (series.is_empty(), title.is_empty()) {
                (false, false) => format!("{title} — {series}"),
                (false, true) => series.clone(),
                (true, false) => title.clone(),
                (true, true) => "Manga Rust Viewer".to_string(),
            };
            let _ = document().set_title(&doc_title);
        }

        self.manifest = Some(manifest);
        self.build_feed_pages();
        let mode = self.explicit_mode.unwrap_or(default_mode);
        self.mode = Mode::Single;
        self.switch_mode(mode, true);
        if self.is_flow_layout() {
            self.dom.main.set_scroll_top(0);
            self.dom.feed_scroll.set_scroll_top(0);
        }
        self.refresh_overlays();
        self.reveal_chrome_after_manifest();
        self.focus_host_if_safe();
        // Событие хосту: глава загружена (первое срабатывание = готовность).
        self.emitted_page = None;
        self.emit(
            "mrv-chapter-change",
            &js_object(&[
                ("id", JsValue::from_str(&chapter_id)),
                ("pages", JsValue::from(self.page_urls.len() as u32)),
                ("series", JsValue::from_str(&series)),
                ("title", JsValue::from_str(&title)),
                ("chapterLabel", JsValue::from_str(&badge)),
                ("manifest", JsValue::from_str(&self.manifest_url)),
                ("inline", JsValue::from_bool(self.manifest_url.is_empty())),
            ]),
        );
        self.comments_url.is_some() || self.comments_api.is_some()
    }

    /// Показать шапку при открытии главы (1200мс) и мягко убрать,
    /// если курсор не в верхней зоне. Возврат фокуса на хост после смены главы.
    pub fn reveal_chrome_after_manifest(&mut self) {
        if !self.is_chrome_overlay() {
            return;
        }
        if self.chrome_hidden {
            self.chrome_revealed_at_ms = js_sys::Date::now();
        }
        self.chrome_timer = None;
        self.chrome_hidden = false;
        self.chrome_token = self.chrome_token.wrapping_add(1);
        self.refresh_shell_classes();
        if !self.chrome_pointer_in_zone && !self.chrome_pinned_open() {
            self.schedule_chrome_hide_delay(1200);
        }
    }

    pub fn active_single_viewport(&self) -> &HtmlElement {
        let idx = self
            .single_active
            .min(self.dom.single_viewports.len().saturating_sub(1));
        &self.dom.single_viewports[idx]
    }

    pub fn cancel_single_animation(&mut self) {
        self.single_anim_token = self.single_anim_token.wrapping_add(1);
        self.single_animating = false;
        self.single_timer = None;
        self.single_busy = false;
        self.single_listeners.clear();
        for layer in &self.dom.single_layers {
            let _ = layer.style().remove_property("transition");
        }
    }

    pub fn reset_single_layers(&mut self) {
        self.cancel_single_animation();
        self.single_active = 0;
        for (idx, layer) in self.dom.single_layers.iter().enumerate() {
            let _ = layer.style().remove_property("transition");
            if idx == 0 {
                layer.set_class_name("single-layer center");
                set_hidden(layer, false);
            } else {
                layer.set_class_name("single-layer");
                set_hidden(layer, true);
            }
        }
    }

    /// Заполняет конкретный слой Single (viewport + img). Возвращает `(image, src_changed, ready)`.
    fn prepare_single_layer(
        &self,
        idx: usize,
        page_index: usize,
    ) -> (HtmlImageElement, bool, bool) {
        let viewport = &self.dom.single_viewports[idx];
        let image = &self.dom.single_imgs[idx];
        let url = self.page_urls[page_index].clone();
        let title = self.page_title(page_index);
        let eff_fit = self.effective_fit();
        viewport.set_class_name(&format!("single-viewport {}", eff_fit.css()));
        set_class(image, "errored", false);
        image.set_alt(&title);
        let _ = image.set_attribute("title", &title);
        let dims = self
            .manifest
            .as_ref()
            .and_then(|manifest| manifest.pages.get(page_index))
            .and_then(|page| match (page.width, page.height) {
                (Some(width), Some(height)) if width > 0 && height > 0 => Some((width, height)),
                _ => None,
            });
        let img_style = image.style();
        match eff_fit {
            Fit::Original => {
                if let Some((width, height)) = dims {
                    let _ = img_style.set_property("width", &format!("{width}px"));
                    let _ = img_style.set_property("height", &format!("{height}px"));
                } else {
                    let _ = img_style.remove_property("width");
                    let _ = img_style.remove_property("height");
                }
            }
            Fit::Width | Fit::Height => {
                let _ = img_style.remove_property("width");
                let _ = img_style.remove_property("height");
            }
        }
        let src_changed = image.src() != url;
        if src_changed {
            set_class(image, "loaded", false);
            image.set_src(&url);
        }
        let ready = image.complete() && image.natural_width() > 0;
        if !src_changed {
            set_class(image, "loaded", ready);
        }
        viewport.set_scroll_top(0);
        viewport.set_scroll_left(0);
        (image.clone(), src_changed, ready)
    }

    pub fn render_single(&mut self) {
        let total = self.total_pages();
        if total == 0 || self.dom.single_layers.is_empty() {
            return;
        }
        self.current_page = self.current_page.min(total - 1);
        self.reset_zoom();
        self.cancel_single_animation();
        let token = self.single_anim_token;
        let active = self.single_active.min(self.dom.single_layers.len() - 1);
        self.single_active = active;
        for (idx, layer) in self.dom.single_layers.iter().enumerate() {
            let _ = layer.style().remove_property("transition");
            if idx == active {
                layer.set_class_name("single-layer center");
                set_hidden(layer, false);
            } else {
                layer.set_class_name("single-layer");
                set_hidden(layer, true);
            }
        }
        let (image, src_changed, ready) = self.prepare_single_layer(active, self.current_page);
        if !src_changed && ready {
            self.on_single_image_loaded(active);
        } else if src_changed || !image.complete() {
            let weak = self.self_ref.clone();
            spawn_local(async move {
                wait_image_loaded(&image).await;
                if !single_token_current(&weak, token) {
                    return;
                }
                if !image.complete() || image.natural_width() == 0 {
                    return;
                }
                let _ = JsFuture::from(image.decode()).await;
                if !single_token_current(&weak, token) {
                    return;
                }
                let Some(rc) = weak.upgrade() else {
                    return;
                };
                if let Ok(mut app) = rc.try_borrow_mut() {
                    if app.single_anim_token != token || app.mode != Mode::Single {
                        return;
                    }
                    app.on_single_image_loaded(active);
                };
            });
        }
        if self.effective_fit() == Fit::Original {
            self.on_single_image_loaded(active);
        }
        self.preload_around();
    }

    pub fn request_single_step(&mut self, delta: i32, repeat: bool) {
        let total = self.total_pages();
        if total == 0 || self.dom.single_layers.len() < 2 {
            return;
        }
        let base_page = if self.single_busy {
            self.single_pending_target
        } else {
            self.current_page
        };
        let next = base_page as i32 + delta;
        if next < 0 {
            return;
        }
        if next as usize >= total {
            if delta > 0 {
                self.show_end_screen();
            }
            return;
        }
        let target = next as usize;
        if self.is_flow_layout() {
            self.cancel_single_animation();
            self.change_single_page(target);
            return;
        }
        let now = anim_now_ms();
        let can_animate = !self.single_animating
            && !self.single_busy
            && !repeat
            && now - self.last_single_nav_ms >= 220.0
            && !prefers_reduced_motion();
        self.last_single_nav_ms = now;
        let old_page = self.current_page;
        self.end_screen = false;
        self.single_anim_token = self.single_anim_token.wrapping_add(1);
        let token = self.single_anim_token;
        self.single_animating = can_animate;
        self.single_busy = true;
        let active = self.single_active.min(1);
        let incoming = 1 - active;
        let content_shift = if self.direction == Direction::Rtl {
            delta.signum()
        } else {
            -delta.signum()
        };
        let start_side = if -content_shift > 0 { "right" } else { "left" };
        let outgoing_layer = self.dom.single_layers[active].clone();
        let incoming_layer = self.dom.single_layers[incoming].clone();
        let _ = outgoing_layer.style().remove_property("transition");
        let _ = incoming_layer.style().remove_property("transition");
        outgoing_layer.set_class_name("single-layer center");
        set_hidden(&outgoing_layer, false);
        incoming_layer.set_class_name(&format!("single-layer offscreen-{start_side}"));
        set_hidden(&incoming_layer, false);
        let (image, src_changed, ready) = self.prepare_single_layer(incoming, target);
        self.single_pending_target = target;
        self.single_pending_delta = delta;
        self.single_pending_incoming = incoming;

        if !can_animate && !src_changed && ready {
            self.finish_single_instant(token, old_page);
            return;
        }

        let weak = self.self_ref.clone();
        spawn_local(async move {
            wait_image_loaded(&image).await;
            if !single_token_current(&weak, token) {
                return;
            }
            if image.complete() && image.natural_width() > 0 {
                let _ = JsFuture::from(image.decode()).await;
            }
            if !single_token_current(&weak, token) {
                return;
            }
            let Some(rc) = weak.upgrade() else {
                return;
            };
            if let Ok(mut app) = rc.try_borrow_mut() {
                if app.single_anim_token != token {
                    return;
                }
                if can_animate {
                    app.finish_single_prepare(token, old_page);
                } else {
                    app.finish_single_instant(token, old_page);
                }
            };
        });
    }

    fn finish_single_instant(&mut self, token: u32, old_page: usize) {
        if self.single_anim_token != token {
            return;
        }
        if self.mode != Mode::Single || self.end_screen || self.is_flow_layout() {
            self.cancel_single_animation();
            self.refresh_controls();
            return;
        }
        let target = self.single_pending_target;
        let incoming = self.single_pending_incoming;
        let outgoing = 1 - incoming;
        if target >= self.total_pages() || self.dom.single_layers.len() < 2 {
            self.cancel_single_animation();
            self.refresh_controls();
            return;
        }
        self.reset_zoom();
        let incoming_img = &self.dom.single_imgs[incoming];
        if incoming_img.complete() && incoming_img.natural_width() > 0 {
            set_class(incoming_img, "loaded", true);
        }
        let incoming_viewport = &self.dom.single_viewports[incoming];
        if self.effective_fit() == Fit::Original {
            let max_left = incoming_viewport.scroll_width() - incoming_viewport.client_width();
            incoming_viewport.set_scroll_left((max_left.max(0) as f64 / 2.0).round() as i32);
            incoming_viewport.set_scroll_top(0);
        } else {
            incoming_viewport.set_scroll_left(0);
            incoming_viewport.set_scroll_top(0);
        }
        let outgoing_layer = self.dom.single_layers[outgoing].clone();
        let incoming_layer = self.dom.single_layers[incoming].clone();
        let _ = outgoing_layer.style().remove_property("transition");
        let _ = incoming_layer.style().remove_property("transition");
        outgoing_layer.set_class_name("single-layer");
        set_hidden(&outgoing_layer, true);
        incoming_layer.set_class_name("single-layer center");
        set_hidden(&incoming_layer, false);
        self.single_active = incoming;
        self.single_listeners.clear();
        self.single_animating = false;
        self.single_busy = false;
        self.current_page = target;
        if old_page != target {
            self.on_page_changed(old_page, target);
        }
        self.hide_chrome_on_page_turn();
        self.preload_around();
        self.refresh_controls();
        self.update_horiz_slider();
    }

    pub fn finish_single_prepare(&mut self, token: u32, old_page: usize) {
        if self.single_anim_token != token {
            return;
        }
        if self.mode != Mode::Single || self.end_screen || self.is_flow_layout() {
            self.cancel_single_animation();
            self.refresh_controls();
            return;
        }
        let delta = self.single_pending_delta;
        let incoming = self.single_pending_incoming;
        let active = 1 - incoming;
        let target = self.single_pending_target;
        if target >= self.total_pages() || self.dom.single_layers.len() < 2 {
            self.cancel_single_animation();
            self.refresh_controls();
            return;
        }
        self.reset_zoom();
        let incoming_img = &self.dom.single_imgs[incoming];
        if incoming_img.complete() && incoming_img.natural_width() > 0 {
            set_class(incoming_img, "loaded", true);
        }
        let incoming_viewport = &self.dom.single_viewports[incoming];
        if self.effective_fit() == Fit::Original {
            let max_left = incoming_viewport.scroll_width() - incoming_viewport.client_width();
            incoming_viewport.set_scroll_left((max_left.max(0) as f64 / 2.0).round() as i32);
            incoming_viewport.set_scroll_top(0);
        } else {
            incoming_viewport.set_scroll_left(0);
            incoming_viewport.set_scroll_top(0);
        }
        let outgoing_layer = self.dom.single_layers[active].clone();
        let incoming_layer = self.dom.single_layers[incoming].clone();
        let content_shift = if self.direction == Direction::Rtl {
            delta.signum()
        } else {
            -delta.signum()
        };
        let start_side = if -content_shift > 0 { "right" } else { "left" };
        let end_side = if content_shift > 0 { "right" } else { "left" };

        outgoing_layer.set_class_name("single-layer center");
        incoming_layer.set_class_name(&format!("single-layer offscreen-{start_side}"));
        let _ = outgoing_layer.offset_width();
        let _ = incoming_layer.offset_width();
        self.current_page = target;
        if old_page != target {
            self.on_page_changed(old_page, target);
        }
        self.hide_chrome_on_page_turn();
        self.preload_around();
        let weak = self.self_ref.clone();
        let outgoing_for_raf = outgoing_layer.clone();
        let incoming_for_raf = incoming_layer.clone();
        let callback = Closure::once_into_js(move || {
            let Some(rc) = weak.upgrade() else {
                return;
            };
            if let Ok(mut app) = rc.try_borrow_mut() {
                if app.single_anim_token != token {
                    return;
                }
                app.start_single_slide(token, &outgoing_for_raf, &incoming_for_raf, end_side);
            };
        });
        let func: &js_sys::Function = callback.unchecked_ref();
        let _ = dom::window().request_animation_frame(func);
    }

    pub fn start_single_slide(
        &mut self,
        token: u32,
        outgoing_layer: &HtmlElement,
        incoming_layer: &HtmlElement,
        end_side: &str,
    ) {
        if self.single_anim_token != token || self.mode != Mode::Single {
            return;
        }
        // Обновляем счётчик страниц и прогресс в момент фактического старта слайда,
        // чтобы при медленной загрузке новый номер не висел поверх старой страницы.
        self.refresh_controls();
        let weak = self.self_ref.clone();
        let animated = incoming_layer.clone();
        self.single_listeners.push(
            incoming_layer,
            "transitionend",
            move |ev: web_sys::TransitionEvent| {
                if ev.property_name() != "transform" {
                    return;
                }
                let target_matches = ev
                    .target()
                    .and_then(|target| target.dyn_into::<web_sys::Node>().ok())
                    .map(|node| {
                        let expected: &web_sys::Node = animated.unchecked_ref();
                        node.is_same_node(Some(expected))
                    })
                    .unwrap_or(false);
                if !target_matches {
                    return;
                }
                let Some(rc) = weak.upgrade() else {
                    return;
                };
                if let Ok(mut app) = rc.try_borrow_mut() {
                    if app.single_anim_token != token {
                        return;
                    }
                    app.schedule_single_complete_after(token, 0);
                };
            },
        );
        outgoing_layer.set_class_name(&format!("single-layer offscreen-{end_side} animated"));
        incoming_layer.set_class_name("single-layer center animated");
        self.schedule_single_complete(token);
    }

    pub fn schedule_single_complete(&mut self, token: u32) {
        self.schedule_single_complete_after(token, 370);
    }

    pub fn schedule_single_complete_after(&mut self, token: u32, delay_ms: i32) {
        let weak = self.self_ref.clone();
        self.single_timer = dom::TimeoutGuard::new(delay_ms, move || {
            let Some(rc) = weak.upgrade() else {
                return;
            };
            if let Ok(mut app) = rc.try_borrow_mut() {
                if app.single_anim_token != token {
                    return;
                }
                app.complete_single_slide(token);
            };
        });
    }

    pub fn complete_single_slide(&mut self, token: u32) {
        if self.single_anim_token != token || !self.single_animating || self.mode != Mode::Single {
            return;
        }
        self.single_animating = false;
        let incoming = self.single_pending_incoming;
        let outgoing = 1 - incoming;
        if self.dom.single_layers.len() >= 2 {
            let outgoing_layer = self.dom.single_layers[outgoing].clone();
            let incoming_layer = self.dom.single_layers[incoming].clone();
            let _ = outgoing_layer.style().remove_property("transition");
            let _ = incoming_layer.style().remove_property("transition");
            outgoing_layer.set_class_name("single-layer");
            set_hidden(&outgoing_layer, true);
            incoming_layer.set_class_name("single-layer center");
            set_hidden(&incoming_layer, false);
            self.single_active = incoming;
        }
        self.single_listeners.clear();
        self.single_busy = false;
        self.update_horiz_slider();
    }

    pub fn on_single_image_loaded(&mut self, layer_idx: usize) {
        if layer_idx >= self.dom.single_imgs.len() {
            return;
        }
        set_class(&self.dom.single_imgs[layer_idx], "loaded", true);
        if self.effective_fit() == Fit::Original {
            let viewport = &self.dom.single_viewports[layer_idx];
            let max_left = viewport.scroll_width() - viewport.client_width();
            viewport.set_scroll_left((max_left.max(0) as f64 / 2.0).round() as i32);
            viewport.set_scroll_top(0);
        } else if self.effective_fit() == Fit::Width {
            let viewport = &self.dom.single_viewports[layer_idx];
            viewport.set_scroll_left(0);
            viewport.set_scroll_top(0);
        }
        if layer_idx == self.single_active {
            self.update_horiz_slider();
        }
    }

    pub fn on_single_image_error(&mut self, layer_idx: usize) {
        if let Some(image) = self.dom.single_imgs.get(layer_idx) {
            set_class(image, "errored", true);
        }
        let is_current = layer_idx == self.single_active
            || (self.single_animating && layer_idx == self.single_pending_incoming);
        if is_current && self.mode == Mode::Single {
            let page = self.current_page + 1;
            self.show_toast(&format!("Не удалось загрузить страницу {page}"));
        }
    }

    pub fn cancel_spread_animation(&mut self) {
        self.spread_anim_token = self.spread_anim_token.wrapping_add(1);
        self.spread_animating = false;
        self.spread_timer = None;
        self.spread_busy = false;
        self.spread_listeners.clear();
    }

    pub fn reset_spread_layers(&mut self) {
        self.reset_zoom();
        self.spread_listeners.clear();
        self.cancel_spread_animation();
        for layer in &self.dom.spread_layers {
            layer.set_inner_html("");
            layer.set_class_name("spread-layer");
            let _ = layer.style().remove_property("transition");
            set_hidden(layer, true);
        }
        self.spread_active = 0;
    }

    pub fn populate_spread_layer(
        &mut self,
        layer: &HtmlElement,
        spread: &Spread,
    ) -> Vec<HtmlImageElement> {
        layer.set_inner_html("");
        let spread_el = if spread.pages.len() >= 2 {
            div("spread pair")
        } else {
            div("spread single")
        };
        let mut images = Vec::new();
        for &page_index in &spread.pages {
            if page_index >= self.page_urls.len() {
                continue;
            }
            let url = self.page_urls[page_index].clone();
            let title = self.page_title(page_index);
            let page = div("spread-page");
            let image = img("spread-img");
            image.set_alt(&title);
            let _ = image.set_attribute("title", &title);
            let image_for_error = image.clone();
            self.spread_listeners
                .push(&image, "error", move |_ev: web_sys::Event| {
                    let _ = image_for_error.class_list().add_1("errored");
                });
            let _ = page.append_child(&image);
            let _ = spread_el.append_child(&page);
            image.set_src(&url);
            images.push(image);
        }
        let _ = layer.append_child(&spread_el);
        images
    }

    pub fn render_spread(&mut self) {
        let Some(spread) = self.spreads.get(self.spread_index).cloned() else {
            return;
        };
        self.reset_spread_layers();
        if let Some(&first) = spread.pages.first() {
            self.current_page = first;
        }
        if let Some(layer) = self.dom.spread_layers.first().cloned() {
            layer.set_class_name("spread-layer center");
            set_hidden(&layer, false);
            self.populate_spread_layer(&layer, &spread);
        }
        self.preload_around();
    }

    pub fn request_spread_step(&mut self, delta: i32, repeat: bool) {
        if self.spreads.is_empty() || self.dom.spread_layers.len() < 2 {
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
        let target = next as usize;
        let Some(spread) = self.spreads.get(target).cloned() else {
            return;
        };
        let now = anim_now_ms();
        let can_animate = !self.spread_animating
            && !self.spread_busy
            && !repeat
            && now - self.last_spread_nav_ms >= 220.0
            && !prefers_reduced_motion();
        self.last_spread_nav_ms = now;
        let old_page = self.current_page;
        self.spread_index = target;
        self.current_page = spread.pages.first().copied().unwrap_or(0);
        if old_page != self.current_page {
            self.on_page_changed(old_page, self.current_page);
        }
        self.hide_chrome_on_page_turn();
        self.preload_around();
        self.refresh_controls();
        if !can_animate {
            self.cancel_spread_animation();
            self.render_spread();
            return;
        }
        self.spread_anim_token = self.spread_anim_token.wrapping_add(1);
        let token = self.spread_anim_token;
        self.spread_animating = true;
        self.spread_busy = true;
        let active = self.spread_active.min(1);
        let incoming = 1 - active;
        let content_shift = if self.direction == Direction::Rtl {
            delta.signum()
        } else {
            -delta.signum()
        };
        let start_side = if -content_shift > 0 { "right" } else { "left" };
        let outgoing_layer = self.dom.spread_layers[active].clone();
        let incoming_layer = self.dom.spread_layers[incoming].clone();
        outgoing_layer.set_class_name("spread-layer center");
        set_hidden(&outgoing_layer, false);
        incoming_layer.set_class_name(&format!("spread-layer offscreen-{start_side}"));
        set_hidden(&incoming_layer, false);
        let images = self.populate_spread_layer(&incoming_layer, &spread);
        self.spread_pending_target = target;
        self.spread_pending_delta = delta;
        self.spread_pending_incoming = incoming;

        let weak = self.self_ref.clone();
        spawn_local(async move {
            for image in images {
                wait_image_loaded(&image).await;
                if !spread_token_current(&weak, token) {
                    return;
                }
                if image.complete() && image.natural_width() > 0 {
                    let _ = JsFuture::from(image.decode()).await;
                }
                if !spread_token_current(&weak, token) {
                    return;
                }
            }
            let Some(rc) = weak.upgrade() else {
                return;
            };
            if let Ok(mut app) = rc.try_borrow_mut() {
                if app.spread_anim_token != token {
                    return;
                }
                app.finish_spread_prepare(token);
            };
        });
    }

    pub fn finish_spread_prepare(&mut self, token: u32) {
        if self.spread_anim_token != token {
            return;
        }
        if self.mode != Mode::Double || self.end_screen {
            self.cancel_spread_animation();
            return;
        }
        let delta = self.spread_pending_delta;
        let incoming = self.spread_pending_incoming;
        let active = 1 - incoming;
        if self.spread_pending_target >= self.spreads.len() || self.dom.spread_layers.len() < 2 {
            self.cancel_spread_animation();
            return;
        }
        self.reset_zoom();
        let outgoing_layer = self.dom.spread_layers[active].clone();
        let incoming_layer = self.dom.spread_layers[incoming].clone();
        let content_shift = if self.direction == Direction::Rtl {
            delta.signum()
        } else {
            -delta.signum()
        };
        let start_side = if -content_shift > 0 { "right" } else { "left" };
        let end_side = if content_shift > 0 { "right" } else { "left" };

        outgoing_layer.set_class_name("spread-layer center");
        incoming_layer.set_class_name(&format!("spread-layer offscreen-{start_side}"));
        let _ = outgoing_layer.offset_width();
        let _ = incoming_layer.offset_width();
        let weak = self.self_ref.clone();
        let outgoing_for_raf = outgoing_layer.clone();
        let incoming_for_raf = incoming_layer.clone();
        let callback = Closure::once_into_js(move || {
            let Some(rc) = weak.upgrade() else {
                return;
            };
            if let Ok(mut app) = rc.try_borrow_mut() {
                if app.spread_anim_token != token {
                    return;
                }
                app.start_spread_slide(token, &outgoing_for_raf, &incoming_for_raf, end_side);
            };
        });
        let func: &js_sys::Function = callback.unchecked_ref();
        let _ = dom::window().request_animation_frame(func);
    }

    pub fn start_spread_slide(
        &mut self,
        token: u32,
        outgoing_layer: &HtmlElement,
        incoming_layer: &HtmlElement,
        end_side: &str,
    ) {
        if self.spread_anim_token != token || self.mode != Mode::Double {
            return;
        }
        let weak = self.self_ref.clone();
        let animated = incoming_layer.clone();
        self.spread_listeners.push(
            incoming_layer,
            "transitionend",
            move |ev: web_sys::TransitionEvent| {
                if ev.property_name() != "transform" {
                    return;
                }
                let target_matches = ev
                    .target()
                    .and_then(|target| target.dyn_into::<web_sys::Node>().ok())
                    .map(|node| {
                        let expected: &web_sys::Node = animated.unchecked_ref();
                        node.is_same_node(Some(expected))
                    })
                    .unwrap_or(false);
                if !target_matches {
                    return;
                }
                let Some(rc) = weak.upgrade() else {
                    return;
                };
                if let Ok(mut app) = rc.try_borrow_mut() {
                    if app.spread_anim_token != token {
                        return;
                    }
                    app.schedule_spread_complete_after(token, 0);
                };
            },
        );
        outgoing_layer.set_class_name(&format!("spread-layer offscreen-{end_side} animated"));
        incoming_layer.set_class_name("spread-layer center animated");
        self.schedule_spread_complete(token);
    }

    pub fn schedule_spread_complete(&mut self, token: u32) {
        self.schedule_spread_complete_after(token, 370);
    }

    pub fn schedule_spread_complete_after(&mut self, token: u32, delay_ms: i32) {
        let weak = self.self_ref.clone();
        self.spread_timer = dom::TimeoutGuard::new(delay_ms, move || {
            let Some(rc) = weak.upgrade() else {
                return;
            };
            if let Ok(mut app) = rc.try_borrow_mut() {
                if app.spread_anim_token != token {
                    return;
                }
                app.complete_spread_slide(token);
            };
        });
    }

    pub fn complete_spread_slide(&mut self, token: u32) {
        if self.spread_anim_token != token || !self.spread_animating || self.mode != Mode::Double {
            return;
        }
        self.spread_animating = false;
        let incoming = self.spread_pending_incoming;
        let outgoing = 1 - incoming;
        if self.dom.spread_layers.len() >= 2 {
            let outgoing_layer = self.dom.spread_layers[outgoing].clone();
            let incoming_layer = self.dom.spread_layers[incoming].clone();
            outgoing_layer.set_class_name("spread-layer");
            set_hidden(&outgoing_layer, true);
            outgoing_layer.set_inner_html("");
            incoming_layer.set_class_name("spread-layer center");
            set_hidden(&incoming_layer, false);
            self.spread_active = incoming;
        }
        self.spread_listeners.clear();
        self.spread_busy = false;
    }

    pub fn preload_around(&mut self) {
        let total = self.total_pages();
        if total == 0 || self.manifest.is_none() {
            self.preload_imgs.clear();
            return;
        }
        let mut wanted: HashSet<usize> = HashSet::new();
        match self.mode {
            Mode::Single => {
                for delta in [-1i32, 1] {
                    let idx = self.current_page as i32 + delta;
                    if idx >= 0 && (idx as usize) < total {
                        wanted.insert(idx as usize);
                    }
                }
            }
            Mode::Double => {
                for spread_delta in [-1i32, 1] {
                    let idx = self.spread_index as i32 + spread_delta;
                    if idx >= 0 {
                        if let Some(spread) = self.spreads.get(idx as usize) {
                            for &page in &spread.pages {
                                wanted.insert(page);
                            }
                        }
                    }
                }
            }
            Mode::Feed => {
                // The feed manages its own lazy loading window.
            }
        }
        self.preload_imgs.retain(|idx, _| wanted.contains(idx));
        for idx in wanted {
            if self.preload_imgs.contains_key(&idx) {
                continue;
            }
            if idx >= self.page_urls.len() {
                continue;
            }
            let image = img("mrv-preload");
            image.set_src(&self.page_urls[idx]);
            let img_for_decode = image.clone();
            spawn_local(async move {
                wait_image_loaded(&img_for_decode).await;
                if img_for_decode.complete() && img_for_decode.natural_width() > 0 {
                    let _ = JsFuture::from(img_for_decode.decode()).await;
                }
            });
            self.preload_imgs.insert(idx, image);
        }
    }

    pub fn update_horiz_slider(&self) {
        let viewport = self.active_single_viewport();
        let show = self.mode == Mode::Single
            && self.effective_fit() == Fit::Original
            && !self.single_animating
            && viewport.scroll_width() > viewport.client_width();
        set_hidden(&self.dom.horiz_progress, !show);
        if !show {
            return;
        }
        let track = &self.dom.horiz_progress;
        let thumb = &self.dom.horiz_scroll;
        let track_w = track.client_width().max(1);
        let thumb_w = (track_w as f64 * viewport.client_width() as f64
            / viewport.scroll_width().max(1) as f64)
            .max(28.0)
            .min(track_w as f64) as i32;
        let max_left = (viewport.scroll_width() - viewport.client_width()).max(1);
        let ratio = viewport.scroll_left() as f64 / max_left as f64;
        let _ = thumb.style().set_property("width", &format!("{thumb_w}px"));
        let _ = thumb.style().set_property(
            "left",
            &format!("{:.1}px", ratio * (track_w - thumb_w) as f64),
        );
    }

    pub fn on_single_hscroll(&mut self, layer_idx: usize) {
        if layer_idx == self.single_active
            && self.mode == Mode::Single
            && self.effective_fit() == Fit::Original
        {
            self.update_horiz_slider();
        }
    }

    pub fn on_single_flow_wheel(&mut self, ev: &web_sys::WheelEvent) {
        if self.mode != Mode::Single
            || self.effective_fit() != Fit::Original
            || !self.is_flow_layout()
        {
            return;
        }
        let abs_dy = ev.delta_y().abs();
        let abs_dx = ev.delta_x().abs();
        if abs_dx > abs_dy {
            return;
        }
        let step = if abs_dy > 0.0 && abs_dy < 2.0 {
            48.0 * ev.delta_mode() as f64 + 48.0
        } else {
            abs_dy.max(0.0)
        };
        let delta = if ev.delta_y() > 0.0 { 1 } else { -1 };
        let main = &self.dom.main;
        let max = (main.scroll_height() - main.client_height()).max(0);
        let amount = (step * 1.4).round() as i32;
        let next = (main.scroll_top() + delta * amount).clamp(0, max);
        if next != main.scroll_top() {
            main.set_scroll_top(next);
            let _ = ev.prevent_default();
        }
    }

    pub fn show_toast(&mut self, message: &str) {
        set_text(&self.dom.toast, message);
        set_class(&self.dom.toast, "show", false);
        set_hidden(&self.dom.toast, false);
        let _ = self.dom.toast.offset_width();
        set_class(&self.dom.toast, "show", true);
    }

    pub fn toggle_settings(&mut self) {
        self.settings_open = !self.settings_open;
        if self.settings_open {
            self.page_jump_open = false;
        } else {
            self.settings_appearance = false;
        }
        self.refresh_controls();
        if !self.settings_open && self.is_chrome_overlay() && !self.chrome_pointer_in_zone {
            self.schedule_chrome_hide_delay(CHROME_HIDE_DELAY_MS);
        }
    }

    pub fn close_settings(&mut self) {
        if !self.settings_open {
            return;
        }
        self.settings_open = false;
        self.settings_appearance = false;
        self.refresh_controls();
        if self.is_chrome_overlay() && !self.chrome_pointer_in_zone {
            self.schedule_chrome_hide_delay(CHROME_HIDE_DELAY_MS);
        }
        self.focus_host_if_safe();
    }
}

async fn wait_image_loaded(image: &HtmlImageElement) {
    if image.complete() {
        return;
    }
    struct Guard {
        image: HtmlImageElement,
        listeners: Option<(Closure<dyn FnMut()>, Closure<dyn FnMut()>)>,
    }
    impl Drop for Guard {
        fn drop(&mut self) {
            if let Some((on_load, on_error)) = self.listeners.take() {
                let _ = self
                    .image
                    .remove_event_listener_with_callback("load", on_load.as_ref().unchecked_ref());
                let _ = self.image.remove_event_listener_with_callback(
                    "error",
                    on_error.as_ref().unchecked_ref(),
                );
            }
        }
    }
    let mut guard = Guard {
        image: image.clone(),
        listeners: None,
    };
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        let done = Rc::new(std::cell::Cell::new(false));
        let make = || {
            let resolve = resolve.clone();
            let done = done.clone();
            Closure::<dyn FnMut()>::new(move || {
                if done.replace(true) {
                    return;
                }
                let _ = resolve.call0(&JsValue::UNDEFINED);
            })
        };
        let on_load = make();
        let on_error = make();
        let _ = image.add_event_listener_with_callback("load", on_load.as_ref().unchecked_ref());
        let _ = image.add_event_listener_with_callback("error", on_error.as_ref().unchecked_ref());
        guard.listeners = Some((on_load, on_error));
    });
    let _ = JsFuture::from(promise).await;
    drop(guard);
}

fn relative_luminance(hex: &str) -> Option<f64> {
    let normalized = parse_hex_color(hex)?;
    let channel = |start: usize| -> Option<f64> {
        let value = u8::from_str_radix(normalized.get(start..start + 2)?, 16).ok()? as f64 / 255.0;
        Some(if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        })
    };
    let r = channel(1)?;
    let g = channel(3)?;
    let b = channel(5)?;
    Some(0.2126 * r + 0.7152 * g + 0.0722 * b)
}

pub(crate) fn prefers_reduced_motion() -> bool {
    dom::window()
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .map(|query| query.matches())
        .unwrap_or(false)
}

impl ReaderApp {
    pub(crate) fn is_touch_ui(&self) -> bool {
        if has_fine_hover_pointer() && !self.last_pointer_touch {
            return false;
        }
        if is_coarse_pointer() {
            return true;
        }
        self.last_pointer_touch
    }
}

pub(crate) fn has_fine_hover_pointer() -> bool {
    dom::window()
        .match_media("(hover: hover) and (pointer: fine)")
        .ok()
        .flatten()
        .map(|query| query.matches())
        .unwrap_or(false)
}

pub(crate) fn is_coarse_pointer() -> bool {
    let coarse = dom::window()
        .match_media("(hover: none), (pointer: coarse)")
        .ok()
        .flatten()
        .map(|query| query.matches())
        .unwrap_or(false);
    coarse && !has_fine_hover_pointer()
}

fn anim_now_ms() -> f64 {
    dom::window()
        .performance()
        .map(|perf| perf.now())
        .unwrap_or(0.0)
}

fn spread_token_current(weak: &Weak<RefCell<ReaderApp>>, token: u32) -> bool {
    weak.upgrade()
        .and_then(|rc| {
            rc.try_borrow()
                .ok()
                .map(|app| app.spread_anim_token == token)
        })
        .unwrap_or(false)
}

fn single_token_current(weak: &Weak<RefCell<ReaderApp>>, token: u32) -> bool {
    weak.upgrade()
        .and_then(|rc| {
            rc.try_borrow()
                .ok()
                .map(|app| app.single_anim_token == token)
        })
        .unwrap_or(false)
}

pub fn compute_spreads(pages: &[Page], cover_alone: bool) -> Vec<Spread> {
    let n = pages.len();
    let mut out = Vec::new();
    let mut i = 0usize;
    if cover_alone && n > 0 {
        out.push(Spread { pages: vec![0] });
        i = 1;
    }
    while i < n {
        if pages[i].is_wide() {
            out.push(Spread { pages: vec![i] });
            i += 1;
            continue;
        }
        if i + 1 < n && !pages[i + 1].is_wide() {
            out.push(Spread {
                pages: vec![i, i + 1],
            });
            i += 2;
        } else {
            out.push(Spread { pages: vec![i] });
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(w: u32, h: u32) -> Page {
        Page {
            url: "/p.jpg".to_string(),
            width: Some(w),
            height: Some(h),
            title: None,
        }
    }

    fn spread_indices(pages: &[Page], cover_alone: bool) -> Vec<Vec<usize>> {
        compute_spreads(pages, cover_alone)
            .into_iter()
            .map(|s| s.pages)
            .collect()
    }

    #[test]
    fn compute_spreads_handles_empty_single_cover_and_wide_pages() {
        assert!(spread_indices(&[], false).is_empty());
        assert!(spread_indices(&[], true).is_empty());

        let one = [page(800, 1200)];
        assert_eq!(spread_indices(&one, false), vec![vec![0]]);
        assert_eq!(spread_indices(&one, true), vec![vec![0]]);

        let four = [
            page(800, 1200),
            page(800, 1200),
            page(800, 1200),
            page(800, 1200),
        ];
        assert_eq!(spread_indices(&four, false), vec![vec![0, 1], vec![2, 3]]);
        assert_eq!(
            spread_indices(&four, true),
            vec![vec![0], vec![1, 2], vec![3]]
        );

        let with_wide = [
            page(800, 1200),
            page(1600, 1000),
            page(800, 1200),
            page(800, 1200),
        ];
        assert_eq!(
            spread_indices(&with_wide, false),
            vec![vec![0], vec![1], vec![2, 3]]
        );
        assert_eq!(
            spread_indices(&with_wide, true),
            vec![vec![0], vec![1], vec![2, 3]]
        );

        let starts_wide = [page(1600, 1000), page(800, 1200), page(800, 1200)];
        assert_eq!(
            spread_indices(&starts_wide, false),
            vec![vec![0], vec![1, 2]]
        );
    }
}
