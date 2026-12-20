use super::*;
use crate::dom::{button, div, set_class, set_hidden, set_text, span};

impl ReaderApp {
    pub fn is_page_tab_hidden(&self) -> bool {
        let api_blocks_pages = self.comments_api.is_some() && !self.comments_supports_pages;
        api_blocks_pages || (self.mode == Mode::Feed && self.is_flow_layout())
    }

    pub fn effective_comments_tab(&self) -> CommentsTab {
        if self.is_page_tab_hidden() {
            CommentsTab::Chapter
        } else {
            self.comments_tab
        }
    }

    pub(crate) fn current_chapter_id(&self) -> String {
        self.manifest
            .as_ref()
            .and_then(|m| (!m.id.is_empty()).then(|| m.id.clone()))
            .unwrap_or_default()
    }

    pub(crate) fn desired_comments_scope(&self) -> Option<usize> {
        if self.comments_supports_pages
            && !self.is_page_tab_hidden()
            && self.effective_comments_tab() == CommentsTab::Page
        {
            Some(self.current_page + 1)
        } else {
            None
        }
    }

    pub(crate) fn reset_comments_scope_state(&mut self) {
        self.comments_debounce_timer = None;
        self.comments_req_token = self.comments_req_token.wrapping_add(1);
        self.comments_supports_pages = false;
        self.comments_page_counts.clear();
        self.comments_chapter_count = None;
        self.comments_loaded_scope = None;
    }

    fn invalidate_comments_scope(&mut self) {
        self.comments_req_token = self.comments_req_token.wrapping_add(1);
        self.comments = CommentsData::default();
        self.comments_next_cursor = None;
        self.comments_loading_more = false;
        self.comments_error = None;
        self.comments_loaded = false;
        self.comments_loading = true;
        self.comments_loaded_scope = None;
        self.open_comment_menu = None;
        self.confirm_comment_action = None;
        self.can_moderate = false;
        self.comments_liking.clear();
    }

    fn queue_comments_scope_load(&mut self, scope: Option<usize>) {
        let Some(api) = self.comments_api.clone() else {
            return;
        };
        let weak = self.self_ref.clone();
        spawn_local(async move {
            let Some(rc) = weak.upgrade() else {
                return;
            };
            spawn_comments_scope_load(&rc, api, scope);
        });
    }

    fn ensure_comments_scope_loaded(&mut self, scope: Option<usize>) {
        self.comments_debounce_timer = None;
        if self.comments_api.is_none() {
            return;
        }
        if self.comments_loaded_scope == Some(scope)
            && (self.comments_loaded || self.comments_loading)
        {
            return;
        }
        self.invalidate_comments_scope();
        self.queue_comments_scope_load(scope);
    }

    fn schedule_comments_page_load(&mut self) {
        self.comments_debounce_timer = None;
        if self.comments_api.is_none()
            || !self.comments_open
            || !self.comments_supports_pages
            || self.is_page_tab_hidden()
            || self.effective_comments_tab() != CommentsTab::Page
        {
            return;
        }
        let page = self.current_page + 1;
        if self.comments_loaded_scope == Some(Some(page))
            && (self.comments_loaded || self.comments_loading)
        {
            return;
        }
        self.invalidate_comments_scope();
        if self.mode != Mode::Double {
            self.render_comments_list();
        }
        let chapter_id = self.current_chapter_id();
        let token = self.comments_req_token;
        let weak = self.self_ref.clone();
        self.comments_debounce_timer = dom::TimeoutGuard::new(280, move || {
            let Some(rc) = weak.upgrade() else {
                return;
            };
            let start = {
                let Ok(mut app) = rc.try_borrow_mut() else {
                    return;
                };
                if app.comments_req_token != token
                    || !app.comments_open
                    || app.comments_api.is_none()
                    || !app.comments_supports_pages
                    || app.is_page_tab_hidden()
                    || app.effective_comments_tab() != CommentsTab::Page
                    || app.current_page + 1 != page
                    || app.current_chapter_id() != chapter_id
                {
                    return;
                }
                let Some(api) = app.comments_api.clone() else {
                    return;
                };
                begin_comments_scope_load(&mut app, api, Some(page))
            };
            spawn_comments_scope_load_with_start(&rc, start);
        });
    }

    pub fn reset_comments_dom(&mut self) {
        self.dom.cp_list.set_inner_html("");
        set_text(&self.dom.cp_total, "0");
        set_text(&self.dom.cp_context, "");
        set_text(&self.dom.cp_pending_num, "");
        set_hidden(&self.dom.cp_pending, true);
        set_hidden(&self.dom.comments_badge, true);
    }

    pub fn toggle_comments(&mut self) {
        if self.mode == Mode::Double {
            if self.is_tablet_landscape() && self.comments_enabled {
                self.double_paused_for_comments = true;
                self.comments_open = false;
                self.switch_mode(Mode::Single, true);
                self.set_comments_open_user(true);
            }
            return;
        }
        if !self.is_flow_layout() {
            self.set_comments_open_user(!self.comments_open);
            return;
        }
        if !self.comments_open {
            self.set_comments_open_user(true);
            self.scroll_flow_to_comments();
        } else if self.flow_comments_at_view() {
            self.set_comments_open_user(false);
        } else {
            self.scroll_flow_to_comments();
        }
    }

    pub fn toggle_comments_from_button(&mut self) {
        self.toggle_comments();
    }

    pub fn flow_comments_at_view(&self) -> bool {
        if !self.comments_open || !self.is_flow_layout() {
            return false;
        }
        let main = self.dom.main.get_bounding_client_rect();
        let cp = self.dom.comments_panel.get_bounding_client_rect();
        cp.height() > 0.0 && cp.top() <= main.top() + 80.0
    }

    pub fn scroll_flow_to_comments(&mut self) {
        if !self.is_flow_layout() || !self.comments_open {
            return;
        }
        let main = &self.dom.main;
        let main_rect = main.get_bounding_client_rect();
        let cp_rect = self.dom.comments_panel.get_bounding_client_rect();
        if cp_rect.height() <= 0.0 {
            return;
        }
        let top = (main.scroll_top() as f64 + cp_rect.top() - main_rect.top())
            .round()
            .max(0.0);
        let opts = web_sys::ScrollToOptions::new();
        opts.set_top(top);
        opts.set_behavior(if render::prefers_reduced_motion() {
            web_sys::ScrollBehavior::Auto
        } else {
            web_sys::ScrollBehavior::Smooth
        });
        main.scroll_to_with_scroll_to_options(&opts);
    }

    pub(crate) fn close_comments_overlay(&mut self) {
        self.save_comments_scroll();
        self.comments_open = false;
        self.comments_debounce_timer = None;
        self.refresh_shell_classes();
        self.persist();
        self.refresh_controls();
        if self.double_paused_for_comments {
            self.double_paused_for_comments = false;
            if self.mode == Mode::Single && self.should_auto_spread() {
                self.switch_mode(Mode::Double, true);
            }
        }
    }

    pub fn set_comments_open_user(&mut self, open: bool) {
        if self.mode == Mode::Double {
            return;
        }
        if open == self.comments_open {
            return;
        }
        self.cancel_sheet_anim();
        if self.is_flow_layout() {
            if !open {
                self.comments_open = false;
                self.comments_debounce_timer = None;
                self.refresh_shell_classes();
                self.persist();
                if self.mode == Mode::Feed {
                    let page = self.current_page;
                    self.scroll_feed_to_page(page);
                    self.process_feed_scroll();
                }
                self.refresh_controls();
                if self.double_paused_for_comments {
                    self.double_paused_for_comments = false;
                    if self.mode == Mode::Single && self.should_auto_spread() {
                        self.switch_mode(Mode::Double, true);
                    }
                }
                return;
            }
            self.comments_open = true;
            self.comments_debounce_timer = None;
            self.refresh_shell_classes();
            self.persist();
            if self.comments_tab == CommentsTab::Page {
                self.comments_thread_page = self.current_page;
                self.pending_page = None;
            }
            if self.comments_api.is_some() {
                let scope = self.desired_comments_scope();
                self.ensure_comments_scope_loaded(scope);
            }
            self.render_comments_list();
            self.refresh_controls();
            self.refresh_comments_ui();
            return;
        }
        if !open {
            self.close_comments_overlay();
            return;
        }
        self.comments_open = true;
        self.comments_debounce_timer = None;
        self.refresh_shell_classes();
        self.persist();
        if self.comments_tab == CommentsTab::Page {
            self.comments_thread_page = self.current_page;
            self.pending_page = None;
        }
        if self.comments_api.is_some() {
            let scope = self.desired_comments_scope();
            self.ensure_comments_scope_loaded(scope);
        }
        self.render_comments_list();
        let top = if self.comments_loaded {
            if self.comments_tab == CommentsTab::Page {
                *self
                    .comments_scroll_mem
                    .get(&self.comments_thread_page)
                    .unwrap_or(&0)
            } else {
                self.chapter_scroll
            }
        } else {
            0
        };
        self.dom.cp_scroll.set_scroll_top(top.max(0));
        self.refresh_controls();
        self.refresh_comments_ui();
    }

