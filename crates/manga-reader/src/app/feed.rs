use super::*;
use crate::dom::{div, img, set_text, span};

impl ReaderApp {
    pub fn build_feed_pages(&mut self) {
        self.dom.feed_track.set_inner_html("");
        self.feed_listeners.clear();
        self.feed_pages.clear();
        self.feed_current = 0;
        let Some(manifest) = &self.manifest else {
            return;
        };
        let infos: Vec<(String, String, u32, u32)> = manifest
            .pages
            .iter()
            .enumerate()
            .map(|(idx, page)| {
                let url = self
                    .page_urls
                    .get(idx)
                    .cloned()
                    .unwrap_or_else(|| page.url.clone());
                let title = page
                    .title
                    .clone()
                    .unwrap_or_else(|| format!("Страница {}", idx + 1));
                let width = page.width.unwrap_or(900).max(1);
                let height = page.height.unwrap_or(1350).max(1);
                (url, title, width, height)
            })
            .collect();

        for (idx, (_url, _title, width, height)) in infos.into_iter().enumerate() {
            let wrapper = div("feed-page");
            let _ = wrapper
                .style()
                .set_property("--ratio", &format!("{width} / {height}"));
            let _ = wrapper.set_attribute("data-page", &(idx + 1).to_string());
            let image = img("feed-img");
            image.set_alt(&format!("Страница {}", idx + 1));

            let image_for_load = image.clone();
            let wrapper_for_load = wrapper.clone();
            self.feed_listeners
                .push(&image, "load", move |_ev: web_sys::Event| {
                    let width = image_for_load.natural_width();
                    let height = image_for_load.natural_height();
                    if width > 0 && height > 0 {
                        let _ = wrapper_for_load
                            .style()
                            .set_property("--ratio", &format!("{} / {}", width, height));
                    }
                    let _ = wrapper_for_load.class_list().remove_1("error");
                    let _ = wrapper_for_load.class_list().add_1("loaded");
                    let _ = image_for_load.class_list().add_1("loaded");
                });
            let image_for_error = image.clone();
            let wrapper_for_error = wrapper.clone();
            self.feed_listeners
                .push(&image, "error", move |_ev: web_sys::Event| {
                    if image_for_error.has_attribute("src") {
                        let _ = wrapper_for_error.class_list().add_1("error");
                    }
                });

            let chip = span("feed-page-chip");
            set_text(&chip, &format!("{:02}", idx + 1));
            let _ = wrapper.append_child(&image);
            let _ = wrapper.append_child(&chip);
            let _ = self.dom.feed_track.append_child(&wrapper);
            self.feed_pages.push(FeedPage {
                wrapper,
                img: image,
                src_set: false,
            });
        }
    }

    pub fn setup_feed_mode(&mut self, initial: bool) {
        if self.feed_pages.len() != self.total_pages() {
            self.build_feed_pages();
        }
        let total = self.total_pages();
        if total == 0 {
            return;
        }
        self.current_page = self.current_page.min(total - 1);
        self.feed_current = self.current_page;
        if initial && self.current_page == 0 {
            let scroller = self.feed_scroller();
            scroller.set_scroll_top(0);
            self.feed_last_scroll_y = 0;
        } else {
            self.scroll_feed_to_page(self.current_page);
            self.feed_last_scroll_y = self.feed_scroller().scroll_top().max(0);
        }
        self.feed_scroll_accum = 0;
        self.process_feed_scroll();
    }

    pub fn feed_scroller(&self) -> HtmlElement {
        if self.is_flow_layout() {
            self.dom.main.clone()
        } else {
            self.dom.feed_scroll.clone()
        }
    }

    pub fn scroll_feed_to_page(&mut self, page: usize) {
        let Some(fp) = self.feed_pages.get(page) else {
            return;
        };
        let scroller = self.feed_scroller();
        let wrapper_rect = fp.wrapper.get_bounding_client_rect();
        let scroll_rect = scroller.get_bounding_client_rect();
        let offset = scroller.scroll_top() as f64 + (wrapper_rect.top() - scroll_rect.top());
        scroller.set_scroll_top(offset.max(0.0).round() as i32);
    }

    pub fn on_main_scroll(&mut self) {
        if self.mode == Mode::Feed && self.is_flow_layout() {
            self.request_feed_scroll();
        }
    }

    pub fn request_feed_scroll(&mut self) {
        if self.mode != Mode::Feed || self.feed_raf_pending {
            return;
        }
        self.feed_raf_pending = true;
        let Some(rc) = self.self_ref.upgrade() else {
            self.feed_raf_pending = false;
            return;
        };
        let callback = Closure::once_into_js(move || {
            if let Ok(mut app) = rc.try_borrow_mut() {
                app.feed_raf_pending = false;
                app.process_feed_scroll();
            }
        });
        let func: &js_sys::Function = callback.unchecked_ref();
        let _ = dom::window().request_animation_frame(func);
    }

