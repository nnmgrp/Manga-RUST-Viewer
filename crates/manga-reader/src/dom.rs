use std::any::Any;
use wasm_bindgen::convert::FromWasmAbi;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, EventTarget, HtmlElement, HtmlImageElement, Window};

pub fn window() -> Window {
    web_sys::window().expect("window is unavailable")
}

pub fn document() -> Document {
    window().document().expect("document is unavailable")
}

pub fn el(tag: &str, class: &str) -> HtmlElement {
    let node = document().create_element(tag).expect("create element");
    let el: HtmlElement = node.unchecked_into();
    if !class.is_empty() {
        let _ = el.set_class_name(class);
    }
    el
}

pub fn div(class: &str) -> HtmlElement {
    el("div", class)
}

pub fn span(class: &str) -> HtmlElement {
    el("span", class)
}

pub fn button(class: &str) -> HtmlElement {
    let b = el("button", class);
    let _ = b.set_attribute("type", "button");
    b
}

pub fn img(class: &str) -> HtmlImageElement {
    let node = document().create_element("img").expect("create img");
    let image: HtmlImageElement = node.unchecked_into();
    let _ = image.set_class_name(class);
    let _ = image.set_attribute("draggable", "false");
    let _ = image.set_attribute("decoding", "async");
    image
}

pub fn set_text(el: &HtmlElement, text: &str) {
    el.set_text_content(Some(text));
}

pub trait FallbackElement: JsCast {
    fn detached_fallback() -> Self;
}

impl FallbackElement for HtmlElement {
    fn detached_fallback() -> Self {
        el("div", "")
    }
}

impl FallbackElement for web_sys::HtmlInputElement {
    fn detached_fallback() -> Self {
        el("input", "").unchecked_into()
    }
}

impl FallbackElement for web_sys::HtmlTextAreaElement {
    fn detached_fallback() -> Self {
        el("textarea", "").unchecked_into()
    }
}

pub fn try_qs<T: JsCast>(root: &Element, selector: &str) -> Option<T> {
    let found = root.query_selector(selector).ok().flatten()?;
    found.dyn_into::<T>().ok()
}

pub fn qs<T: FallbackElement>(root: &Element, selector: &str) -> T {
    if let Some(found) = try_qs::<T>(root, selector) {
        return found;
    }
    web_sys::console::error_1(&JsValue::from_str(&format!(
        "manga-reader: missing or unexpected element for selector '{selector}'"
    )));
    T::detached_fallback()
}

/// Один зарегистрированный слушатель. При удалении guard-а слушатель
/// снимается с цели, а замыкание освобождается — это разрывает удержание
/// `Rc<RefCell<ReaderApp>>` из замыканий при отключении элемента от DOM.
pub struct ListenerGuard {
    target: EventTarget,
    event: String,
    function: JsValue,
    capture: bool,
    _closure: Box<dyn Any>,
}

impl ListenerGuard {
    fn new<T: JsCast + FromWasmAbi + 'static>(
        target: &EventTarget,
        event: &str,
        f: impl FnMut(T) + 'static,
    ) -> Self {
        let closure = Closure::<dyn FnMut(T)>::new(f);
        let function: JsValue = closure.as_ref().clone();
        let _ = target.add_event_listener_with_callback(event, function.unchecked_ref());
        Self {
            target: target.clone(),
            event: event.to_string(),
            function,
            capture: false,
            _closure: Box::new(closure),
        }
    }

    fn new_non_passive<T: JsCast + FromWasmAbi + 'static>(
        target: &EventTarget,
        event: &str,
        f: impl FnMut(T) + 'static,
    ) -> Self {
        let closure = Closure::<dyn FnMut(T)>::new(f);
        let function: JsValue = closure.as_ref().clone();
        let opts = web_sys::AddEventListenerOptions::new();
        opts.set_passive(false);
        let _ = target.add_event_listener_with_callback_and_add_event_listener_options(
            event,
            function.unchecked_ref(),
            &opts,
        );
        Self {
            target: target.clone(),
            event: event.to_string(),
            function,
            capture: false,
            _closure: Box::new(closure),
        }
    }

    fn new_capture<T: JsCast + FromWasmAbi + 'static>(
        target: &EventTarget,
        event: &str,
        f: impl FnMut(T) + 'static,
    ) -> Self {
        let closure = Closure::<dyn FnMut(T)>::new(f);
        let function: JsValue = closure.as_ref().clone();
        let opts = web_sys::AddEventListenerOptions::new();
        opts.set_capture(true);
        let _ = target.add_event_listener_with_callback_and_add_event_listener_options(
            event,
            function.unchecked_ref(),
            &opts,
        );
        Self {
            target: target.clone(),
            event: event.to_string(),
            function,
            capture: true,
            _closure: Box::new(closure),
        }
    }
}