    pub fn set_comments_tab_user(&mut self, tab: CommentsTab) {
        if tab == self.comments_tab {
            return;
        }
        if self.is_flow_layout() {
            self.comments_tab = tab;
            if tab == CommentsTab::Page {
                self.comments_thread_page = self.current_page;
            }
            self.pending_page = None;
            self.comments_debounce_timer = None;
            self.persist();
            if self.comments_open && self.comments_api.is_some() {
                let scope = self.desired_comments_scope();
                self.ensure_comments_scope_loaded(scope);
            }
            if self.comments_open {
                self.render_comments_list();
            }
            self.refresh_controls();
            self.refresh_comments_ui();
            return;
        }
        self.save_comments_scroll();
        self.comments_tab = tab;
        if tab == CommentsTab::Page {
            self.comments_thread_page = self.current_page;
        }
        self.pending_page = None;
        self.comments_debounce_timer = None;
        self.persist();
        if self.comments_open && self.mode != Mode::Double && self.comments_api.is_some() {
            let scope = self.desired_comments_scope();
            self.ensure_comments_scope_loaded(scope);
        }
        if self.comments_open && self.mode != Mode::Double {
            self.render_comments_list();
            let top = if self.comments_loaded {
                if tab == CommentsTab::Page {
                    *self
                        .comments_scroll_mem
                        .get(&self.comments_thread_page)
                        .unwrap_or(&0)
                } else {
                    self.chapter_scroll
                }
            } else {
                0
            };
            self.dom.cp_scroll.set_scroll_top(top.max(0));
        }
        self.refresh_controls();
        self.refresh_comments_ui();
    }

    pub fn save_comments_scroll(&mut self) {
        if self.is_flow_layout()
            || !self.comments_open
            || self.mode == Mode::Double
            || !self.comments_loaded
        {
            return;
        }
        let top = self.dom.cp_scroll.scroll_top();
        match self.comments_tab {
            CommentsTab::Page => {
                self.comments_scroll_mem
                    .insert(self.comments_thread_page, top);
            }
            CommentsTab::Chapter => {
                self.chapter_scroll = top;
            }
        }
    }

    pub fn sync_comments_to_current_page(&mut self, restore_saved: bool) {
        if self.comments_api.is_some() {
            if self.comments_tab == CommentsTab::Page {
                self.comments_thread_page = self.current_page;
            }
            self.pending_page = None;
            self.comments_debounce_timer = None;
            if self.comments_open && self.mode != Mode::Double {
                let scope = self.desired_comments_scope();
                self.ensure_comments_scope_loaded(scope);
                self.render_comments_list();
                if !self.is_flow_layout() {
                    let top = if self.comments_loaded
                        && restore_saved
                        && self.effective_comments_tab() == CommentsTab::Page
                    {
                        *self
                            .comments_scroll_mem
                            .get(&self.comments_thread_page)
                            .unwrap_or(&0)
                    } else {
                        0
                    };
                    self.dom.cp_scroll.set_scroll_top(top.max(0));
                }
            }
            self.refresh_comments_ui();
            return;
        }
        if self.is_flow_layout() {
            let target = self.current_page;
            if self.comments_tab == CommentsTab::Page {
                self.comments_thread_page = target;
            }
            self.pending_page = None;
            if self.comments_open {
                self.render_comments_list();
            }
            self.refresh_comments_ui();
            return;
        }
        if self.comments_tab == CommentsTab::Chapter {
            self.pending_page = None;
            self.refresh_comments_ui();
            return;
        }
        let target = self.current_page;
        if self.comments_loaded
            && self.comments_open
            && self.mode != Mode::Double
            && self.comments_thread_page != target
        {
            let top = self.dom.cp_scroll.scroll_top();
            self.comments_scroll_mem
                .insert(self.comments_thread_page, top);
        }
        self.comments_thread_page = target;
        self.pending_page = None;
        if self.comments_open && self.mode != Mode::Double {
            self.render_comments_list();
            let saved = if self.comments_loaded && restore_saved {
                *self.comments_scroll_mem.get(&target).unwrap_or(&0)
            } else {
                0
            };
            self.dom.cp_scroll.set_scroll_top(saved.max(0));
        }
        self.refresh_comments_ui();
    }

    pub fn flow_scroll_state(&self) -> Option<FlowScrollState> {
        if !self.is_flow_layout() || self.mode != Mode::Single || !self.comments_open {
            return None;
        }
        let cp_rect = self.dom.comments_panel.get_bounding_client_rect();
        if cp_rect.height() <= 0.0 {
            return None;
        }
        let main = &self.dom.main;
        let main_rect = main.get_bounding_client_rect();
        let scroll = main.scroll_top() as f64;
        let comments_offset = cp_rect.top() - main_rect.top() + scroll;
        let view_h = main_rect.height().max(1.0);
        let view_bottom = scroll + view_h;
        let depth = scroll - comments_offset;
        let visible_comments = view_bottom - comments_offset;
        let reading_comments = depth >= -8.0 || visible_comments > view_h * 0.45;
        let near_top = depth <= 40.0;
        Some(FlowScrollState {
            scroll,
            comments_offset,
            reading_comments,
            near_top,
        })
    }

    pub fn restore_flow_anchor(&self, state: FlowScrollState) {
        if !self.is_flow_layout() || self.mode != Mode::Single {
            return;
        }
        let cp_rect = self.dom.comments_panel.get_bounding_client_rect();
        if cp_rect.height() <= 0.0 {
            return;
        }
        let main = &self.dom.main;
        let main_rect = main.get_bounding_client_rect();
        let current_scroll = main.scroll_top() as f64;
        let new_comments_offset = cp_rect.top() - main_rect.top() + current_scroll;
        let target = state.scroll + (new_comments_offset - state.comments_offset);
        main.set_scroll_top(target.round().max(0.0) as i32);
    }

    pub fn finish_flow_page_turn(
        &mut self,
        old: usize,
        new: usize,
        state: Option<FlowScrollState>,
    ) {
        if !self.is_flow_layout() {
            if old != new {
                self.on_page_changed(old, new);
            }
            return;
        }
        if self.comments_api.is_some()
            && self.comments_tab == CommentsTab::Page
            && self.comments_supports_pages
            && !self.is_page_tab_hidden()
        {
            self.comments_thread_page = new;
            self.pending_page = None;
            if self.comments_open {
                self.schedule_comments_page_load();
            }
            self.refresh_comments_ui();
            return;
        }
        if let Some(st) = state {
            if st.reading_comments {
                self.restore_flow_anchor(st);
                if self.comments_tab == CommentsTab::Page {
                    if !self.comments_loaded {
                        self.comments_thread_page = new;
                        self.pending_page = None;
                    } else if st.near_top {
                        self.comments_thread_page = new;
                        self.pending_page = None;
                        self.render_comments_list();
                    } else {
                        self.pending_page = Some(new);
                    }
                } else {
                    self.pending_page = None;
                }
                self.refresh_comments_ui();
                return;
            }
        }
        self.dom.main.set_scroll_top(0);
        if self.comments_tab == CommentsTab::Page {
            self.comments_thread_page = new;
            self.pending_page = None;
            if self.comments_open && self.comments_loaded {
                self.render_comments_list();
            }
        } else {
            self.pending_page = None;
        }
        self.refresh_comments_ui();
    }

    pub fn on_page_changed(&mut self, _old: usize, new: usize) {
        if self.comments_api.is_some() {
            if self.mode == Mode::Double {
                self.comments_thread_page = new;
                self.pending_page = None;
                self.refresh_comments_ui();
                return;
            }
            if self.comments_tab == CommentsTab::Page {
                self.comments_thread_page = new;
                self.pending_page = None;
                if self.comments_open
                    && self.comments_supports_pages
                    && !self.is_page_tab_hidden()
                    && self.effective_comments_tab() == CommentsTab::Page
                {
                    self.schedule_comments_page_load();
                }
            } else {
                self.pending_page = None;
            }
            self.refresh_comments_ui();
            return;
        }
        if self.is_flow_layout() {
            if self.mode == Mode::Feed
                && self.comments_tab == CommentsTab::Page
                && self.comments_thread_page != new
            {
                self.comments_thread_page = new;
                self.pending_page = None;
                if self.comments_open && self.comments_loaded {
                    self.render_comments_list();
                }
            }
            self.refresh_comments_ui();
            return;
        }
        if self.mode == Mode::Double {
            self.refresh_comments_ui();
            return;
        }
        if self.comments_tab == CommentsTab::Chapter {
            self.refresh_comments_ui();
            return;
        }
        if !self.comments_loaded {
            self.comments_thread_page = new;
            self.pending_page = None;
            self.refresh_comments_ui();
            return;
        }
        if !self.comments_open {
            self.comments_thread_page = new;
            self.pending_page = None;
            self.refresh_comments_ui();
            return;
        }
        let top = self.dom.cp_scroll.scroll_top();
        self.comments_scroll_mem
            .insert(self.comments_thread_page, top);
        if top <= 24 {
            self.comments_thread_page = new;
            self.pending_page = None;
            self.render_comments_list();
            self.dom.cp_scroll.set_scroll_top(0);
        } else {
            self.pending_page = Some(new);
        }
        self.refresh_comments_ui();
    }

    pub fn accept_pending_page(&mut self) {
        let Some(target) = self.pending_page.take() else {
            return;
        };
        if self.comments_tab != CommentsTab::Page || !self.comments_loaded {
            self.refresh_comments_ui();
            return;
        }
        if self.is_flow_layout() {
            self.comments_thread_page = target;
            self.render_comments_list();
            self.scroll_flow_to_comments();
            self.refresh_comments_ui();
            return;
        }
        let top = self.dom.cp_scroll.scroll_top();
        self.comments_scroll_mem
            .insert(self.comments_thread_page, top);
        self.comments_thread_page = target;
        self.render_comments_list();
        self.dom.cp_scroll.set_scroll_top(0);
        self.refresh_comments_ui();
    }

    pub fn close_comment_menu(&mut self) {
        if self.open_comment_menu.is_none() && self.confirm_comment_action.is_none() {
            return;
        }
        self.open_comment_menu = None;
        self.confirm_comment_action = None;
        if self.comments_open && self.mode != Mode::Double && self.comments_loaded {
            self.rerender_comments_preserve_scroll();
        }
    }

