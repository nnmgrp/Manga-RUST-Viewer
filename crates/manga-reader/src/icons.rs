pub fn icon(name: &str) -> &'static str {
    match name {
        "feed" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><rect x="7" y="3" width="10" height="5" rx="1.4"/><rect x="7" y="10" width="10" height="5" rx="1.4"/><rect x="7" y="17" width="10" height="4" rx="1.4"/></svg>"#
        }
        "single" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><rect x="6" y="3" width="12" height="18" rx="2.2"/><path d="M9.5 8h5M9.5 12h5"/></svg>"#
        }
        "double" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M3 5.6c3-1 6-.7 9 1.5 3-2.2 6-2.5 9-1.5v12.8c-3-1-6-.7-9 1.5-3-2.2-6-2.5-9-1.5z"/><path d="M12 7.1v12.8"/></svg>"#
        }
        "sun" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2.5v2.2M12 19.3v2.2M4.5 12H2.3M21.7 12h-2.2M5.6 5.6 4 4M20 20l-1.6-1.6M18.4 5.6 20 4M4 20l1.6-1.6"/></svg>"#
        }
        "moon" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M20.5 14.3A8.6 8.6 0 0 1 9.7 3.5 8.7 8.7 0 1 0 20.5 14.3z"/></svg>"#
        }
        "monitor" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="4" width="18" height="12.5" rx="2"/><path d="M8.5 20.5h7M12 16.5v4"/></svg>"#
        }
        "settings" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2.2"/><circle cx="9" cy="17" r="2.2"/></svg>"#
        }
        "gear" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="3.1"/><path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1 1.55V21a2 2 0 1 1-4 0v-.09a1.7 1.7 0 0 0-1.11-1.55 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.7 1.7 0 0 0 .34-1.87 1.7 1.7 0 0 0-1.55-1H3a2 2 0 1 1 0-4h.09a1.7 1.7 0 0 0 1.55-1.11 1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.7 1.7 0 0 0 1.87.34h.08a1.7 1.7 0 0 0 1-1.55V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1 1.55 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.7 1.7 0 0 0-.34 1.87v.08a1.7 1.7 0 0 0 1.55 1H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.55 1z"/></svg>"#
        }
        "message" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M21 11.5a8.4 8.4 0 0 1-8.5 8.3H8l-5 2 1.4-4.2A8.2 8.2 0 0 1 3.5 12 8.4 8.4 0 0 1 12 3.5a8.4 8.4 0 0 1 9 8z"/></svg>"#
        }
        "x" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18"/></svg>"#
        }
        "chapters" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M4 6h.01M4 12h.01M4 18h.01M8.5 6H20M8.5 12H20M8.5 18H20"/></svg>"#
        }
        "chevron-left" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M14.5 5.5 8 12l6.5 6.5"/></svg>"#
        }
        "chevron-right" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M9.5 5.5 16 12l-6.5 6.5"/></svg>"#
        }
        "arrow-right" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14M13 6l6 6-6 6"/></svg>"#
        }
        "heart" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1.1-1.1a5.5 5.5 0 0 0-7.8 7.8l1.1 1.1L12 21l7.8-7.5 1.1-1.1a5.5 5.5 0 0 0-.1-7.8z"/></svg>"#
        }
        "reply" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M9.5 14.5 4 9l5.5-5.5"/><path d="M4.5 9.5H13a7 7 0 0 1 7 7v3"/></svg>"#
        }
        "home" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M3 10.7 12 3l9 7.7"/><path d="M5.2 9.3V21h13.6V9.3"/><path d="M9.8 21v-6h4.4v6"/></svg>"#
        }
        "check" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M4.5 12.5 9.5 17.5 19.5 6.5"/></svg>"#
        }
        "comment" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M4 5.5h16v11H9l-5 3.5z"/></svg>"#
        }
        "send" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M20.5 3.5 3.5 10.8l6.8 2.9 2.9 6.8z"/><path d="M10.3 13.7 20.5 3.5"/></svg>"#
        }
        "more" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="5.5" r="1.5" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.5" fill="currentColor" stroke="none"/><circle cx="12" cy="18.5" r="1.5" fill="currentColor" stroke="none"/></svg>"#
        }
        "maximize" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M4 9V5a1 1 0 0 1 1-1h4M20 9V5a1 1 0 0 0-1-1h-4M4 15v4a1 1 0 0 0 1 1h4M20 15v4a1 1 0 0 1-1 1h-4"/></svg>"#
        }
        "minimize" => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 4v4a1 1 0 0 1-1 1H4M15 4v4a1 1 0 0 0 1 1h4M9 20v-4a1 1 0 0 0-1-1H4M15 20v-4a1 1 0 0 1 1-1h4"/></svg>"#
        }
        _ => {
            r#"<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="8"/></svg>"#
        }
    }
}
