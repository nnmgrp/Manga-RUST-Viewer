use super::*;
use crate::dom::{set_hidden, ListenerSet};
use wasm_bindgen::JsCast;

impl ReaderApp {
    pub fn current_chapter_index(&self) -> Option<usize> {
        self.chapters
            .iter()
            .position(|chapter| chapter.url == self.manifest_url)
    }

    pub fn next_chapter(&self) -> Option<ChapterEntry> {
        let index = self.current_chapter_index()?;
        self.chapters.get(index + 1).cloned()
    }

    pub fn open_next_chapter(&mut self) {
        if let Some(next) = self.next_chapter() {
            self.open_chapter(&next.url);
        }
    }

    pub fn forum_url_for_current(&self) -> Option<String> {
        if self.forum_enabled == Some(false) || self.hide_forum == Some(true) {
            return None;
        }
        let template = self.forum_url_template.as_deref()?.trim();
        if template.is_empty() {
            return None;
        }
        let manifest = self.manifest.as_ref()?;
        let chapter_number = self
            .current_chapter_index()
            .map(|index| (index + 1).to_string())
            .unwrap_or_default();
        let mut url = template
            .replace("{series}", &encode_uri(&manifest.series))
            .replace("{chapter}", &chapter_number)
            .replace("{chapterLabel}", &encode_uri(&manifest.chapter_label))
            .replace("{chapterTitle}", &encode_uri(&manifest.title))
            .replace("{title}", &encode_uri(&manifest.title));
        if chapter_number.is_empty() {
            // Убрать параметр целиком, чтобы не слать литеральный `chapter=`.
            url = url.replace("&chapter=", "&").replace("?chapter=", "?");
        }
        let base = self
            .forum_base_url
            .as_deref()
            .unwrap_or(self.manifest_url.as_str());
        let resolved = absolutize(base, &url);
        if resolved.starts_with("http://") || resolved.starts_with("https://") {
            Some(resolved)
        } else {
            None
        }
    }

    pub fn refresh_end_visibility(&self) {
        let loaded = self.manifest.is_some() && !self.loading && self.error.is_none();
        set_hidden(
            &self.dom.chapter_end,
            !(loaded && self.end_screen && self.mode != Mode::Feed),
        );
        set_hidden(&self.dom.feed_end, !(loaded && self.mode == Mode::Feed));
    }

    pub fn render_end_pages(&mut self) {
        let html = self.end_card_html();
        self.dom.chapter_end.set_inner_html(&html);
        self.dom.feed_end.set_inner_html(&html);
        self.end_listeners.clear();
        let Some(rc) = self.self_ref.upgrade() else {
            return;
        };
        for container in [&self.dom.chapter_end, &self.dom.feed_end] {
            bind_end_button(
                container,
                ".end-next",
                &rc,
                |app| app.open_next_chapter(),
                &mut self.end_listeners,
            );
            bind_end_button(
                container,
                ".end-comments",
                &rc,
                |app| app.end_to_comments(),
                &mut self.end_listeners,
            );
            bind_end_button(
                container,
                ".end-restart",
                &rc,
                |app| app.end_restart(),
                &mut self.end_listeners,
            );
        }
    }

    pub fn end_card_html(&self) -> String {
        let next = self.next_chapter();
        let forum_url = self.forum_url_for_current();
        let mut html = String::from(r#"<div class="end-card">"#);
        html.push_str(&format!(
            r#"<div class="end-icon">{}</div>"#,
            icons::icon("check")
        ));
        if let Some(chapter) = &next {
            let fallback_number = self
                .current_chapter_index()
                .map(|index| index + 2)
                .unwrap_or(2);
            let label = if chapter.label.is_empty() {
                format!("Глава {}", fallback_number)
            } else {
                chapter.label.clone()
            };
            let title = if chapter.title.is_empty() {
                "Без названия".to_string()
            } else {
                chapter.title.clone()
            };
            html.push_str(r#"<div class="end-kicker">Глава завершена</div>"#);
            html.push_str(r#"<div class="end-preview">"#);
            if chapter.cover.is_empty() {
                html.push_str(&format!(
                    r#"<div class="end-preview-cover">{}</div>"#,
                    icons::icon("single")
                ));
            } else {
                match super::safe_url_strict(&chapter.cover) {
                    Some(url) => {
                        html.push_str(&format!(
                            r#"<div class="end-preview-cover"><img src="{}" alt="Обложка следующей главы" loading="lazy" decoding="async" draggable="false"></div>"#,
                            super::escape_attr(&url)
                        ));
                    }
                    None => {
                        html.push_str(&format!(
                            r#"<div class="end-preview-cover">{}</div>"#,
                            icons::icon("single")
                        ));
                    }
                }
            }
            html.push_str(&format!(
                r#"<div class="end-preview-meta"><div class="end-preview-label">{}</div><div class="end-preview-title">{}</div></div></div>"#,
                super::escape_attr(&label),
                super::escape_attr(&title)
            ));
            html.push_str(r#"<div class="end-title">Продолжить читать следующую главу?</div>"#);
        } else if self.chapters_finished {
            html.push_str(r#"<div class="end-title">Конец.</div>"#);
        } else {
            html.push_str(
                r#"<div class="end-title">Все главы прочитаны, продолжение следует</div>"#,
            );
        }
        html.push_str(r#"<div class="end-actions">"#);
        if next.is_some() {
            html.push_str(
                r#"<button type="button" class="btn primary end-next">Читать следующую главу</button>"#,
            );
        }
        if let Some(url) = forum_url {
            html.push_str(&format!(
                r#"<a class="btn ghost end-forum" href="{}" target="_blank" rel="noopener noreferrer">{}{}</a>"#,
                super::escape_attr(&url),
                icons::icon("message"),
                "Обсудить на форуме"
            ));
        }
        if self.mode == Mode::Double && self.comments_enabled {
            html.push_str(
                r#"<button type="button" class="btn ghost end-comments">Читать с комментариями</button>"#,
            );
        }
        html.push_str(
            r#"<button type="button" class="btn ghost end-restart">В начало главы</button>"#,
        );
        html.push_str("</div></div>");
        html
    }
}

fn bind_end_button(
    container: &HtmlElement,
    selector: &str,
    rc: &Rc<RefCell<ReaderApp>>,
    action: fn(&mut ReaderApp),
    listeners: &mut ListenerSet,
) {
    let Ok(Some(node)) = container.query_selector(selector) else {
        return;
    };
    let Ok(button) = node.dyn_into::<HtmlElement>() else {
        return;
    };
    let rc = rc.clone();
    listeners.push(&button, "click", move |_ev: web_sys::MouseEvent| {
        if let Ok(mut app) = rc.try_borrow_mut() {
            action(&mut app);
        }
    });
}

/// URL-кодирование подставляемых значений в шаблон ссылки на форум,
/// чтобы спецсимволы (`&`, `#`, пробелы) не ломали параметры.
fn encode_uri(value: &str) -> String {
    String::from(js_sys::encode_uri_component(value.trim()))
}