    pub fn rerender_comments_preserve_scroll(&mut self) {
        let flow = self.is_flow_layout();
        let prev_scroll = if flow {
            self.dom.main.scroll_top()
        } else {
            self.dom.cp_scroll.scroll_top()
        };
        self.render_comments_list();
        if flow {
            self.dom.main.set_scroll_top(prev_scroll);
        } else {
            self.dom.cp_scroll.set_scroll_top(prev_scroll);
        }
    }

    pub fn sort_chapter_comments(&mut self) {
        // Стабильная сортировка: активные закреплённые наверх, остальной порядок сохранён.
        self.comments
            .chapter
            .sort_by_key(|c| !(c.pinned && !c.deleted && !c.hidden));
    }

    pub fn apply_no_comments(&mut self) {
        self.comments = CommentsData::default();
        self.can_moderate = false;
        self.open_comment_menu = None;
        self.confirm_comment_action = None;
        self.comments_loading = false;
        self.comments_next_cursor = None;
        self.comments_loading_more = false;
        self.comments_loaded = true;
        self.comments_error = None;
        self.comments_debounce_timer = None;
        self.comments_supports_pages = false;
        self.comments_page_counts.clear();
        self.comments_chapter_count = None;
        self.comments_loaded_scope = None;
        if self.comments_open && self.mode != Mode::Double {
            self.render_comments_list();
        }
        self.refresh_controls();
        self.refresh_comments_ui();
    }

    pub fn apply_comments(&mut self, result: Result<CommentsData, String>) {
        self.comments_loading = false;
        self.comments_loading_more = false;
        if self.comments_api.is_none() || result.is_err() {
            self.comments_next_cursor = None;
        }
        self.comments_loaded = true;
        self.open_comment_menu = None;
        self.confirm_comment_action = None;
        if self.comments_api.is_none() {
            self.can_moderate = false;
        }
        match result {
            Ok(data) => {
                self.comments = data;
                self.sort_chapter_comments();
                self.comments_error = None;
            }
            Err(err) => {
                self.comments = CommentsData::default();
                self.comments_error = Some(err);
            }
        }
        if self.comments_tab == CommentsTab::Page && self.pending_page.is_none() {
            self.comments_thread_page = self.current_page;
        }
        if self.comments_open && self.mode != Mode::Double {
            self.render_comments_list();
            if !self.is_flow_layout() {
                let top = if self.comments_tab == CommentsTab::Page {
                    *self
                        .comments_scroll_mem
                        .get(&self.comments_thread_page)
                        .unwrap_or(&0)
                } else {
                    self.chapter_scroll
                };
                self.dom.cp_scroll.set_scroll_top(top.max(0));
            }
        }
        self.refresh_controls();
        self.refresh_comments_ui();
    }

    pub fn refresh_comments_ui(&mut self) {
        set_hidden(&self.dom.comments_toggle, !self.comments_enabled);
        let compose_available = self.comments_enabled && self.comments_api.is_some();
        set_hidden(&self.dom.cp_compose, !compose_available);
        let page_tab_hidden = self.is_page_tab_hidden();
        let page_tab_hidden_changed = self.comments_page_tab_hidden != page_tab_hidden;
        self.comments_page_tab_hidden = page_tab_hidden;
        set_hidden(&self.dom.cp_tabs_wrap, page_tab_hidden);
        for (tab, btn) in &self.dom.cp_tabs {
            set_hidden(btn, *tab == CommentsTab::Page && page_tab_hidden);
            let active = if page_tab_hidden {
                *tab == CommentsTab::Chapter
            } else {
                *tab == self.comments_tab
            };
            set_class(btn, "active", active);
            let _ = btn.set_attribute("aria-selected", if active { "true" } else { "false" });
        }

        let has_api_counts = self.comments_api.is_some()
            && (self.comments_chapter_count.is_some() || !self.comments_page_counts.is_empty());
        let badge_count = if has_api_counts {
            self.comments_chapter_count.unwrap_or(0)
                + self.comments_page_counts.values().sum::<usize>()
        } else if !self.comments_loaded {
            0
        } else if self.comments_api.is_some() {
            self.comments.chapter.len()
        } else {
            self.comments.for_page(self.current_page).len()
        };
        if badge_count > 0 {
            set_hidden(&self.dom.comments_badge, false);
            set_text(&self.dom.comments_badge, &badge_count.to_string());
        } else {
            set_hidden(&self.dom.comments_badge, true);
        }
        let toggle_active = self.comments_open && self.mode != Mode::Double;
        set_class(&self.dom.comments_toggle, "active", toggle_active);
        let _ = self
            .dom
            .comments_toggle
            .set_attribute("aria-pressed", if toggle_active { "true" } else { "false" });
        let toggle_title = if self.comments_api.is_some() {
            format!("Комментарии к главе ({badge_count})")
        } else {
            format!("Комментарии к странице ({badge_count})")
        };
        let _ = self
            .dom
            .comments_toggle
            .set_attribute("title", &toggle_title);

        let (total_text, context_text) = if self.comments_loading && !self.comments_loaded {
            ("…".to_string(), "Загрузка комментариев…".to_string())
        } else if let Some(err) = &self.comments_error {
            let _ = err;
            ("0".to_string(), "Комментарии недоступны".to_string())
        } else if self.comments_api.is_some() {
            if self.effective_comments_tab() == CommentsTab::Page {
                let page = self.current_page + 1;
                let loaded = self.comments.chapter.len();
                let total = match self.comments_page_counts.get(&page).copied() {
                    Some(count) => count.to_string(),
                    None => {
                        if self.comments_next_cursor.is_some() {
                            format!("{loaded}+")
                        } else {
                            loaded.to_string()
                        }
                    }
                };
                (total, format!("Страница {page}"))
            } else {
                let loaded = self.comments.chapter.len();
                let total = match self.comments_chapter_count {
                    Some(count) => count.to_string(),
                    None => {
                        if self.comments_next_cursor.is_some() {
                            format!("{loaded}+")
                        } else {
                            loaded.to_string()
                        }
                    }
                };
                (total, "Комментарии к главе".to_string())
            }
        } else if self.effective_comments_tab() == CommentsTab::Chapter {
            let count = self.comments.chapter.len();
            (count.to_string(), "Комментарии к главе".to_string())
        } else {
            (
                self.comments
                    .for_page(self.comments_thread_page)
                    .len()
                    .to_string(),
                format!("Страница {}", self.comments_thread_page + 1),
            )
        };
        set_text(&self.dom.cp_total, &total_text);
        set_text(&self.dom.cp_context, &context_text);

        if let Some(pending) = self.pending_page {
            set_text(&self.dom.cp_pending_num, &(pending + 1).to_string());
            let show = self.comments_open && self.comments_loaded && self.mode != Mode::Double;
            set_hidden(&self.dom.cp_pending, !show);
        } else {
            set_hidden(&self.dom.cp_pending, true);
        }

        // При смене доступности вкладок (вход/выход из ленты в layout-flow) пустое
        // состояние могло упоминать скрытую «К странице» — перерисовываем список.
        if page_tab_hidden_changed
            && self.comments_open
            && self.comments_loaded
            && self.mode != Mode::Double
        {
            self.render_comments_list();
        }
    }

