mod app;
mod dom;
mod icons;
mod manifest;
mod settings;

use custom_elements::{inject_style, CustomElement};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, ShadowRoot};

use app::ReaderApp;

#[derive(Default)]
struct ReaderElement {
    root: Option<HtmlElement>,
    app: Option<Rc<RefCell<ReaderApp>>>,
}

impl CustomElement for ReaderElement {
    fn shadow() -> bool {
        true
    }

    fn observed_attributes() -> &'static [&'static str] {
        &[
            "manifest",
            "theme",
            "mode",
            "fit",
            "direction",
            "comments",
            "comments-layout",
            "comments-tab",
            "comments-api",
            "comments-token",
            "comments-me",
            "comments-credentials",
            "comments-csrf",
            "comments-csrf-header",
            "chrome",
            "progress",
        ]
    }

    fn inject_children(&mut self, this: &HtmlElement) {
        inject_style(this, include_str!("style.css"));
        let document = dom::document();
        let root_node = document.create_element("div").expect("create reader root");
        let _ = root_node.set_class_name("mr-root");
        let _ = root_node.set_attribute("data-theme", "light");
        let _ = this.append_child(&root_node);
        self.root = Some(root_node.unchecked_into());
    }

    fn connected_callback(&mut self, this: &HtmlElement) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let Some(shadow): Option<ShadowRoot> = this.shadow_root() else {
            return;
        };
        let _ = this.set_attribute("tabindex", "0");
        // Повторное подключение (элемент переносили в DOM или отключали):
        // слушатели были сняты в disconnected_callback — восстанавливаем их.
        if let Some(app) = self.app.clone() {
            if app.try_borrow().is_ok() {
                ReaderApp::reattach(&app);
            } else {
                let host = this.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    if host.is_connected() {
                        ReaderApp::reattach(&app);
                    }
                });
            }
            return;
        }
        let app = ReaderApp::create(this.clone(), root, shadow);
        self.app = Some(app);
    }

    fn disconnected_callback(&mut self, this: &HtmlElement) {
        // Элемент удалён из DOM (или переносится): снимаем все слушатели,
        // чтобы замыкания не удерживали ReaderApp и не продолжали ловить
        // события window (keydown/resize/pointermove) после удаления.
        let Some(app) = self.app.clone() else {
            return;
        };
        if let Ok(mut state) = app.try_borrow_mut() {
            state.detach_listeners();
            return;
        }
        let host = this.clone();
        wasm_bindgen_futures::spawn_local(async move {
            // Если элемент уже снова подключён (remove()+appendChild() во время
            // заимствования), не снимаем слушатели — иначе reattach сломается.
            if !host.is_connected() {
                if let Ok(mut state) = app.try_borrow_mut() {
                    state.detach_listeners();
                }
            }
        });
    }

    fn attribute_changed_callback(
        &mut self,
        _this: &HtmlElement,
        name: String,
        _old_value: Option<String>,
        new_value: Option<String>,
    ) {
        let Some(app) = self.app.clone() else {
            return;
        };
        if let Ok(mut state) = app.try_borrow_mut() {
            state.on_attribute_changed(&name, new_value);
            return;
        }
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok(mut state) = app.try_borrow_mut() {
                state.on_attribute_changed(&name, new_value);
            }
        });
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    ReaderElement::define("manga-reader");
    web_sys::console::log_1(
        &format!(
            "[manga-reader] v{} готов (custom element <manga-reader>)",
            env!("CARGO_PKG_VERSION")
        )
        .into(),
    );
}

/// Версия сборки — для диагностики на стороне сайта.
#[wasm_bindgen]
pub fn manga_reader_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Передать манифест главы JS-объектом вместо URL:
/// `mrvBindings.set_manifest_data(el, manifestObject)`.
/// Схема объекта совпадает с manifest.json (pages, series, title,
/// chaptersUrl, commentsUrl, readingDirection…). Относительные пути
/// страниц разрешаются от адреса текущей страницы.
#[wasm_bindgen]
pub fn set_manifest_data(element: &web_sys::Element, data: JsValue) -> Result<(), JsValue> {
    app::set_manifest_data_for_element(element, data)
}