impl Drop for ListenerGuard {
    fn drop(&mut self) {
        if self.capture {
            let _ = self.target.remove_event_listener_with_callback_and_bool(
                &self.event,
                self.function.unchecked_ref(),
                true,
            );
        } else {
            let _ = self
                .target
                .remove_event_listener_with_callback(&self.event, self.function.unchecked_ref());
        }
    }
}

/// Набор слушателей с общим жизненным циклом: слушатели уровня приложения
/// или слушатели, привязанные к перерисовке конкретного блока UI.
#[derive(Default)]
pub struct ListenerSet(Vec<ListenerGuard>);

impl ListenerSet {
    pub fn push<T: JsCast + FromWasmAbi + 'static>(
        &mut self,
        target: &EventTarget,
        event: &str,
        f: impl FnMut(T) + 'static,
    ) {
        self.0.push(ListenerGuard::new(target, event, f));
    }

    pub fn push_non_passive<T: JsCast + FromWasmAbi + 'static>(
        &mut self,
        target: &EventTarget,
        event: &str,
        f: impl FnMut(T) + 'static,
    ) {
        self.0
            .push(ListenerGuard::new_non_passive(target, event, f));
    }

    pub fn push_capture<T: JsCast + FromWasmAbi + 'static>(
        &mut self,
        target: &EventTarget,
        event: &str,
        f: impl FnMut(T) + 'static,
    ) {
        self.0.push(ListenerGuard::new_capture(target, event, f));
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

pub fn set_hidden(el: &HtmlElement, hidden: bool) {
    if hidden {
        let _ = el.set_attribute("hidden", "");
    } else {
        let _ = el.remove_attribute("hidden");
    }
}

pub fn set_class(el: &HtmlElement, class: &str, on: bool) {
    let _ = el.class_list().toggle_with_force(class, on);
}

pub fn set_pressed(el: &HtmlElement, on: bool) {
    let _ = el.set_attribute("aria-pressed", if on { "true" } else { "false" });
    set_class(el, "active", on);
}

pub fn set_disabled(el: &HtmlElement, disabled: bool) {
    if disabled {
        let _ = el.set_attribute("disabled", "");
    } else {
        let _ = el.remove_attribute("disabled");
    }
}

/// Один запланированный setTimeout. При замене или сбросе отменяет
/// таймер и освобождает замыкание — замыкание не удерживает
/// `Rc<RefCell<ReaderApp>>` после отключения элемента.
/// Внутри самого коллбэка поле с TimeoutGuard очищать нельзя —
/// замыкание не должно дропать само себя.
pub struct TimeoutGuard {
    id: i32,
    _closure: Closure<dyn FnMut()>,
}

impl TimeoutGuard {
    pub fn new(delay_ms: i32, f: impl FnMut() + 'static) -> Option<Self> {
        let closure = Closure::<dyn FnMut()>::new(f);
        let id = window()
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                closure.as_ref().unchecked_ref(),
                delay_ms,
            )
            .ok()?;
        Some(Self {
            id,
            _closure: closure,
        })
    }
}

impl Drop for TimeoutGuard {
    fn drop(&mut self) {
        window().clear_timeout_with_handle(self.id);
    }
}

pub fn target_inside(target: Option<&EventTarget>, selector: &str) -> bool {
    target
        .and_then(|t| t.dyn_ref::<Element>())
        .and_then(|e| e.closest(selector).ok().flatten())
        .is_some()
}