    pub fn render_comments_list(&mut self) {
        self.dom.cp_list.set_inner_html("");
        self.comments_listeners.clear();
        if self.comments_loading && !self.comments_loaded {
            let loading = div("cp-loading");
            for _ in 0..3 {
                let card = div("cp-skeleton");
                let _ = card.set_inner_html(
                    r#"<div class="sk-avatar"></div><div class="sk-lines"><div class="sk-line short"></div><div class="sk-line"></div><div class="sk-line"></div></div>"#,
                );
                let _ = loading.append_child(&card);
            }
            let _ = self.dom.cp_list.append_child(&loading);
            return;
        }
        if let Some(err) = self.comments_error.clone() {
            let empty = div("cp-empty");
            let ic = div("cp-empty-icon");
            ic.set_inner_html(icons::icon("comment"));
            let title = div("cp-empty-title");
            set_text(&title, "Комментарии не загрузились");
            let text = div("cp-empty-text");
            set_text(&text, &err);
            let _ = empty.append_child(&ic);
            let _ = empty.append_child(&title);
            let _ = empty.append_child(&text);
            let _ = self.dom.cp_list.append_child(&empty);
            return;
        }

        let comments: Vec<Comment> = if self.comments_api.is_some() {
            self.comments.chapter.clone()
        } else {
            match self.effective_comments_tab() {
                CommentsTab::Chapter => self.comments.chapter.clone(),
                CommentsTab::Page => self.comments.for_page(self.comments_thread_page).to_vec(),
            }
        };
        if comments.is_empty() {
            let empty = div("cp-empty");
            let ic = div("cp-empty-icon");
            ic.set_inner_html(icons::icon("comment"));
            let title = div("cp-empty-title");
            let text = div("cp-empty-text");
            match self.effective_comments_tab() {
                CommentsTab::Page => {
                    set_text(&title, "Пока тихо");
                    let page_num = if self.comments_api.is_some() {
                        self.current_page + 1
                    } else {
                        self.comments_thread_page + 1
                    };
                    set_text(
                        &text,
                        &format!(
                            "К странице {} ещё никто не написал. Комментарии появятся здесь, как только читатели начнут обсуждение.",
                            page_num
                        ),
                    );
                }
                CommentsTab::Chapter => {
                    set_text(&title, "Обсуждение главы пустое");
                    if self.is_page_tab_hidden() {
                        set_text(&text, "Пока нет комментариев к этой главе. Будьте первым!");
                    } else {
                        set_text(
                            &text,
                            "Здесь собраны общие комментарии к главе. Загляните на вкладку «К странице», чтобы обсудить конкретный кадр.",
                        );
                    }
                }
            }
            let _ = empty.append_child(&ic);
            let _ = empty.append_child(&title);
            let _ = empty.append_child(&text);
            let _ = self.dom.cp_list.append_child(&empty);
            return;
        }

        let my_author_id = self.my_author_id.clone();
        let api_base = self.comments_api.clone();
        let can_moderate = self.can_moderate && api_base.is_some();
        let open_menu = self.open_comment_menu.clone();
        let confirm_action = self.confirm_comment_action.clone();
        let rc_opt = self.self_ref.upgrade();

        for comment in comments {
            let is_hidden = comment.hidden && !comment.deleted;
            let is_pinned = comment.pinned && !comment.deleted && !is_hidden;
            let is_menu_open =
                !comment.id.is_empty() && open_menu.as_deref() == Some(comment.id.as_str());

            let card = div("comment-card");
            if is_pinned {
                let _ = card.class_list().add_1("pinned");
            }
            if comment.deleted {
                let _ = card.class_list().add_1("deleted");
            }
            if is_hidden {
                let _ = card.class_list().add_1("hidden-mod");
            }
            if is_menu_open {
                let _ = card.class_list().add_1("menu-open");
            }

            let avatar = div("comment-avatar");
            let avatar_url = super::safe_url_strict(&comment.avatar).or_else(|| {
                api_base
                    .as_deref()
                    .map(|base| absolutize(base, &comment.avatar))
                    .and_then(|url| super::safe_url_strict(&url))
            });
            match avatar_url {
                Some(url) if !comment.deleted => {
                    let img = dom::img("");
                    img.set_alt("");
                    let _ = img.set_attribute("referrerpolicy", "no-referrer");
                    let _ = img.set_attribute("loading", "lazy");
                    let _ = avatar.append_child(&img);
                    // Битый URL/недоступный сервер → цветной квадрат с инициалом.
                    // Слушатель вешается строго до set_src, чтобы ошибка не
                    // проскочила мимо обработчика.
                    let author = comment.author.clone();
                    let avatar_el = avatar.clone();
                    self.comments_listeners
                        .push(&img, "error", move |_ev: web_sys::Event| {
                            apply_avatar_fallback(&avatar_el, &author);
                        });
                    img.set_src(&url);
                }
                _ => {
                    apply_avatar_fallback(&avatar, &comment.author);
                }
            }

            let body = div("comment-body");
            let author_row = div("comment-author-row");
            let author = span("comment-author");
            let author_name = if comment.deleted {
                "Комментарий удалён".to_string()
            } else if comment.author.trim().is_empty() {
                "Гость".to_string()
            } else {
                comment.author.trim().to_string()
            };
            set_text(&author, &author_name);
            let _ = author_row.append_child(&author);

            let is_mine = !comment.author_id.is_empty()
                && my_author_id.as_deref() == Some(comment.author_id.as_str());
            if is_mine && !comment.deleted {
                let mine = span("comment-mine");
                set_text(&mine, "Мой");
                let _ = author_row.append_child(&mine);
            }
            if is_pinned {
                let pin = span("comment-pin");
                set_text(&pin, "Закреплён");
                let _ = author_row.append_child(&pin);
            }
            if is_hidden {
                let hidden_badge = span("comment-hidden-badge");
                set_text(&hidden_badge, "Скрыт");
                let _ = author_row.append_child(&hidden_badge);
            }

            let time = span("comment-time");
            set_text(&time, &comment.time);
            let _ = author_row.append_child(&time);

            // Контекстное меню «⋮» (только для API-режима и неудалённых карточек).
            let can_pin = can_moderate && !is_hidden;
            let can_hide_restore = can_moderate;
            let can_delete = is_mine || can_moderate;
            let can_report = !is_mine && !is_hidden;
            let has_menu = api_base.is_some()
                && !comment.deleted
                && !comment.id.is_empty()
                && (can_pin || can_hide_restore || can_delete || can_report);

            if has_menu {
                let menu_wrap = div("comment-menu-wrap");
                let menu_btn = button("comment-menu-btn");
                menu_btn.set_inner_html(icons::icon("more"));
                let _ = menu_btn.set_attribute("title", "Действия");
                let _ = menu_btn.set_attribute("aria-label", "Действия с комментарием");
                let _ = menu_btn.set_attribute("aria-haspopup", "menu");
                let _ = menu_btn
                    .set_attribute("aria-expanded", if is_menu_open { "true" } else { "false" });
                set_class(&menu_btn, "active", is_menu_open);

                if let Some(rc) = &rc_opt {
                    let rc = rc.clone();
                    let comment_id = comment.id.clone();
                    self.comments_listeners.push(
                        &menu_btn,
                        "click",
                        move |ev: web_sys::MouseEvent| {
                            ev.stop_propagation();
                            if let Ok(mut app) = rc.try_borrow_mut() {
                                if app.open_comment_menu.as_deref() == Some(comment_id.as_str()) {
                                    app.open_comment_menu = None;
                                } else {
                                    app.open_comment_menu = Some(comment_id.clone());
                                }
                                app.confirm_comment_action = None;
                                app.rerender_comments_preserve_scroll();
                            }
                        },
                    );
                }
                let _ = menu_wrap.append_child(&menu_btn);

                if is_menu_open {
                    let menu = div("comment-menu");
                    let _ = menu.set_attribute("role", "menu");

                    if can_pin {
                        let pin_btn = button("comment-menu-item");
                        let _ = pin_btn.set_attribute("role", "menuitem");
                        set_text(
                            &pin_btn,
                            if comment.pinned {
                                "Открепить"
                            } else {
                                "Закрепить"
                            },
                        );
                        if let Some(rc) = &rc_opt {
                            let rc = rc.clone();
                            let comment_id = comment.id.clone();
                            self.comments_listeners.push(
                                &pin_btn,
                                "click",
                                move |ev: web_sys::MouseEvent| {
                                    ev.stop_propagation();
                                    let lock_key = format!("pin:{comment_id}");
                                    let (req_load_token, req_comments_token) = {
                                        let Ok(mut app) = rc.try_borrow_mut() else {
                                            return;
                                        };
                                        if app.comments_liking.contains(&lock_key) {
                                            return;
                                        }
                                        app.comments_liking.insert(lock_key.clone());
                                        app.open_comment_menu = None;
                                        app.confirm_comment_action = None;
                                        app.rerender_comments_preserve_scroll();
                                        (app.load_token, app.comments_req_token)
                                    };
                                    let rc = rc.clone();
                                    let comment_id = comment_id.clone();
                                    spawn_local(async move {
                                        match toggle_pin_api(&rc, &comment_id).await {
                                            Ok(pinned_opt) => {
                                                if let Ok(mut app) = rc.try_borrow_mut() {
                                                    if app.load_token != req_load_token
                                                        || app.comments_req_token
                                                            != req_comments_token
                                                    {
                                                        return;
                                                    }
                                                    app.comments_liking.remove(&lock_key);
                                                    let mut now_pinned = false;
                                                    if let Some(item) = app
                                                        .comments
                                                        .chapter
                                                        .iter_mut()
                                                        .find(|c| c.id == comment_id)
                                                    {
                                                        item.pinned =
                                                            pinned_opt.unwrap_or(!item.pinned);
                                                        now_pinned = item.pinned;
                                                    }
                                                    app.sort_chapter_comments();
                                                    app.rerender_comments_preserve_scroll();
                                                    app.refresh_comments_ui();
                                                    app.show_toast(if now_pinned {
                                                        "Комментарий закреплён"
                                                    } else {
                                                        "Комментарий откреплён"
                                                    });
                                                }
                                            }
                                            Err(err) => {
                                                if let Ok(mut app) = rc.try_borrow_mut() {
                                                    if app.load_token != req_load_token
                                                        || app.comments_req_token
                                                            != req_comments_token
                                                    {
                                                        return;
                                                    }
                                                    app.comments_liking.remove(&lock_key);
                                                    app.show_toast(&format!(
                                                        "Не удалось закрепить: {err}"
                                                    ));
                                                }
                                            }
                                        }
                                    });
                                },
                            );
                        }
                        let _ = menu.append_child(&pin_btn);
                    }

                    if can_hide_restore {
                        if is_hidden {
                            let restore_btn = button("comment-menu-item");
                            let _ = restore_btn.set_attribute("role", "menuitem");
                            set_text(&restore_btn, "Восстановить");
                            if let Some(rc) = &rc_opt {
                                let rc = rc.clone();
                                let comment_id = comment.id.clone();
                                self.comments_listeners.push(
                                    &restore_btn,
                                    "click",
                                    move |ev: web_sys::MouseEvent| {
                                        ev.stop_propagation();
                                        let lock_key = format!("hide:{comment_id}");
                                        let (req_load_token, req_comments_token) = {
                                            let Ok(mut app) = rc.try_borrow_mut() else {
                                                return;
                                            };
                                            if app.comments_liking.contains(&lock_key) {
                                                return;
                                            }
                                            app.comments_liking.insert(lock_key.clone());
                                            app.open_comment_menu = None;
                                            app.confirm_comment_action = None;
                                            app.rerender_comments_preserve_scroll();
                                            (app.load_token, app.comments_req_token)
                                        };
                                        let rc = rc.clone();
                                        let comment_id = comment_id.clone();
                                        spawn_local(async move {
                                            match restore_comment_api(&rc, &comment_id).await {
                                                Ok((hidden, moderated_at)) => {
                                                    if let Ok(mut app) = rc.try_borrow_mut() {
                                                        if app.load_token != req_load_token
                                                            || app.comments_req_token
                                                                != req_comments_token
                                                        {
                                                            return;
                                                        }
                                                        app.comments_liking.remove(&lock_key);
                                                        if let Some(item) = app
                                                            .comments
                                                            .chapter
                                                            .iter_mut()
                                                            .find(|c| c.id == comment_id)
                                                        {
                                                            item.hidden = hidden;
                                                            item.hidden_by.clear();
                                                            if let Some(ts) = moderated_at {
                                                                item.moderated_at = ts;
                                                            }
                                                        }
                                                        app.sort_chapter_comments();
                                                        app.rerender_comments_preserve_scroll();
                                                        app.refresh_comments_ui();
                                                        app.show_toast("Комментарий восстановлен");
                                                    }
                                                }
                                                Err(err) => {
                                                    if let Ok(mut app) = rc.try_borrow_mut() {
                                                        if app.load_token != req_load_token
                                                            || app.comments_req_token
                                                                != req_comments_token
                                                        {
                                                            return;
                                                        }
                                                        app.comments_liking.remove(&lock_key);
                                                        app.show_toast(&format!(
                                                            "Не удалось восстановить: {err}"
                                                        ));
                                                    }
                                                }
                                            }
                                        });
                                    },
                                );
                            }
                            let _ = menu.append_child(&restore_btn);
                        } else {
                            let confirming_hide = confirm_action
                                .as_ref()
                                .map(|(id, act)| id == &comment.id && *act == "hide")
                                .unwrap_or(false);
                            let hide_btn = button(if confirming_hide {
                                "comment-menu-item danger confirm"
                            } else {
                                "comment-menu-item"
                            });
                            let _ = hide_btn.set_attribute("role", "menuitem");
                            set_text(
                                &hide_btn,
                                if confirming_hide {
                                    "Точно скрыть?"
                                } else {
                                    "Скрыть"
                                },
                            );
                            if let Some(rc) = &rc_opt {
                                let rc = rc.clone();
                                let comment_id = comment.id.clone();
                                self.comments_listeners.push(
                                    &hide_btn,
                                    "click",
                                    move |ev: web_sys::MouseEvent| {
                                        ev.stop_propagation();
                                        if !confirming_hide {
                                            if let Ok(mut app) = rc.try_borrow_mut() {
                                                app.confirm_comment_action =
                                                    Some((comment_id.clone(), "hide"));
                                                app.rerender_comments_preserve_scroll();
                                            }
                                            return;
                                        }
                                        let lock_key = format!("hide:{comment_id}");
                                        let (req_load_token, req_comments_token) = {
                                            let Ok(mut app) = rc.try_borrow_mut() else {
                                                return;
                                            };
                                            if app.comments_liking.contains(&lock_key) {
                                                return;
                                            }
                                            app.comments_liking.insert(lock_key.clone());
                                            app.open_comment_menu = None;
                                            app.confirm_comment_action = None;
                                            app.rerender_comments_preserve_scroll();
                                            (app.load_token, app.comments_req_token)
                                        };
                                        let rc = rc.clone();
                                        let comment_id = comment_id.clone();
                                        spawn_local(async move {
                                            match hide_comment_api(&rc, &comment_id).await {
                                                Ok((hidden, hidden_by, moderated_at)) => {
                                                    if let Ok(mut app) = rc.try_borrow_mut() {
                                                        if app.load_token != req_load_token
                                                            || app.comments_req_token
                                                                != req_comments_token
                                                        {
                                                            return;
                                                        }
                                                        app.comments_liking.remove(&lock_key);
                                                        if let Some(item) = app
                                                            .comments
                                                            .chapter
                                                            .iter_mut()
                                                            .find(|c| c.id == comment_id)
                                                        {
                                                            item.hidden = hidden;
                                                            item.pinned = false;
                                                            if let Some(by) = hidden_by {
                                                                item.hidden_by = by;
                                                            }
                                                            if let Some(ts) = moderated_at {
                                                                item.moderated_at = ts;
                                                            }
                                                        }
                                                        app.sort_chapter_comments();
                                                        app.rerender_comments_preserve_scroll();
                                                        app.refresh_comments_ui();
                                                        app.show_toast("Комментарий скрыт");
                                                    }
                                                }
                                                Err(err) => {
                                                    if let Ok(mut app) = rc.try_borrow_mut() {
                                                        if app.load_token != req_load_token
                                                            || app.comments_req_token
                                                                != req_comments_token
                                                        {
                                                            return;
                                                        }
                                                        app.comments_liking.remove(&lock_key);
                                                        app.show_toast(&format!(
                                                            "Не удалось скрыть: {err}"
                                                        ));
                                                    }
                                                }
                                            }
                                        });
                                    },
                                );
                            }
                            let _ = menu.append_child(&hide_btn);
                        }
                    }

                    if can_report {
                        let report_btn = button("comment-menu-item");
                        let _ = report_btn.set_attribute("role", "menuitem");
                        set_text(&report_btn, "Пожаловаться");
                        if let Some(rc) = &rc_opt {
                            let rc = rc.clone();
                            let comment_id = comment.id.clone();
                            self.comments_listeners.push(
                                &report_btn,
                                "click",
                                move |ev: web_sys::MouseEvent| {
                                    ev.stop_propagation();
                                    let lock_key = format!("report:{comment_id}");
                                    let (req_load_token, req_comments_token) = {
                                        let Ok(mut app) = rc.try_borrow_mut() else {
                                            return;
                                        };
                                        if app.comments_liking.contains(&lock_key) {
                                            return;
                                        }
                                        app.comments_liking.insert(lock_key.clone());
                                        app.open_comment_menu = None;
                                        app.confirm_comment_action = None;
                                        app.rerender_comments_preserve_scroll();
                                        (app.load_token, app.comments_req_token)
                                    };
                                    let rc = rc.clone();
                                    let comment_id = comment_id.clone();
                                    spawn_local(async move {
                                        match report_comment_api(&rc, &comment_id).await {
                                            Ok(()) => {
                                                if let Ok(mut app) = rc.try_borrow_mut() {
                                                    if app.load_token != req_load_token
                                                        || app.comments_req_token
                                                            != req_comments_token
                                                    {
                                                        return;
                                                    }
                                                    app.comments_liking.remove(&lock_key);
                                                    app.show_toast("Жалоба отправлена");
                                                }
                                            }
                                            Err(err) => {
                                                if let Ok(mut app) = rc.try_borrow_mut() {
                                                    if app.load_token != req_load_token
                                                        || app.comments_req_token
                                                            != req_comments_token
                                                    {
                                                        return;
                                                    }
                                                    app.comments_liking.remove(&lock_key);
                                                    app.show_toast(&format!(
                                                        "Не удалось отправить жалобу: {err}"
                                                    ));
                                                }
                                            }
                                        }
                                    });
                                },
                            );
                        }
                        let _ = menu.append_child(&report_btn);
                    }

                    if can_delete {
                        let confirming_del = confirm_action
                            .as_ref()
                            .map(|(id, act)| id == &comment.id && *act == "delete")
                            .unwrap_or(false);
                        let del_btn = button(if confirming_del {
                            "comment-menu-item danger confirm"
                        } else {
                            "comment-menu-item danger"
                        });
                        let _ = del_btn.set_attribute("role", "menuitem");
                        set_text(
                            &del_btn,
                            if confirming_del {
                                "Точно удалить?"
                            } else {
                                "Удалить"
                            },
                        );
                        if let Some(rc) = &rc_opt {
                            let rc = rc.clone();
                            let comment_id = comment.id.clone();
                            self.comments_listeners.push(
                                &del_btn,
                                "click",
                                move |ev: web_sys::MouseEvent| {
                                    ev.stop_propagation();
                                    if !confirming_del {
                                        if let Ok(mut app) = rc.try_borrow_mut() {
                                            app.confirm_comment_action =
                                                Some((comment_id.clone(), "delete"));
                                            app.rerender_comments_preserve_scroll();
                                        }
                                        return;
                                    }
                                    let del_key = format!("del:{comment_id}");
                                    let (req_load_token, req_comments_token) = {
                                        let Ok(mut app) = rc.try_borrow_mut() else {
                                            return;
                                        };
                                        if app.comments_liking.contains(&del_key) {
                                            return;
                                        }
                                        app.comments_liking.insert(del_key.clone());
                                        app.open_comment_menu = None;
                                        app.confirm_comment_action = None;
                                        app.rerender_comments_preserve_scroll();
                                        (app.load_token, app.comments_req_token)
                                    };
                                    let rc = rc.clone();
                                    let comment_id = comment_id.clone();
                                    spawn_local(async move {
                                        match delete_comment_api(&rc, &comment_id).await {
                                            Ok(()) => {
                                                if let Ok(mut app) = rc.try_borrow_mut() {
                                                    if app.load_token != req_load_token
                                                        || app.comments_req_token
                                                            != req_comments_token
                                                    {
                                                        return;
                                                    }
                                                    app.comments_liking.remove(&del_key);
                                                    let mut deleted_page: Option<Option<usize>> =
                                                        None;
                                                    if let Some(item) = app
                                                        .comments
                                                        .chapter
                                                        .iter_mut()
                                                        .find(|c| c.id == comment_id)
                                                    {
                                                        if !item.deleted {
                                                            deleted_page = Some(item.page);
                                                        }
                                                        item.deleted = true;
                                                        item.pinned = false;
                                                        item.hidden = false;
                                                        item.liked_by_me = false;
                                                    }
                                                    if let Some(page) = deleted_page {
                                                        match page {
                                                            Some(n) => {
                                                                if let Some(count) = app
                                                                    .comments_page_counts
                                                                    .get_mut(&n)
                                                                {
                                                                    *count =
                                                                        count.saturating_sub(1);
                                                                }
                                                            }
                                                            None => {
                                                                if let Some(count) = app
                                                                    .comments_chapter_count
                                                                    .as_mut()
                                                                {
                                                                    *count =
                                                                        count.saturating_sub(1);
                                                                }
                                                            }
                                                        }
                                                    }
                                                    app.sort_chapter_comments();
                                                    app.rerender_comments_preserve_scroll();
                                                    app.refresh_comments_ui();
                                                }
                                            }
                                            Err(err) => {
                                                if let Ok(mut app) = rc.try_borrow_mut() {
                                                    if app.load_token != req_load_token
                                                        || app.comments_req_token
                                                            != req_comments_token
                                                    {
                                                        return;
                                                    }
                                                    app.comments_liking.remove(&del_key);
                                                    app.show_toast(&format!(
                                                        "Удалить не удалось: {err}"
                                                    ));
                                                }
                                            }
                                        }
                                    });
                                },
                            );
                        }
                        let _ = menu.append_child(&del_btn);
                    }

                    let _ = menu_wrap.append_child(&menu);
                }

                let _ = author_row.append_child(&menu_wrap);
            }

            let _ = body.append_child(&author_row);

            if comment.deleted {
                let text = div("comment-text deleted-text");
                set_text(&text, "Этот комментарий удалён.");
                let _ = body.append_child(&text);
            } else if is_hidden {
                if can_moderate && !comment.text.trim().is_empty() {
                    let note = div("comment-mod-note");
                    set_text(&note, "Скрыт модератором");
                    let preview = div("comment-text hidden-preview");
                    set_text(&preview, &comment.text);
                    let _ = body.append_child(&note);
                    let _ = body.append_child(&preview);
                } else {
                    let text = div("comment-text hidden-text");
                    set_text(&text, "Комментарий скрыт модератором.");
                    let _ = body.append_child(&text);
                }
            } else {
                let text = div("comment-text");
                set_text(&text, &comment.text);
                let _ = body.append_child(&text);
            }

            let footer = div("comment-footer");
            let like_btn = button("like-btn");
            let like_disabled = comment.deleted || is_hidden;
            let liked = comment.liked_by_me && !like_disabled;
            set_class(&like_btn, "liked", liked);
            if like_disabled {
                let _ = like_btn.set_attribute("disabled", "");
            }
            like_btn.set_inner_html(icons::icon("heart"));
            let count_el = span("like-count");
            set_text(&count_el, &comment.likes.to_string());
            let _ = like_btn.append_child(&count_el);
            let _ = like_btn.set_attribute(
                "title",
                if like_disabled {
                    "—"
                } else if liked {
                    "Убрать отметку «Нравится»"
                } else {
                    "Нравится"
                },
            );
            if !like_disabled {
                if let Some(rc) = &rc_opt {
                    let rc = rc.clone();
                    let comment_id = comment.id.clone();
                    let btn_for_click = like_btn.clone();
                    let count_for_click = count_el.clone();
                    let initial_liked = liked;
                    let base_likes = comment.likes as i32;
                    if api_base.is_some() {
                        self.comments_listeners.push(
                            &like_btn,
                            "click",
                            move |_ev: web_sys::MouseEvent| {
                                let rc = rc.clone();
                                let comment_id = comment_id.clone();
                                let value = btn_for_click.clone();
                                let count = count_for_click.clone();
                                let like_key = format!("like:{comment_id}");
                                let (req_load_token, req_comments_token) = {
                                    let Ok(mut app) = rc.try_borrow_mut() else {
                                        return;
                                    };
                                    if app.comments_liking.contains(&like_key) {
                                        return;
                                    }
                                    app.comments_liking.insert(like_key.clone());
                                    (app.load_token, app.comments_req_token)
                                };
                                spawn_local(async move {
                                    let result = toggle_like_api(&rc, &comment_id).await;
                                    let stale = match rc.try_borrow_mut() {
                                        Ok(mut app) => {
                                            if app.load_token != req_load_token
                                                || app.comments_req_token != req_comments_token
                                            {
                                                true
                                            } else {
                                                app.comments_liking.remove(&like_key);
                                                false
                                            }
                                        }
                                        Err(_) => true,
                                    };
                                    if stale {
                                        return;
                                    }
                                    match result {
                                        Ok((likes, liked_by_me)) => {
                                            set_text(&count, &likes.to_string());
                                            set_class(&value, "liked", liked_by_me);
                                            if let Ok(mut app) = rc.try_borrow_mut() {
                                                for item in app.comments.chapter.iter_mut() {
                                                    if item.id == comment_id {
                                                        item.likes = likes;
                                                        item.liked_by_me = liked_by_me;
                                                    }
                                                }
                                            }
                                        }
                                        Err(err) => {
                                            if let Ok(mut app) = rc.try_borrow_mut() {
                                                app.show_toast(&format!("Лайк не удался: {err}"));
                                            }
                                        }
                                    }
                                });
                            },
                        );
                    } else {
                        let mut local_liked = initial_liked;
                        let rc_for_local = rc.clone();
                        let comment_id_local = comment.id.clone();
                        self.comments_listeners.push(
                            &like_btn,
                            "click",
                            move |_ev: web_sys::MouseEvent| {
                                local_liked = !local_liked;
                                let value = (base_likes - if initial_liked { 1 } else { 0 }
                                    + if local_liked { 1 } else { 0 })
                                .max(0);
                                set_text(&count_for_click, &value.to_string());
                                set_class(&btn_for_click, "liked", local_liked);
                                if let Ok(mut app) = rc_for_local.try_borrow_mut() {
                                    let thread_page = app.comments_thread_page;
                                    let page_items = match app.effective_comments_tab() {
                                        CommentsTab::Chapter => None,
                                        CommentsTab::Page => app
                                            .comments
                                            .pages
                                            .get_mut(&(thread_page + 1).to_string()),
                                    };
                                    if let Some(items) = page_items {
                                        if let Some(item) =
                                            items.iter_mut().find(|c| c.id == comment_id_local)
                                        {
                                            item.liked_by_me = local_liked;
                                            item.likes = value as u32;
                                        }
                                    } else if let Some(item) = app
                                        .comments
                                        .chapter
                                        .iter_mut()
                                        .find(|c| c.id == comment_id_local)
                                    {
                                        item.liked_by_me = local_liked;
                                        item.likes = value as u32;
                                    }
                                }
                            },
                        );
                    }
                }
            }
            let _ = footer.append_child(&like_btn);

            if comment.replies > 0 && !comment.deleted && (!is_hidden || can_moderate) {
                let replies = span("comment-replies");
                replies.set_inner_html(&format!(
                    "{}<span>Ответов: {}</span>",
                    icons::icon("reply"),
                    comment.replies
                ));
                let _ = footer.append_child(&replies);
            }
            let _ = body.append_child(&footer);
            let _ = card.append_child(&avatar);
            let _ = card.append_child(&body);
            let _ = self.dom.cp_list.append_child(&card);
        }

        if api_base.is_some() && self.comments_next_cursor.is_some() {
            let more_btn = button("cp-load-more");
            if self.comments_loading_more {
                set_text(&more_btn, "Загрузка…");
                let _ = more_btn.set_attribute("disabled", "");
            } else {
                set_text(&more_btn, "Показать ещё");
            }
            if let Some(rc) = &rc_opt {
                let rc = rc.clone();
                self.comments_listeners.push(
                    &more_btn,
                    "click",
                    move |_ev: web_sys::MouseEvent| {
                        spawn_comments_load_more(&rc);
                    },
                );
            }
            let _ = self.dom.cp_list.append_child(&more_btn);
        }
    }
}