    pub fn process_feed_scroll(&mut self) {
        if self.mode != Mode::Feed || self.feed_pages.is_empty() {
            return;
        }
        let scroller = self.feed_scroller();
        let scroll_rect = scroller.get_bounding_client_rect();
        let view_top = scroll_rect.top();
        let view_bottom = scroll_rect.bottom();
        let view_h = scroll_rect.height().max(1.0);
        let load_top = view_top - view_h * 1.2;
        let load_bottom = view_bottom + view_h * 1.2;
        let unload_top = view_top - view_h * 3.4;
        let unload_bottom = view_bottom + view_h * 3.4;
        let center = (view_top + view_bottom) / 2.0;
        let reading_comments = if self.is_flow_layout() && self.comments_open {
            let cp_rect = self.dom.comments_panel.get_bounding_client_rect();
            cp_rect.height() > 0.0 && center >= cp_rect.top() + 1.0
        } else {
            false
        };

        let mut best_idx = self.current_page.min(self.feed_pages.len() - 1);
        let mut best_dist = f64::INFINITY;
        let mut to_load: Vec<usize> = Vec::new();
        let mut to_unload: Vec<usize> = Vec::new();

        for (idx, page) in self.feed_pages.iter().enumerate() {
            let rect = page.wrapper.get_bounding_client_rect();
            let mid = (rect.top() + rect.bottom()) / 2.0;
            let dist = (mid - center).abs();
            if dist < best_dist {
                best_dist = dist;
                best_idx = idx;
            }
            let in_load = rect.bottom() >= load_top && rect.top() <= load_bottom;
            if in_load && !page.src_set {
                to_load.push(idx);
            }
            if page.src_set && (rect.bottom() < unload_top || rect.top() > unload_bottom) {
                to_unload.push(idx);
            }
        }

        for idx in to_unload {
            self.unload_feed_page(idx);
        }
        for idx in to_load {
            self.load_feed_page(idx);
        }

        if !reading_comments && (best_idx != self.feed_current || best_idx != self.current_page) {
            let old_page = self.current_page;
            self.feed_current = best_idx;
            self.current_page = best_idx;
            if old_page != best_idx {
                self.on_page_changed(old_page, best_idx);
            }
            self.refresh_controls();
        }
        self.update_chrome_from_feed_scroll(scroller.scroll_top().max(0));
    }

    fn update_chrome_from_feed_scroll(&mut self, scroll_y: i32) {
        let dy = scroll_y - self.feed_last_scroll_y;
        self.feed_last_scroll_y = scroll_y;
        let mobile_overlay = self.is_chrome_overlay()
            && !self.chrome_pinned_open()
            && !(self.comments_open && self.is_sheet_layout())
            && (self.is_narrow() || render::is_coarse_pointer());
        if !mobile_overlay {
            self.feed_scroll_accum = 0;
            return;
        }
        if scroll_y < 24 {
            self.feed_scroll_accum = 0;
            if self.chrome_hidden {
                self.set_chrome_hidden_from_gesture(false);
            }
            return;
        }
        if dy == 0 {
            return;
        }
        if (dy > 0 && self.feed_scroll_accum < 0) || (dy < 0 && self.feed_scroll_accum > 0) {
            self.feed_scroll_accum = dy;
        } else {
            self.feed_scroll_accum = self.feed_scroll_accum.saturating_add(dy);
        }
        if self.feed_scroll_accum > 48 {
            self.feed_scroll_accum = 0;
            if !self.chrome_hidden {
                self.set_chrome_hidden_from_gesture(true);
            }
        } else if self.feed_scroll_accum < -48 {
            self.feed_scroll_accum = 0;
            if self.chrome_hidden {
                self.set_chrome_hidden_from_gesture(false);
            }
        }
    }

    fn load_feed_page(&mut self, idx: usize) {
        let Some(url) = self.page_urls.get(idx).cloned() else {
            return;
        };
        let Some(page) = self.feed_pages.get_mut(idx) else {
            return;
        };
        if page.src_set {
            return;
        }
        page.src_set = true;
        let _ = page.wrapper.class_list().remove_1("error");
        page.img.set_src(&url);
    }

    fn unload_feed_page(&mut self, idx: usize) {
        let Some(page) = self.feed_pages.get_mut(idx) else {
            return;
        };
        if !page.src_set {
            return;
        }
        page.src_set = false;
        let _ = page.img.remove_attribute("src");
        let _ = page.img.class_list().remove_1("loaded");
        let _ = page.wrapper.class_list().remove_1("loaded");
        let _ = page.wrapper.class_list().remove_1("error");
    }
}
