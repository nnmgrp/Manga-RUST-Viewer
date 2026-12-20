use super::*;
use crate::dom::{button, div, set_class, set_disabled, set_hidden, set_text, span};

impl ReaderApp {
    pub fn apply_chapters(&mut self, result: Result<ChaptersIndex, String>, index_url: &str) {
        self.chapters_loading = false;
        self.chapters_loaded = true;
        match result {
            Ok(index) => {
                self.chapters_error = None;
                self.chapters_finished = index.finished;
                self.forum_url_template = index.forum_url;
                self.forum_base_url = Some(index_url.to_string());
                self.forum_enabled = index.forum_enabled;
                self.hide_forum = index.hide_forum;
                self.auth_config = index.auth;
                self.chapters = index
                    .chapters
                    .into_iter()
                    .filter_map(|entry| {
                        let raw = entry.url.trim();
                        if raw.is_empty() {
                            return None;
                        }
                        let url = absolutize(index_url, raw);
                        if super::safe_url_strict(&url).is_none() {
                            return None;
                        }
                        let cover = entry
                            .cover
                            .as_deref()
                            .map(str::trim)
                            .filter(|value| !value.is_empty())
                            .map(|value| absolutize(index_url, value))
                            .filter(|value| super::safe_url_strict(value).is_some())
                            .unwrap_or_default();
                        Some(ChapterEntry {
                            label: entry.label.trim().to_string(),
                            title: entry.title.trim().to_string(),
                            url,
                            cover,
                        })
                    })
                    .collect();
            }
            Err(err) => {
                self.chapters.clear();
                self.chapters_error = Some(err);
                self.chapters_finished = false;
                self.forum_url_template = None;
                self.forum_base_url = None;
                self.forum_enabled = None;
                self.hide_forum = None;
                self.auth_config = None;
            }
        }
        self.render_chapters_list();
        self.refresh_chapters_ui();
        self.render_end_pages();
    }

    pub fn refresh_chapters_ui(&mut self) {
        set_class(&self.dom.chapters_sheet, "open", self.chapters_open);
        set_class(&self.dom.chapters_scrim, "open", self.chapters_open);
        let open_attr = if self.chapters_open { "true" } else { "false" };
        let _ = self
            .dom
            .chapters_sheet
            .set_attribute("aria-hidden", open_attr);
        let _ = self
            .dom
            .chapters_toggle
            .set_attribute("aria-expanded", open_attr);
        set_class(&self.dom.chapters_toggle, "active", self.chapters_open);
        let has_list =
            self.chapters_loading || !self.chapters.is_empty() || self.chapters_error.is_some();
        set_hidden(&self.dom.chapters_toggle_icon, !has_list);
        set_class(&self.dom.chapters_toggle, "no-list", !has_list);

        let total = self.chapters.len();
        let current = self.current_chapter_index();
        let show_arrows = total >= 2;
        set_hidden(&self.dom.ch_nav_prev, !show_arrows);
        set_hidden(&self.dom.ch_nav_next, !show_arrows);
        if show_arrows {
            let prev_disabled = current.map_or(true, |idx| idx == 0);
            let next_disabled = current.map_or(true, |idx| idx + 1 >= total);
            set_disabled(&self.dom.ch_nav_prev, prev_disabled);
            set_disabled(&self.dom.ch_nav_next, next_disabled);
        } else {
            let _ = self.dom.ch_nav_prev.remove_attribute("disabled");
            let _ = self.dom.ch_nav_next.remove_attribute("disabled");
        }

        let has_label = self
            .dom
            .chapter_capsule_label
            .text_content()
            .map(|text| !text.trim().is_empty())
            .unwrap_or(false);
        set_hidden(&self.dom.chapter_capsule, !(has_label || has_list));
    }

    pub fn prev_chapter(&self) -> Option<ChapterEntry> {
        let index = self.current_chapter_index()?;
        if index == 0 {
            return None;
        }
        self.chapters.get(index - 1).cloned()
    }

    pub fn open_prev_chapter(&mut self) {
        if let Some(prev) = self.prev_chapter() {
            self.open_chapter(&prev.url);
        }
    }

    pub fn toggle_chapters(&mut self) {
        if self.chapters_open {
            self.close_chapters();
        } else {
            self.open_chapters();
        }
    }