fn stable_hash(text: &str) -> usize {
    let mut hash: u32 = 2166136261;
    for byte in text.as_bytes() {
        hash ^= *byte as u32;
        hash = hash.wrapping_mul(16777619);
    }
    (hash as usize) % 6
}

pub(crate) struct ApiAuth {
    pub token: Option<String>,
    pub credentials: CommentsCredentials,
    pub csrf: Option<(String, String)>,
}

impl ReaderApp {
    pub(crate) fn comments_api_auth(&self) -> ApiAuth {
        ApiAuth {
            token: self.comments_token.clone(),
            credentials: self.comments_credentials,
            csrf: self
                .comments_csrf
                .as_ref()
                .map(|val| (self.comments_csrf_header.clone(), val.clone())),
        }
    }
}

/// Фолбэк аватарки: цветной квадрат с инициалом (на стабильной палитре).
/// Свободная функция: вызывается и при отсутствии URL, и из error-слушателя
/// без заимствования `ReaderApp`. `set_inner_html("")` сам убирает битый <img>.
fn apply_avatar_fallback(avatar: &HtmlElement, author: &str) {
    avatar.set_inner_html("");
    let palette_index = stable_hash(author) % 6;
    let _ = avatar
        .class_list()
        .add_1(&format!("avatar-{palette_index}"));
    let initial = author
        .trim()
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "?".to_string());
    set_text(avatar, &initial);
}

fn api_base_and_auth(rc: &Rc<RefCell<ReaderApp>>) -> Result<(String, ApiAuth), String> {
    let app = rc
        .try_borrow()
        .map_err(|_| "Приложение занято".to_string())?;
    let api = app
        .comments_api
        .clone()
        .ok_or_else(|| "commentsApi не настроен".to_string())?;
    Ok((api, app.comments_api_auth()))
}

pub(crate) struct CommentsApiLoaded {
    pub data: CommentsData,
    pub next_cursor: Option<String>,
    pub can_moderate: bool,
    pub supports_pages: Option<bool>,
    pub page_counts: Option<HashMap<usize, usize>>,
    pub chapter_count: Option<usize>,
}

/// Загрузить страницу комментариев через API.
/// Контракт: GET {base}?chapter={chapterId}[&page={n}][&cursor=…] → {ok, data:{…}}.
pub(crate) async fn load_comments_api(
    rc: &Rc<RefCell<ReaderApp>>,
    api_base: &str,
    auth: ApiAuth,
    cursor: Option<&str>,
    page: Option<usize>,
) -> Result<CommentsApiLoaded, String> {
    let chapter_id = {
        let app = rc
            .try_borrow()
            .map_err(|_| "Приложение занято".to_string())?;
        app.current_chapter_id()
    };
    let url = build_comments_list_url(api_base, &chapter_id, page, cursor);
    let text = api_request(&url, "GET", &auth, None).await?;
    parse_api_page(&text)
}