    pub fn open_chapters(&mut self) {
        if self.chapters_open {
            return;
        }
        self.close_settings();
        if self.mode == Mode::Double {
            self.show_chrome(false);
        }
        self.chapters_open = true;
        self.render_chapters_list();
        self.refresh_chapters_ui();
    }

    pub fn close_chapters(&mut self) {
        if !self.chapters_open {
            return;
        }
        self.chapters_open = false;
        self.refresh_chapters_ui();
        if self.is_chrome_overlay() && !self.chrome_pointer_in_zone {
            self.schedule_chrome_hide_delay(CHROME_HIDE_DELAY_MS);
        }
        self.focus_host_if_safe();
    }

    pub fn open_chapter(&mut self, url: &str) {
        if url.is_empty() {
            return;
        }
        if url == self.manifest_url {
            self.close_chapters();
            return;
        }
        self.manifest_url = url.to_string();
        self.inline_manifest = None;
        self.close_chapters();
        if self.is_flow_layout() {
            self.dom.main.set_scroll_top(0);
            self.dom.feed_scroll.set_scroll_top(0);
        }
        self.reload();
        if let Some(rc) = self.self_ref.upgrade() {
            spawn_local(async move {
                start_manifest_load(&rc);
            });
        }
    }

    pub fn render_chapters_list(&mut self) {
        self.dom.chapters_list.set_inner_html("");
        self.chapters_listeners.clear();
        if self.chapters_loading && !self.chapters_loaded {
            let loading = div("chapters-state");
            let title = div("chapters-state-title");
            set_text(&title, "Загрузка списка глав…");
            let text = div("chapters-state-text");
            set_text(&text, "Пролистаем содержание серии.");
            let _ = loading.append_child(&title);
            let _ = loading.append_child(&text);
            let _ = self.dom.chapters_list.append_child(&loading);
            return;
        }
        if let Some(err) = self.chapters_error.clone() {
            let empty = div("chapters-state error");
            let title = div("chapters-state-title");
            set_text(&title, "Список глав недоступен");
            let text = div("chapters-state-text");
            set_text(&text, &err);
            let _ = empty.append_child(&title);
            let _ = empty.append_child(&text);
            let _ = self.dom.chapters_list.append_child(&empty);
            return;
        }
        if self.chapters.is_empty() {
            let empty = div("chapters-state");
            let title = div("chapters-state-title");
            set_text(&title, "Других глав пока нет");
            let text = div("chapters-state-text");
            set_text(
                &text,
                "В манифесте этой главы не указан список других глав серии.",
            );
            let _ = empty.append_child(&title);
            let _ = empty.append_child(&text);
            let _ = self.dom.chapters_list.append_child(&empty);
            return;
        }

        let chapters = self.chapters.clone();
        let current = self.manifest_url.clone();
        let rc_opt = self.self_ref.upgrade();
        for (index, chapter) in chapters.into_iter().enumerate() {
            let active = chapter.url == current;
            let item = button("chapter-item");
            set_class(&item, "active", active);
            if active {
                let _ = item.set_attribute("aria-current", "page");
            }
            let main = span("chapter-item-main");
            let fallback = format!("Глава {}", index + 1);
            let label = span("chapter-item-label");
            set_text(
                &label,
                if chapter.label.is_empty() {
                    &fallback
                } else {
                    &chapter.label
                },
            );
            let title = span("chapter-item-title");
            set_text(
                &title,
                if chapter.title.is_empty() {
                    &fallback
                } else {
                    &chapter.title
                },
            );
            let _ = main.append_child(&label);
            let _ = main.append_child(&title);
            let tail = span("chapter-item-tail");
            if active {
                tail.set_inner_html(&format!("{}<span>Сейчас</span>", icons::icon("check")));
            } else {
                tail.set_inner_html(icons::icon("chevron-right"));
            }
            let _ = item.append_child(&main);
            let _ = item.append_child(&tail);

            if let Some(rc) = &rc_opt {
                let rc = rc.clone();
                let url = chapter.url.clone();
                self.chapters_listeners
                    .push(&item, "click", move |_ev: web_sys::MouseEvent| {
                        rc.borrow_mut().open_chapter(&url);
                    });
            }
            let _ = self.dom.chapters_list.append_child(&item);
        }
    }
}