fn parse_api_page(text: &str) -> Result<CommentsApiLoaded, String> {
    let page: CommentsApiPage = serde_json::from_str(text)
        .map_err(|e| format!("Ошибка JSON ответа API комментариев: {e}"))?;
    if !page.ok {
        return Err(format_api_error(
            page.error.as_ref(),
            "API комментариев вернул ok:false",
        ));
    }
    let mut data = CommentsData::default();
    data.chapter.extend(page.data.items);
    let next_cursor = page
        .data
        .next_cursor
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let page_counts = page.data.page_counts.map(|counts| {
        counts
            .into_iter()
            .filter_map(|(key, count)| {
                key.trim()
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n >= 1)
                    .map(|n| (n, count))
            })
            .collect()
    });
    Ok(CommentsApiLoaded {
        data,
        next_cursor,
        can_moderate: page.data.can_moderate,
        supports_pages: page.data.supports_pages,
        page_counts,
        chapter_count: page.data.chapter_count,
    })
}

struct ScopeLoadStart {
    api: String,
    auth: ApiAuth,
    scope: Option<usize>,
    chapter_id: String,
    req_token: u32,
    load_token: u32,
}

fn begin_comments_scope_load(
    app: &mut ReaderApp,
    api: String,
    scope: Option<usize>,
) -> ScopeLoadStart {
    if app.comments_loaded_scope != Some(scope) {
        app.comments = CommentsData::default();
        app.comments_next_cursor = None;
    }
    app.comments_req_token = app.comments_req_token.wrapping_add(1);
    app.comments_loading = true;
    app.comments_loading_more = false;
    app.comments_loaded = false;
    app.comments_error = None;
    app.comments_sending = false;
    app.comments_liking.clear();
    app.can_moderate = false;
    app.open_comment_menu = None;
    app.confirm_comment_action = None;
    app.comments_loaded_scope = Some(scope);
    let _ = app.dom.cp_send.remove_attribute("disabled");
    if app.comments_open && app.mode != Mode::Double {
        app.render_comments_list();
    }
    app.refresh_comments_ui();
    ScopeLoadStart {
        api,
        auth: app.comments_api_auth(),
        scope,
        chapter_id: app.current_chapter_id(),
        req_token: app.comments_req_token,
        load_token: app.load_token,
    }
}

fn spawn_comments_scope_load_with_start(rc: &Rc<RefCell<ReaderApp>>, start: ScopeLoadStart) {
    let ScopeLoadStart {
        api,
        auth,
        scope,
        chapter_id,
        req_token,
        load_token,
    } = start;
    let rc_inner = rc.clone();
    spawn_local(async move {
        let result = load_comments_api(&rc_inner, &api, auth, None, scope).await;
        let follow_page = {
            let Ok(mut app) = rc_inner.try_borrow_mut() else {
                return;
            };
            if app.comments_req_token != req_token
                || app.load_token != load_token
                || app.current_chapter_id() != chapter_id
            {
                return;
            }
            let succeeded = result.is_ok();
            app.apply_api_comments_result(scope, result);
            if succeeded
                && scope.is_none()
                && app.comments_supports_pages
                && !app.is_page_tab_hidden()
                && app.comments_tab == CommentsTab::Page
            {
                Some(app.current_page + 1)
            } else {
                None
            }
        };
        if let Some(page) = follow_page {
            spawn_comments_scope_load(&rc_inner, api, Some(page));
        }
    });
}

pub(crate) fn spawn_comments_scope_load(
    rc: &Rc<RefCell<ReaderApp>>,
    api: String,
    scope: Option<usize>,
) {
    let start = {
        let Ok(mut app) = rc.try_borrow_mut() else {
            return;
        };
        begin_comments_scope_load(&mut app, api, scope)
    };
    spawn_comments_scope_load_with_start(rc, start);
}

impl ReaderApp {
    pub(crate) fn apply_api_comments_result(
        &mut self,
        scope: Option<usize>,
        result: Result<CommentsApiLoaded, String>,
    ) {
        self.comments_loading = false;
        self.comments_loading_more = false;
        self.comments_loaded = true;
        self.open_comment_menu = None;
        self.confirm_comment_action = None;
        match result {
            Ok(loaded) => {
                self.can_moderate = loaded.can_moderate;
                if let Some(supported) = loaded.supports_pages {
                    self.comments_supports_pages = supported;
                } else if scope.is_none() {
                    self.comments_supports_pages = false;
                }
                if let Some(counts) = loaded.page_counts {
                    self.comments_page_counts = counts;
                }
                if let Some(count) = loaded.chapter_count {
                    self.comments_chapter_count = Some(count);
                }
                self.comments_next_cursor = loaded.next_cursor;
                self.comments = loaded.data;
                self.sort_chapter_comments();
                self.comments_error = None;
                self.comments_loaded_scope = Some(scope);
            }
            Err(err) => {
                self.can_moderate = false;
                self.comments_next_cursor = None;
                self.comments = CommentsData::default();
                self.comments_error = Some(err);
                self.comments_loaded_scope = None;
            }
        }
        if self.effective_comments_tab() == CommentsTab::Page && self.pending_page.is_none() {
            self.comments_thread_page = self.current_page;
        }
        if self.comments_open && self.mode != Mode::Double {
            self.render_comments_list();
            if !self.is_flow_layout() {
                let top = if self.effective_comments_tab() == CommentsTab::Page {
                    *self
                        .comments_scroll_mem
                        .get(&self.comments_thread_page)
                        .unwrap_or(&0)
                } else {
                    self.chapter_scroll
                };
                self.dom.cp_scroll.set_scroll_top(top.max(0));
            }
        }
        self.refresh_controls();
        self.refresh_comments_ui();
    }
}

fn spawn_comments_load_more(rc: &Rc<RefCell<ReaderApp>>) {
    let (api, cursor, scope, auth, load_token, req_token, chapter_id) = {
        let Ok(mut app) = rc.try_borrow_mut() else {
            return;
        };
        if app.comments_loading || app.comments_loading_more {
            return;
        }
        let Some(api) = app.comments_api.clone() else {
            return;
        };
        let Some(cursor) = app.comments_next_cursor.clone() else {
            return;
        };
        let Some(scope) = app.comments_loaded_scope else {
            return;
        };
        app.comments_debounce_timer = None;
        app.comments_loading_more = true;
        app.rerender_comments_preserve_scroll();
        (
            api,
            cursor,
            scope,
            app.comments_api_auth(),
            app.load_token,
            app.comments_req_token,
            app.current_chapter_id(),
        )
    };
    let rc_inner = rc.clone();
    spawn_local(async move {
        let result = load_comments_api(&rc_inner, &api, auth, Some(&cursor), scope).await;
        if let Ok(mut app) = rc_inner.try_borrow_mut() {
            if app.load_token != load_token
                || app.comments_req_token != req_token
                || app.current_chapter_id() != chapter_id
            {
                return;
            }
            app.comments_loading_more = false;
            match result {
                Ok(loaded) => {
                    app.can_moderate = loaded.can_moderate;
                    if let Some(supported) = loaded.supports_pages {
                        app.comments_supports_pages = supported;
                    }
                    if let Some(counts) = loaded.page_counts {
                        app.comments_page_counts = counts;
                    }
                    if let Some(count) = loaded.chapter_count {
                        app.comments_chapter_count = Some(count);
                    }
                    // Защита от зацикливания, если сервер вернул тот же самый курсор.
                    app.comments_next_cursor = loaded.next_cursor.filter(|next| next != &cursor);
                    for item in loaded.data.chapter {
                        let duplicate = !item.id.is_empty()
                            && app.comments.chapter.iter().any(|c| c.id == item.id);
                        if !duplicate {
                            app.comments.chapter.push(item);
                        }
                    }
                    app.sort_chapter_comments();
                    app.rerender_comments_preserve_scroll();
                    app.refresh_comments_ui();
                }
                Err(err) => {
                    // Курсор сохраняем, чтобы пользователь мог повторить попытку.
                    app.rerender_comments_preserve_scroll();
                    app.show_toast(&format!("Не удалось загрузить ещё: {err}"));
                }
            }
        }
    });
}

#[derive(serde::Deserialize)]
struct ApiErrorEnvelope {
    #[serde(default)]
    error: Option<crate::manifest::CommentsApiError>,
}

fn format_api_error(error: Option<&crate::manifest::CommentsApiError>, fallback: &str) -> String {
    match error.map(|e| e.message.trim()).filter(|m| !m.is_empty()) {
        Some(msg) => msg.to_string(),
        None => fallback.to_string(),
    }
}

fn encode_segment(value: &str) -> String {
    String::from(js_sys::encode_uri_component(value))
}

fn build_comments_list_url(
    api_base: &str,
    chapter_id: &str,
    page: Option<usize>,
    cursor: Option<&str>,
) -> String {
    let (base_and_query, fragment) = match api_base.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (api_base, None),
    };
    let mut out = base_and_query.to_string();
    let mut has_query = out.contains('?');
    if !chapter_id.is_empty() {
        out.push(if has_query { '&' } else { '?' });
        has_query = true;
        out.push_str("chapter=");
        out.push_str(&encode_segment(chapter_id));
    }
    if let Some(page) = page {
        out.push(if has_query { '&' } else { '?' });
        has_query = true;
        out.push_str("page=");
        out.push_str(&page.to_string());
    }
    if let Some(cur) = cursor.map(str::trim).filter(|s| !s.is_empty()) {
        out.push(if has_query { '&' } else { '?' });
        out.push_str("cursor=");
        out.push_str(&encode_segment(cur));
    }
    if let Some(f) = fragment {
        out.push('#');
        out.push_str(f);
    }
    out
}

fn build_comment_item_url(api_base: &str, comment_id: &str, suffix: &str) -> String {
    let (base_and_query, fragment) = match api_base.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (api_base, None),
    };
    let (path, query) = match base_and_query.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (base_and_query, None),
    };
    let mut out = format!(
        "{}/{}{}",
        path.trim_end_matches('/'),
        encode_segment(comment_id),
        suffix
    );
    if let Some(q) = query {
        out.push('?');
        out.push_str(q);
    }
    if let Some(f) = fragment {
        out.push('#');
        out.push_str(f);
    }
    out
}

/// Универсальный запрос к commentsApi с JSON-телом и методом.
/// Возвращает текст ответа; на ошибке разбирает `{ok:false, error:{message}}`.
async fn api_request(
    url: &str,
    method: &str,
    auth: &ApiAuth,
    body: Option<&str>,
) -> Result<String, String> {
    let window = dom::window();
    let headers = web_sys::Headers::new().map_err(|e| js_error_string(e.into()))?;
    if body.is_some() {
        headers
            .set("Content-Type", "application/json")
            .map_err(|e| js_error_string(e.into()))?;
    }
    if let Some(token) = auth.token.as_deref() {
        headers
            .set("Authorization", &format!("Bearer {token}"))
            .map_err(|e| js_error_string(e.into()))?;
    }
    if method != "GET" && method != "HEAD" {
        if let Some((header_name, csrf_val)) = &auth.csrf {
            headers
                .set(header_name, csrf_val)
                .map_err(|e| js_error_string(e.into()))?;
        }
    }
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    init.set_headers(&headers);
    init.set_credentials(auth.credentials.to_web_sys());
    if let Some(body) = body {
        init.set_body(&JsValue::from_str(body));
    }
    let request = web_sys::Request::new_with_str_and_init(url, &init)
        .map_err(|e| js_error_string(e.into()))?;
    let response_value = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(js_error_string)?;
    let response: Response = response_value
        .dyn_into()
        .map_err(|_| "Некорректный ответ сервера".to_string())?;
    if !response.ok() {
        let status = response.status();
        let body_text = JsFuture::from(response.text().map_err(js_error_string)?)
            .await
            .map_err(js_error_string)?
            .as_string()
            .unwrap_or_default();
        if let Ok(env) = serde_json::from_str::<ApiErrorEnvelope>(&body_text) {
            if let Some(msg) = env
                .error
                .as_ref()
                .map(|e| e.message.trim())
                .filter(|m| !m.is_empty())
            {
                return Err(format!("HTTP {status}: {msg}"));
            }
        }
        let mut message = format!("Сервер вернул HTTP {status}");
        if !body_text.is_empty() && body_text.len() < 300 {
            message.push_str(&format!(": {body_text}"));
        }
        return Err(message);
    }
    let text_value = JsFuture::from(response.text().map_err(js_error_string)?)
        .await
        .map_err(js_error_string)?;
    Ok(text_value.as_string().unwrap_or_default())
}

#[derive(serde::Serialize)]
struct PostCommentBody<'a> {
    chapter: &'a str,
    text: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    page: Option<usize>,
}

/// POST комментария: {base} {chapter, parentId?, text, page?} → {ok, data:{comment, canModerate?}}.
pub(crate) async fn post_comment_api(
    rc: &Rc<RefCell<ReaderApp>>,
    text: &str,
) -> Result<(Comment, Option<bool>), String> {
    let (api_base, auth, chapter_id, page) = {
        let app = rc
            .try_borrow()
            .map_err(|_| "Приложение занято".to_string())?;
        let api = app
            .comments_api
            .clone()
            .ok_or_else(|| "commentsApi не настроен".to_string())?;
        let chapter_id = app.current_chapter_id();
        let page = if app.comments_supports_pages
            && !app.is_page_tab_hidden()
            && app.comments_tab == CommentsTab::Page
        {
            Some(app.current_page + 1)
        } else {
            None
        };
        (api, app.comments_api_auth(), chapter_id, page)
    };
    let body = serde_json::to_string(&PostCommentBody {
        chapter: &chapter_id,
        text,
        page,
    })
    .map_err(|e| format!("Ошибка сериализации POST: {e}"))?;
    let text = api_request(&api_base, "POST", &auth, Some(&body)).await?;
    let parsed: CommentsApiMutation =
        serde_json::from_str(&text).map_err(|e| format!("Ошибка JSON ответа на POST: {e}"))?;
    if !parsed.ok {
        return Err(format_api_error(
            parsed.error.as_ref(),
            "API вернул ok:false",
        ));
    }
    let comment = parsed
        .data
        .comment
        .ok_or_else(|| "API не вернул созданный комментарий".to_string())?;
    Ok((comment, parsed.data.can_moderate))
}

/// DELETE комментария: {base}/{id} → {ok:true}.
async fn delete_comment_api(rc: &Rc<RefCell<ReaderApp>>, comment_id: &str) -> Result<(), String> {
    let (api_base, auth) = api_base_and_auth(rc)?;
    let url = build_comment_item_url(&api_base, comment_id, "");
    let text = api_request(&url, "DELETE", &auth, None).await?;
    let parsed: CommentsApiMutation =
        serde_json::from_str(&text).map_err(|e| format!("Ошибка JSON ответа на DELETE: {e}"))?;
    if !parsed.ok {
        return Err(format_api_error(
            parsed.error.as_ref(),
            "API вернул ok:false",
        ));
    }
    Ok(())
}

/// PUT like: {base}/{id}/like → {ok, data:{likes, likedByMe}}.
async fn toggle_like_api(
    rc: &Rc<RefCell<ReaderApp>>,
    comment_id: &str,
) -> Result<(u32, bool), String> {
    let (api_base, auth) = api_base_and_auth(rc)?;
    let url = build_comment_item_url(&api_base, comment_id, "/like");
    let text = api_request(&url, "PUT", &auth, None).await?;
    let parsed: CommentsApiMutation =
        serde_json::from_str(&text).map_err(|e| format!("Ошибка JSON ответа на like: {e}"))?;
    if !parsed.ok {
        return Err(format_api_error(
            parsed.error.as_ref(),
            "API вернул ok:false",
        ));
    }
    Ok((
        parsed.data.likes.unwrap_or(0),
        parsed.data.liked_by_me.unwrap_or(false),
    ))
}

/// PUT pin: {base}/{id}/pin → {ok, data:{pinned}}.
async fn toggle_pin_api(
    rc: &Rc<RefCell<ReaderApp>>,
    comment_id: &str,
) -> Result<Option<bool>, String> {
    let (api_base, auth) = api_base_and_auth(rc)?;
    let url = build_comment_item_url(&api_base, comment_id, "/pin");
    let text = api_request(&url, "PUT", &auth, None).await?;
    let parsed: CommentsApiMutation =
        serde_json::from_str(&text).map_err(|e| format!("Ошибка JSON ответа на pin: {e}"))?;
    if !parsed.ok {
        return Err(format_api_error(
            parsed.error.as_ref(),
            "API вернул ok:false",
        ));
    }
    Ok(parsed.data.pinned)
}

/// PUT hide: {base}/{id}/hide → {ok, data:{hidden, hiddenBy?, moderatedAt?}}.
async fn hide_comment_api(
    rc: &Rc<RefCell<ReaderApp>>,
    comment_id: &str,
) -> Result<(bool, Option<String>, Option<String>), String> {
    let (api_base, auth) = api_base_and_auth(rc)?;
    let url = build_comment_item_url(&api_base, comment_id, "/hide");
    let text = api_request(&url, "PUT", &auth, None).await?;
    let parsed: CommentsApiMutation =
        serde_json::from_str(&text).map_err(|e| format!("Ошибка JSON ответа на hide: {e}"))?;
    if !parsed.ok {
        return Err(format_api_error(
            parsed.error.as_ref(),
            "API вернул ok:false",
        ));
    }
    Ok((
        parsed.data.hidden.unwrap_or(true),
        parsed.data.hidden_by,
        parsed.data.moderated_at,
    ))
}

/// PUT restore: {base}/{id}/restore → {ok, data:{hidden, moderatedAt?}}.
async fn restore_comment_api(
    rc: &Rc<RefCell<ReaderApp>>,
    comment_id: &str,
) -> Result<(bool, Option<String>), String> {
    let (api_base, auth) = api_base_and_auth(rc)?;
    let url = build_comment_item_url(&api_base, comment_id, "/restore");
    let text = api_request(&url, "PUT", &auth, None).await?;
    let parsed: CommentsApiMutation =
        serde_json::from_str(&text).map_err(|e| format!("Ошибка JSON ответа на restore: {e}"))?;
    if !parsed.ok {
        return Err(format_api_error(
            parsed.error.as_ref(),
            "API вернул ok:false",
        ));
    }
    Ok((
        parsed.data.hidden.unwrap_or(false),
        parsed.data.moderated_at,
    ))
}

/// POST report: {base}/{id}/report {reason?} → {ok, data:{reported:true}}.
async fn report_comment_api(rc: &Rc<RefCell<ReaderApp>>, comment_id: &str) -> Result<(), String> {
    let (api_base, auth) = api_base_and_auth(rc)?;
    let url = build_comment_item_url(&api_base, comment_id, "/report");
    let text = api_request(&url, "POST", &auth, Some("{}")).await?;
    let parsed: CommentsApiMutation =
        serde_json::from_str(&text).map_err(|e| format!("Ошибка JSON ответа на report: {e}"))?;
    if !parsed.ok {
        return Err(format_api_error(
            parsed.error.as_ref(),
            "API вернул ok:false",
        ));
    }
    if parsed.data.reported == Some(false) {
        return Err("Сервер отклонил жалобу".to_string());
    }
    Ok(())
}
