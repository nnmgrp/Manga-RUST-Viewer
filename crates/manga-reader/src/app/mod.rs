mod chapters;
mod comments;
mod end_page;
mod feed;
mod nav;
mod render;

use comments::post_comment_api;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{
    EventTarget, HtmlElement, HtmlImageElement, KeyboardEvent, PointerEvent, Response, ShadowRoot,
    UrlSearchParams,
};

const CHROME_REVEAL_PX: f64 = 68.0;
const CHROME_KEEP_PX: f64 = 96.0;
pub(crate) const CHROME_HIDE_DELAY_MS: i32 = 750;

use crate::dom::{self, div, document, img, qs, set_hidden, set_text, target_inside, ListenerSet};
use crate::icons;
use crate::manifest::{
    absolutize, manifest_to_absolute, AuthConfig, ChapterEntry, ChaptersIndex, Comment,
    CommentsApiMutation, CommentsApiPage, CommentsData, Manifest, Page,
};
use crate::settings::{self, StoredSettings};

// Реестр живых экземпляров читалки: ключ — элемент <manga-reader>,
// значение — слабая ссылка на приложение. Нужен для JS API
// (set_manifest_data), чтобы найти приложение по элементу.
// JsValue не реализует Hash, поэтому — Vec с линейным поиском:
// экземпляров читалки на странице единицы.
thread_local! {
    static APPS: RefCell<Vec<(JsValue, Weak<RefCell<ReaderApp>>)>> =
        RefCell::new(Vec::new());
}

/// Источник данных главы: URL манифеста или объект, переданный из JS
/// через set_manifest_data.
#[derive(Clone)]
enum ManifestSource {
    Url(String),
    Inline(Manifest),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Single,
    Feed,
    Double,
}

impl Mode {
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "single" | "page" => Some(Self::Single),
            "feed" | "strip" | "webtoon" | "scroll" => Some(Self::Feed),
            "double" | "spread" => Some(Self::Double),
            _ => None,
        }
    }

    fn css(self) -> &'static str {
        match self {
            Self::Single => "mode-single",
            Self::Feed => "mode-feed",
            Self::Double => "mode-double",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fit {
    Original,
    Width,
    Height,
}

impl Fit {
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "original" | "1:1" | "1-1" | "native" => Some(Self::Original),
            "width" | "fit-width" | "fit_width" | "by-width" => Some(Self::Width),
            "height" | "fit-height" | "fit_height" | "screen" => Some(Self::Height),
            _ => None,
        }
    }

    fn css(self) -> &'static str {
        match self {
            Self::Original => "fit-original",
            Self::Width => "fit-width",
            Self::Height => "fit-height",
        }
    }

    fn stored(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Width => "width",
            Self::Height => "height",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Auto,
    Light,
    Sepia,
    Dark,
    Amoled,
}

impl Theme {
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "system" => Some(Self::Auto),
            "light" | "white" => Some(Self::Light),
            "sepia" | "warm" | "paper" => Some(Self::Sepia),
            "dark" | "black" => Some(Self::Dark),
            "amoled" | "oled" | "pitch" => Some(Self::Amoled),
            _ => None,
        }
    }

    fn css(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Sepia => "sepia",
            Self::Dark => "dark",
            Self::Amoled => "amoled",
        }
    }

    fn stored(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Sepia => "sepia",
            Self::Dark => "dark",
            Self::Amoled => "amoled",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FeedWidth {
    Narrow,
    Standard,
    Full,
}

impl FeedWidth {
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "narrow" | "720" | "720px" => Some(Self::Narrow),
            "standard" | "960" | "960px" => Some(Self::Standard),
            "full" | "100%" | "100" => Some(Self::Full),
            _ => None,
        }
    }

    fn css(self) -> &'static str {
        match self {
            Self::Narrow => "720px",
            Self::Standard => "960px",
            Self::Full => "100%",
        }
    }

    fn stored(self) -> &'static str {
        match self {
            Self::Narrow => "narrow",
            Self::Standard => "standard",
            Self::Full => "full",
        }
    }
}

/// Пресеты фона сцены: (id, подпись, CSS-градиент).
const STAGE_PRESETS: &[(&str, &str, &str)] = &[
    (
        "midnight",
        "Полночь",
        "linear-gradient(160deg, #0b1026 0%, #16204a 55%, #0a0d18 100%)",
    ),
    (
        "ocean",
        "Океан",
        "linear-gradient(160deg, #0a2233 0%, #123b52 55%, #071723 100%)",
    ),
    (
        "forest",
        "Лес",
        "linear-gradient(160deg, #0e2318 0%, #1c3a29 55%, #0a1610 100%)",
    ),
    (
        "plum",
        "Слива",
        "linear-gradient(160deg, #24102e 0%, #3a1a4a 55%, #160a1d 100%)",
    ),
    (
        "amber",
        "Янтарь",
        "linear-gradient(160deg, #2a1a0a 0%, #473014 55%, #1a1006 100%)",
    ),
    (
        "slate",
        "Сланец",
        "linear-gradient(160deg, #1a1e26 0%, #2b323f 55%, #12151c 100%)",
    ),
    (
        "graphite",
        "Графит",
        "linear-gradient(160deg, #15161a 0%, #26282e 55%, #0d0e11 100%)",
    ),
    (
        "crimson",
        "Багрянец",
        "linear-gradient(160deg, #2a0d14 0%, #4a1622 55%, #18080d 100%)",
    ),
];

fn stage_preset_gradient(id: &str) -> Option<&'static str> {
    STAGE_PRESETS
        .iter()
        .find(|(preset_id, _, _)| *preset_id == id)
        .map(|(_, _, gradient)| *gradient)
}

/// Строгий разбор цвета: только 6-значный hex `#RRGGBB` (регистр любой).
/// Возвращает нормализованное значение в нижнем регистре — никакого
/// произвольного CSS из пользовательского ввода.
fn parse_hex_color(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.len() != 7 || !trimmed.starts_with('#') {
        return None;
    }
    if !trimmed[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(trimmed.to_ascii_lowercase())
}

/// Нормализация `stageBg` из настроек: `preset:<id>` (только известные id)
/// или цвет `#rrggbb`.
fn normalize_stage_bg(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if let Some(id) = trimmed.strip_prefix("preset:") {
        return stage_preset_gradient(id).map(|_| format!("preset:{id}"));
    }
    parse_hex_color(trimmed)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    Rtl,
    Ltr,
}

impl Direction {
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "rtl" | "right-to-left" | "jp" | "manga" => Some(Self::Rtl),
            "ltr" | "left-to-right" => Some(Self::Ltr),
            _ => None,
        }
    }

    pub(crate) fn stored(self) -> &'static str {
        match self {
            Self::Rtl => "rtl",
            Self::Ltr => "ltr",
        }
    }

    pub(crate) fn label_short(self) -> &'static str {
        match self {
            Self::Rtl => "RTL",
            Self::Ltr => "LTR",
        }
    }

    pub(crate) fn label_long(self) -> &'static str {
        match self {
            Self::Rtl => "справа налево (RTL)",
            Self::Ltr => "слева направо (LTR)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChromeMode {
    Auto,
    Pinned,
}

impl ChromeMode {
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "autohide" | "hide" => Some(Self::Auto),
            "pinned" | "fixed" | "always" | "show" => Some(Self::Pinned),
            _ => None,
        }
    }

    pub(crate) fn stored(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Pinned => "pinned",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProgressPos {
    Bottom,
    Top,
}

impl ProgressPos {
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "bottom" => Some(Self::Bottom),
            "top" => Some(Self::Top),
            _ => None,
        }
    }

    pub(crate) fn stored(self) -> &'static str {
        match self {
            Self::Bottom => "bottom",
            Self::Top => "top",
        }
    }

    fn css(self) -> &'static str {
        match self {
            Self::Bottom => "progress-bottom",
            Self::Top => "progress-top",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CommentsLayout {
    Auto,
    Pinned,
    Floating,
    Bottom,
}

impl CommentsLayout {
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "pinned" | "side" | "right" => Some(Self::Pinned),
            "floating" | "float" | "overlay" => Some(Self::Floating),
            "bottom" | "sheet" => Some(Self::Bottom),
            _ => None,
        }
    }

    fn css(self) -> &'static str {
        match self {
            Self::Auto => "layout-auto",
            Self::Pinned => "layout-pinned",
            Self::Floating => "layout-floating",
            Self::Bottom => "layout-bottom",
        }
    }

    fn stored(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Pinned => "pinned",
            Self::Floating => "floating",
            Self::Bottom => "bottom",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CommentsTab {
    Page,
    Chapter,
}

impl CommentsTab {
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "page" | "pages" => Some(Self::Page),
            "chapter" | "all" => Some(Self::Chapter),
            _ => None,
        }
    }

    fn stored(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Chapter => "chapter",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CommentsCredentials {
    SameOrigin,
    Include,
    Omit,
}

impl CommentsCredentials {
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "same-origin" | "same_origin" => Some(Self::SameOrigin),
            "include" => Some(Self::Include),
            "omit" => Some(Self::Omit),
            _ => None,
        }
    }

    pub(crate) fn to_web_sys(self) -> web_sys::RequestCredentials {
        match self {
            Self::SameOrigin => web_sys::RequestCredentials::SameOrigin,
            Self::Include => web_sys::RequestCredentials::Include,
            Self::Omit => web_sys::RequestCredentials::Omit,
        }
    }
}

fn normalize_header_name(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    Some(trimmed.to_string())
}

#[derive(Clone, Debug)]
pub struct Spread {
    pub pages: Vec<usize>,
}

pub struct FeedPage {
    pub wrapper: HtmlElement,
    pub img: HtmlImageElement,
    pub src_set: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchAxisLock {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy)]
pub struct TouchState {
    pub id: i32,
    pub x: f64,
    pub y: f64,
    pub time: f64,
    pub mode: Mode,
    pub axis_lock: Option<TouchAxisLock>,
}

pub struct PtrStart {
    pub id: i32,
    pub x: f64,
    pub y: f64,
    pub time: f64,
    pub mode: Mode,
}

pub struct SheetDrag {
    pub id: i32,
    pub start_x: f64,
    pub start_y: f64,
    pub dy: f64,
    pub from_head: bool,
    pub active: bool,
}

#[derive(Clone, Copy)]
pub struct FlowScrollState {
    pub scroll: f64,
    pub comments_offset: f64,
    pub reading_comments: bool,
    pub near_top: bool,
}

pub struct DomRefs {
    pub app: HtmlElement,
    pub top: HtmlElement,
    pub main: HtmlElement,
    pub comments_panel: HtmlElement,
    pub chapters_toggle: HtmlElement,
    pub chapters_toggle_icon: HtmlElement,
    pub chapter_capsule: HtmlElement,
    pub chapter_capsule_label: HtmlElement,
    pub ch_nav_prev: HtmlElement,
    pub ch_nav_next: HtmlElement,
    pub chapters_sheet: HtmlElement,
    pub chapters_scrim: HtmlElement,
    pub chapters_list: HtmlElement,
    pub chapters_close: HtmlElement,
    pub series: HtmlElement,
    pub chapter_title: HtmlElement,
    pub progress_fill: HtmlElement,
    pub mode_seg: HtmlElement,
    pub mode_btns: Vec<(Mode, HtmlElement)>,
    pub fit_btns: Vec<(Fit, HtmlElement)>,
    pub comments_toggle: HtmlElement,
    pub comments_badge: HtmlElement,
    pub fullscreen_btn: HtmlElement,
    pub settings_toggle: HtmlElement,
    pub settings_wrap: HtmlElement,
    pub settings_pop: HtmlElement,
    pub settings_main: HtmlElement,
    pub settings_appearance: HtmlElement,
    pub sp_appearance_btn: HtmlElement,
    pub sp_back_btn: HtmlElement,
    pub stage_color: web_sys::HtmlInputElement,
    pub stage_hex: web_sys::HtmlInputElement,
    pub stage_alpha: web_sys::HtmlInputElement,
    pub stage_alpha_val: HtmlElement,
    pub stage_presets: HtmlElement,
    pub brightness: web_sys::HtmlInputElement,
    pub brightness_val: HtmlElement,
    pub sepia: web_sys::HtmlInputElement,
    pub sepia_val: HtmlElement,
    pub reset_appearance_btn: HtmlElement,
    pub feed_width_section: HtmlElement,
    pub feed_width_opts: Vec<(FeedWidth, HtmlElement)>,
    pub cover_alone_section: HtmlElement,
    pub cover_alone_opts: Vec<(bool, HtmlElement)>,
    pub auto_tablet_spread_section: HtmlElement,
    pub auto_tablet_spread_opts: Vec<(bool, HtmlElement)>,
    pub progress_opts: Vec<(ProgressPos, HtmlElement)>,
    pub theme_opts: Vec<(Theme, HtmlElement)>,
    pub chrome_opts: Vec<(ChromeMode, HtmlElement)>,
    pub layout_opts: Vec<(CommentsLayout, HtmlElement)>,
    pub dir_opts: Vec<(Direction, HtmlElement)>,
    pub dir_hint: HtmlElement,
    pub page_jump_wrap: HtmlElement,
    pub page_jump: HtmlElement,
    pub page_jump_face: HtmlElement,
    pub page_jump_pop: HtmlElement,
    pub page_jump_input: web_sys::HtmlInputElement,
    pub page_jump_total: HtmlElement,
    pub page_jump_go: HtmlElement,
    pub page_jump_range: web_sys::HtmlInputElement,
    pub page_jump_grid: HtmlElement,
    pub single_view: HtmlElement,
    pub single_layers: Vec<HtmlElement>,
    pub single_viewports: Vec<HtmlElement>,
    pub single_imgs: Vec<HtmlImageElement>,
    pub horiz_progress: HtmlElement,
    pub horiz_scroll: HtmlElement,
    pub nav_lefts: Vec<HtmlElement>,
    pub nav_rights: Vec<HtmlElement>,
    pub feed_scroll: HtmlElement,
    pub feed_track: HtmlElement,
    pub feed_end: HtmlElement,
    pub double_view: HtmlElement,
    pub spread_layers: Vec<HtmlElement>,
    pub chapter_end: HtmlElement,
    pub loading_overlay: HtmlElement,
    pub error_overlay: HtmlElement,
    pub error_text: HtmlElement,
    pub retry_btn: HtmlElement,
    pub toast: HtmlElement,
    pub cp_total: HtmlElement,
    pub cp_close: HtmlElement,
    pub cp_tabs_wrap: HtmlElement,
    pub cp_tabs: Vec<(CommentsTab, HtmlElement)>,
    pub cp_context: HtmlElement,
    pub cp_pending: HtmlElement,
    pub cp_pending_num: HtmlElement,
    pub cp_scroll: HtmlElement,
    pub cp_list: HtmlElement,
    pub cp_compose: HtmlElement,
    pub cp_input: web_sys::HtmlTextAreaElement,
    pub cp_send: HtmlElement,
}

pub struct ReaderApp {
    pub host: HtmlElement,
    pub root: HtmlElement,
    pub shadow: ShadowRoot,
    pub dom: DomRefs,
    pub standalone: bool,
    pub manifest_url: String,
    pub manifest: Option<Manifest>,
    pub chapters: Vec<ChapterEntry>,
    pub chapters_loading: bool,
    pub chapters_loaded: bool,
    pub chapters_error: Option<String>,
    pub chapters_open: bool,
    pub chapters_finished: bool,
    pub forum_url_template: Option<String>,
    pub forum_base_url: Option<String>,
    pub forum_enabled: Option<bool>,
    pub hide_forum: Option<bool>,
    #[allow(dead_code)]
    pub auth_config: Option<AuthConfig>,
    pub load_token: u32,
    pub comments: CommentsData,
    pub comments_enabled: bool,
    pub comments_loading: bool,
    pub comments_loaded: bool,
    pub comments_error: Option<String>,
    pub comments_url: Option<String>,
    /// URL API комментариев (вариант 3), приоритетнее comments_url.
    pub comments_api: Option<String>,
    /// Bearer-токен для API комментариев (передаётся атрибутом comments-token
    /// или в манифесте; читалка не знает паролей).
    pub comments_token: Option<String>,
    /// Политика credentials для fetch к commentsApi (по умолчанию same-origin).
    pub comments_credentials: CommentsCredentials,
    /// CSRF-токен хоста для POST/PUT/DELETE (опционально, для cookie-сессий).
    pub comments_csrf: Option<String>,
    /// Имя CSRF-заголовка (по умолчанию `X-CSRF-Token`, для Django можно `X-CSRFToken`).
    pub comments_csrf_header: String,
    /// author_id текущего пользователя из сессии хоста (для «мой комментарий»).
    pub my_author_id: Option<String>,
    /// Идёт ли сейчас отправка (защита от двойного POST).
    pub comments_sending: bool,
    /// Курсор следующей страницы комментариев API (`data.nextCursor`).
    pub comments_next_cursor: Option<String>,
    /// Поддержка страниц сервером (`supportsPages`), по умолчанию false.
    pub comments_supports_pages: bool,
    /// Число комментариев по страницам (1-based) из `pageCounts`.
    pub comments_page_counts: HashMap<usize, usize>,
    /// Число комментариев к главе из `chapterCount`.
    pub comments_chapter_count: Option<usize>,
    /// Загруженный скоуп: None — ничего, Some(None) — глава, Some(Some(n)) — страница n.
    pub comments_loaded_scope: Option<Option<usize>>,
    /// Таймер отложенной догрузки комментариев страницы при листании.
    pub comments_debounce_timer: Option<dom::TimeoutGuard>,
    /// Идёт ли дозагрузка следующей страницы комментариев.
    pub comments_loading_more: bool,
    /// id комментариев, для которых лайк сейчас выполняется
    /// (защита от двойного клика).
    pub comments_liking: HashSet<String>,
    /// URL API комментариев, переданный именно хостом (атрибут/query).
    /// Сохраняется при reload() и переключении глав.
    pub host_comments_api: Option<String>,
    /// Токен запроса комментариев: инвалидирует устаревшие ответы
    /// при смене токена/главы.
    pub comments_req_token: u32,
    /// Право модерации из ответа API (`data.canModerate`).
    pub can_moderate: bool,
    /// ID комментария, у которого сейчас открыто меню «⋮».
    pub open_comment_menu: Option<String>,
    /// Двухшаговое подтверждение деструктивного действия внутри меню «⋮»:
    /// `(comment_id, "delete" | "hide")`.
    pub confirm_comment_action: Option<(String, &'static str)>,
    /// Управляемые таймеры вместо Closure::forget().
    pub spread_timer: Option<dom::TimeoutGuard>,
    pub single_timer: Option<dom::TimeoutGuard>,
    pub sheet_timer: Option<dom::TimeoutGuard>,
    pub chrome_timer: Option<dom::TimeoutGuard>,
    pub input_focus_timer: Option<dom::TimeoutGuard>,
    pub page_urls: Vec<String>,
    pub spreads: Vec<Spread>,
    pub spread_index: usize,
    pub double_entry_page: usize,
    pub spread_active: usize,
    pub spread_busy: bool,
    pub spread_anim_token: u32,
    pub spread_animating: bool,
    pub last_spread_nav_ms: f64,
    pub spread_pending_target: usize,
    pub spread_pending_delta: i32,
    pub spread_pending_incoming: usize,
    pub single_active: usize,
    pub single_busy: bool,
    pub single_anim_token: u32,
    pub single_animating: bool,
    pub last_single_nav_ms: f64,
    pub single_pending_target: usize,
    pub single_pending_delta: i32,
    pub single_pending_incoming: usize,
    /// Слушатели уровня приложения: живут до detach_listeners().
    pub listeners: ListenerSet,
    /// Слушатели, привязанные к перерисовке конкретных блоков UI.
    pub comments_listeners: ListenerSet,
    pub chapters_listeners: ListenerSet,
    pub feed_listeners: ListenerSet,
    pub spread_listeners: ListenerSet,
    pub single_listeners: ListenerSet,
    pub end_listeners: ListenerSet,
    /// Манифест, переданный из JS через set_manifest_data (без URL).
    pub inline_manifest: Option<Manifest>,
    /// Последнее значение, отправленное в mrv-page-change (для дедупликации).
    pub emitted_page: Option<u32>,
    pub mode: Mode,
    pub fit: Fit,
    pub theme: Theme,
    pub direction: Direction,
    pub comments_layout: CommentsLayout,
    pub comments_tab: CommentsTab,
    pub comments_open: bool,
    pub double_paused_for_comments: bool,
    pub comments_thread_page: usize,
    pub pending_page: Option<usize>,
    pub comments_page_tab_hidden: bool,
    pub comments_scroll_mem: HashMap<usize, i32>,
    pub chapter_scroll: i32,
    pub likes: HashSet<String>,
    pub current_page: usize,
    pub loading: bool,
    pub error: Option<String>,
    pub settings_open: bool,
    pub end_screen: bool,
    pub chrome_mode: ChromeMode,
    pub progress_pos: ProgressPos,
    pub chrome_pointer_in_zone: bool,
    pub last_pointer_touch: bool,
    pub chrome_hidden: bool,
    pub chrome_revealed_at_ms: f64,
    pub chrome_token: u32,
    pub page_jump_open: bool,
    pub settings_appearance: bool,
    pub stage_bg: Option<String>,
    pub stage_bg_alpha: u8,
    pub page_brightness: u8,
    pub page_sepia: u8,
    pub feed_width: FeedWidth,
    pub cover_alone: bool,
    pub auto_tablet_spread: bool,
    pub feed_pages: Vec<FeedPage>,
    pub feed_current: usize,
    pub feed_raf_pending: bool,
    pub feed_last_scroll_y: i32,
    pub feed_scroll_accum: i32,
    pub preload_imgs: HashMap<usize, HtmlImageElement>,
    pub ptr_start: Option<PtrStart>,
    /// Во время жеста появился второй палец (пинч/мультитач): жест отменён
    /// до отпускания основного указателя.
    pub ptr_multi: bool,
    pub touch_state: Option<TouchState>,
    pub touch_multi: bool,
    pub last_touch_start_ms: f64,
    pub zoom_scale: f64,
    pub zoom_tx: f64,
    pub zoom_ty: f64,
    pub pinch_start_dist: f64,
    pub pinch_start_scale: f64,
    pub pinch_start_tx: f64,
    pub pinch_start_ty: f64,
    pub pinch_start_mid_x: f64,
    pub pinch_start_mid_y: f64,
    pub pan_active: bool,
    pub pan_last_x: f64,
    pub pan_last_y: f64,
    pub pinch_cooldown_until_ms: f64,
    pub sheet_drag: Option<SheetDrag>,
    pub sheet_token: u32,
    pub slider_dragging: bool,
    pub explicit_mode: Option<Mode>,
    pub explicit_direction: Option<Direction>,
    /// Ручные переопределения направления чтения по ключу серии.
    pub series_directions: HashMap<String, Direction>,
    /// Ключ серии текущей главы (seriesId → series → chaptersUrl).
    pub current_series_key: Option<String>,
    /// Направление, указанное автором/манифестом главы (`readingDirection`).
    pub recommended_direction: Option<Direction>,
    /// Показывали ли уже напоминание при входе в Double с неавторским направлением.
    pub double_dir_warned: bool,
    pub self_ref: Weak<RefCell<ReaderApp>>,
}

impl ReaderApp {
    pub fn create(host: HtmlElement, root: HtmlElement, shadow: ShadowRoot) -> Rc<RefCell<Self>> {
        let standalone = host.has_attribute("standalone");
        let params = if standalone {
            parse_query_params()
        } else {
            HashMap::new()
        };
        let get = |name: &str| -> Option<String> {
            params
                .get(name)
                .cloned()
                .or_else(|| host.get_attribute(name))
        };
        let stored = settings::load();
        let series_directions = stored
            .series_directions
            .iter()
            .filter_map(|(k, v)| {
                let key = k.trim();
                (!key.is_empty())
                    .then(|| Direction::parse(v).map(|dir| (key.to_string(), dir)))
                    .flatten()
            })
            .collect();

        let theme = get("theme")
            .as_deref()
            .and_then(Theme::parse)
            .or_else(|| stored.theme.as_deref().and_then(Theme::parse))
            .unwrap_or(Theme::Light);
        let fit = get("fit")
            .as_deref()
            .and_then(Fit::parse)
            .or_else(|| stored.fit.as_deref().and_then(Fit::parse))
            .unwrap_or(Fit::Height);
        let comments_layout = get("comments-layout")
            .as_deref()
            .and_then(CommentsLayout::parse)
            .or_else(|| {
                stored
                    .comments_layout
                    .as_deref()
                    .and_then(CommentsLayout::parse)
            })
            .unwrap_or(CommentsLayout::Auto);
        let comments_tab = get("comments-tab")
            .as_deref()
            .and_then(CommentsTab::parse)
            .or_else(|| stored.comments_tab.as_deref().and_then(CommentsTab::parse))
            .unwrap_or(CommentsTab::Page);
        let chrome_mode = get("chrome")
            .as_deref()
            .and_then(ChromeMode::parse)
            .or_else(|| stored.chrome.as_deref().and_then(ChromeMode::parse))
            .unwrap_or(ChromeMode::Auto);
        let progress_pos = get("progress")
            .as_deref()
            .and_then(ProgressPos::parse)
            .or_else(|| stored.progress.as_deref().and_then(ProgressPos::parse))
            .unwrap_or(ProgressPos::Bottom);
        let stage_bg = stored.stage_bg.as_deref().and_then(normalize_stage_bg);
        let stage_bg_alpha = stored.stage_bg_alpha.unwrap_or(100).min(100);
        let page_brightness = stored.page_brightness.unwrap_or(100).clamp(60, 100);
        let page_sepia = stored.page_sepia.unwrap_or(0).clamp(0, 60);
        let feed_width = stored
            .feed_width
            .as_deref()
            .and_then(FeedWidth::parse)
            .unwrap_or(FeedWidth::Standard);
        let auto_tablet_spread = stored.auto_tablet_spread.unwrap_or(true);
        let explicit_mode = get("mode").as_deref().and_then(Mode::parse);
        let explicit_direction = get("direction").as_deref().and_then(Direction::parse);
        let explicit_comments_open =
            get("comments").and_then(|value| match value.trim().to_ascii_lowercase().as_str() {
                "open" | "1" | "true" | "on" => Some(true),
                "closed" | "0" | "false" | "off" => Some(false),
                _ => None,
            });
        let initial_width = viewport_width_hint(&host);
        let comments_open = match explicit_comments_open {
            Some(explicit) => explicit,
            None if initial_width < 720 => false,
            None => stored.comments_open.unwrap_or(initial_width >= 1080),
        };
        let comments_enabled = !matches!(
            get("comments").as_deref().map(str::trim),
            Some("off" | "0" | "false" | "no")
        );
        let host_comments_api = host
            .get_attribute("comments-api")
            .as_deref()
            .and_then(normalize_opt_attr)
            .and_then(|value| safe_url_strict(&value));
        let comments_token = host
            .get_attribute("comments-token")
            .as_deref()
            .and_then(normalize_opt_attr);
        let comments_credentials = host
            .get_attribute("comments-credentials")
            .as_deref()
            .and_then(CommentsCredentials::parse)
            .unwrap_or(CommentsCredentials::SameOrigin);
        let comments_csrf = host
            .get_attribute("comments-csrf")
            .as_deref()
            .and_then(normalize_opt_attr);
        let comments_csrf_header = host
            .get_attribute("comments-csrf-header")
            .as_deref()
            .and_then(normalize_header_name)
            .unwrap_or_else(|| "X-CSRF-Token".to_string());
        let my_author_id = host
            .get_attribute("comments-me")
            .as_deref()
            .and_then(normalize_opt_attr);

        let manifest_raw = get("manifest").unwrap_or_else(|| {
            if standalone {
                "/demo/chapters/manga/manifest.json".to_string()
            } else {
                String::new()
            }
        });
        let manifest_url = if manifest_raw.is_empty() {
            String::new()
        } else {
            manifest_to_absolute(&manifest_raw)
        };

        let home_url = host.get_attribute("home-url");
        let dom_refs = build_dom(&root, home_url.as_deref());

        let app = Rc::new(RefCell::new(ReaderApp {
            host,
            root,
            shadow,
            dom: dom_refs,
            standalone,
            manifest_url,
            manifest: None,
            chapters: Vec::new(),
            chapters_loading: false,
            chapters_loaded: true,
            chapters_error: None,
            chapters_open: false,
            chapters_finished: false,
            forum_url_template: None,
            forum_base_url: None,
            forum_enabled: None,
            hide_forum: None,
            auth_config: None,
            load_token: 0,
            comments: CommentsData::default(),
            comments_enabled,
            comments_loading: false,
            comments_loaded: false,
            comments_error: None,
            comments_url: None,
            comments_api: host_comments_api.clone(),
            comments_token,
            comments_credentials,
            comments_csrf,
            comments_csrf_header,
            my_author_id,
            comments_sending: false,
            comments_next_cursor: None,
            comments_supports_pages: false,
            comments_page_counts: HashMap::new(),
            comments_chapter_count: None,
            comments_loaded_scope: None,
            comments_debounce_timer: None,
            comments_loading_more: false,
            comments_liking: HashSet::new(),
            host_comments_api,
            comments_req_token: 0,
            can_moderate: false,
            open_comment_menu: None,
            confirm_comment_action: None,
            spread_timer: None,
            single_timer: None,
            sheet_timer: None,
            chrome_timer: None,
            input_focus_timer: None,
            page_urls: Vec::new(),
            spreads: Vec::new(),
            spread_index: 0,
            double_entry_page: 0,
            spread_active: 0,
            spread_busy: false,
            spread_anim_token: 0,
            spread_animating: false,
            last_spread_nav_ms: 0.0,
            spread_pending_target: 0,
            spread_pending_delta: 0,
            spread_pending_incoming: 1,
            single_active: 0,
            single_busy: false,
            single_anim_token: 0,
            single_animating: false,
            last_single_nav_ms: 0.0,
            single_pending_target: 0,
            single_pending_delta: 0,
            single_pending_incoming: 1,
            listeners: ListenerSet::default(),
            comments_listeners: ListenerSet::default(),
            chapters_listeners: ListenerSet::default(),
            feed_listeners: ListenerSet::default(),
            spread_listeners: ListenerSet::default(),
            single_listeners: ListenerSet::default(),
            end_listeners: ListenerSet::default(),
            inline_manifest: None,
            emitted_page: None,
            mode: Mode::Single,
            fit,
            theme,
            direction: Direction::Rtl,
            comments_layout,
            comments_tab,
            comments_open,
            double_paused_for_comments: false,
            comments_thread_page: 0,
            pending_page: None,
            comments_page_tab_hidden: false,
            comments_scroll_mem: HashMap::new(),
            chapter_scroll: 0,
            likes: HashSet::new(),
            current_page: 0,
            loading: true,
            error: None,
            settings_open: false,
            end_screen: false,
            chrome_mode,
            progress_pos,
            chrome_pointer_in_zone: false,
            last_pointer_touch: false,
            chrome_hidden: false,
            chrome_revealed_at_ms: 0.0,
            chrome_token: 0,
            page_jump_open: false,
            settings_appearance: false,
            stage_bg,
            stage_bg_alpha,
            page_brightness,
            page_sepia,
            feed_width,
            cover_alone: true,
            auto_tablet_spread,
            feed_pages: Vec::new(),
            feed_current: 0,
            feed_raf_pending: false,
            feed_last_scroll_y: 0,
            feed_scroll_accum: 0,
            preload_imgs: HashMap::new(),
            ptr_start: None,
            ptr_multi: false,
            touch_state: None,
            touch_multi: false,
            last_touch_start_ms: 0.0,
            zoom_scale: 1.0,
            zoom_tx: 0.0,
            zoom_ty: 0.0,
            pinch_start_dist: 0.0,
            pinch_start_scale: 1.0,
            pinch_start_tx: 0.0,
            pinch_start_ty: 0.0,
            pinch_start_mid_x: 0.0,
            pinch_start_mid_y: 0.0,
            pan_active: false,
            pan_last_x: 0.0,
            pan_last_y: 0.0,
            pinch_cooldown_until_ms: 0.0,
            sheet_drag: None,
            sheet_token: 0,
            slider_dragging: false,
            explicit_mode,
            explicit_direction,
            series_directions,
            current_series_key: None,
            recommended_direction: None,
            double_dir_warned: false,
            self_ref: Weak::new(),
        }));

        app.borrow_mut().self_ref = Rc::downgrade(&app);
        let host_key = JsValue::from(&app.borrow().host);
        APPS.with(|registry| {
            let mut registry = registry.borrow_mut();
            // Выкидываем мёртвые записи, затем регистрируем этот элемент.
            registry.retain(|(_, weak)| weak.strong_count() > 0);
            registry.push((host_key, Rc::downgrade(&app)));
        });
        let listeners = attach_events(&app);
        {
            let mut state = app.borrow_mut();
            state.listeners = listeners;
            state.refresh_shell_classes();
            state.refresh_controls();
            state.refresh_overlays();
        }
        start_manifest_load(&app);
        app
    }

    pub fn stored_settings(&self) -> StoredSettings {
        StoredSettings {
            theme: Some(self.theme.stored().to_string()),
            fit: Some(self.fit.stored().to_string()),
            series_directions: self
                .series_directions
                .iter()
                .map(|(k, v)| (k.clone(), v.stored().to_string()))
                .collect(),
            comments_layout: Some(self.comments_layout.stored().to_string()),
            comments_open: Some(self.comments_open),
            comments_tab: Some(self.comments_tab.stored().to_string()),
            chrome: Some(self.chrome_mode.stored().to_string()),
            progress: Some(self.progress_pos.stored().to_string()),
            stage_bg: self.stage_bg.clone(),
            stage_bg_alpha: Some(self.stage_bg_alpha),
            page_brightness: Some(self.page_brightness),
            page_sepia: Some(self.page_sepia),
            feed_width: Some(self.feed_width.stored().to_string()),
            auto_tablet_spread: Some(self.auto_tablet_spread),
        }
    }

    pub fn persist(&self) {
        settings::save(&self.stored_settings());
    }

    pub fn total_pages(&self) -> usize {
        self.page_urls.len()
    }

    pub fn page_title(&self, index: usize) -> String {
        self.manifest
            .as_ref()
            .and_then(|m| m.pages.get(index))
            .and_then(|p| p.title.clone())
            .unwrap_or_else(|| format!("Страница {}", index + 1))
    }

    /// Включить манифест, переданный из JS (set_manifest_data).
    /// Главы/комментарии при этом могут остаться URL-ами (chaptersUrl/commentsUrl).
    pub fn use_inline_manifest(&mut self, manifest: Manifest) {
        self.inline_manifest = Some(manifest);
        self.manifest_url = String::new();
        self.emitted_page = None;
        self.reload();
        if let Some(rc) = self.self_ref.upgrade() {
            spawn_local(async move {
                start_manifest_load(&rc);
            });
        }
    }

    pub fn on_attribute_changed(&mut self, name: &str, new_value: Option<String>) {
        let value = new_value.unwrap_or_default();
        match name {
            "theme" => {
                if let Some(theme) = Theme::parse(&value) {
                    self.set_theme_user(theme);
                }
            }
            "mode" => {
                if let Some(mode) = Mode::parse(&value) {
                    self.explicit_mode = Some(mode);
                    if self.manifest.is_some() {
                        self.switch_mode(mode, false);
                    }
                }
            }
            "fit" => {
                if let Some(fit) = Fit::parse(&value) {
                    self.set_fit_user(fit);
                }
            }
            "direction" => {
                if let Some(dir) = Direction::parse(&value) {
                    self.explicit_direction = Some(dir);
                    self.direction = dir;
                    self.double_dir_warned = false;
                    self.refresh_shell_classes();
                    self.refresh_controls();
                }
            }
            "comments-layout" => {
                if let Some(layout) = CommentsLayout::parse(&value) {
                    self.set_comments_layout_user(layout);
                }
            }
            "comments-tab" => {
                if let Some(tab) = CommentsTab::parse(&value) {
                    self.set_comments_tab_user(tab);
                }
            }
            "chrome" => {
                if let Some(mode) = ChromeMode::parse(&value) {
                    self.set_chrome_mode_user(mode);
                }
            }
            "progress" => {
                if let Some(pos) = ProgressPos::parse(&value) {
                    self.set_progress_pos_user(pos);
                }
            }
            "comments" => {
                let trimmed = value.trim();
                let enabled = !matches!(trimmed, "off" | "0" | "false" | "no");
                let was_enabled = self.comments_enabled;
                if !enabled {
                    self.comments_open = false;
                } else {
                    match trimmed {
                        "open" | "1" | "true" | "on" => self.comments_open = true,
                        "closed" | "0" | "false" | "off" => self.comments_open = false,
                        _ => {}
                    }
                }
                self.comments_enabled = enabled;
                self.persist();
                self.refresh_shell_classes();
                self.refresh_controls();
                self.refresh_comments_ui();
                // Если включили комментарии на лету (off→open), а данные
                // загружены как «нет комментариев» — перезапустить загрузку.
                if enabled && !was_enabled && self.manifest.is_some() {
                    self.comments_loaded = false;
                    self.comments_loading = false;
                    if let Some(api) = self.comments_api.clone() {
                        if let Some(rc) = self.self_ref.upgrade() {
                            spawn_local(async move {
                                spawn_comments_load(&rc, api);
                            });
                        }
                    } else if let Some(url) = self.comments_url.clone() {
                        if let Some(rc) = self.self_ref.upgrade() {
                            let url = url.clone();
                            self.comments_req_token = self.comments_req_token.wrapping_add(1);
                            let req_load_token = self.load_token;
                            let req_comments_token = self.comments_req_token;
                            spawn_local(async move {
                                let result = fetch_text(&url).await.and_then(|text| {
                                    serde_json::from_str::<CommentsData>(&text)
                                        .map_err(|e| format!("Ошибка JSON комментариев: {e}"))
                                });
                                if let Ok(mut app) = rc.try_borrow_mut() {
                                    if app.load_token != req_load_token
                                        || app.comments_req_token != req_comments_token
                                    {
                                        return;
                                    }
                                    app.apply_comments(result);
                                }
                            });
                        }
                    } else {
                        self.apply_no_comments();
                    }
                }
            }
            "comments-api" => {
                let next = normalize_opt_attr(&value).and_then(|value| safe_url_strict(&value));
                if next != self.host_comments_api {
                    self.host_comments_api = next;
                    self.comments_api = self.host_comments_api.clone();
                    if self.manifest.is_some() && self.comments_enabled {
                        self.reload();
                        if let Some(rc) = self.self_ref.upgrade() {
                            spawn_local(async move {
                                start_manifest_load(&rc);
                            });
                        }
                    } else {
                        self.refresh_comments_ui();
                    }
                }
            }
            "comments-token" => {
                let next = normalize_opt_attr(&value);
                if next != self.comments_token {
                    self.comments_token = next;
                    self.can_moderate = false;
                    self.open_comment_menu = None;
                    self.confirm_comment_action = None;
                    self.comments_next_cursor = None;
                    self.comments_loading_more = false;
                    self.reset_comments_scope_state();
                    if self.manifest.is_some()
                        && self.comments_enabled
                        && self.comments_api.is_some()
                    {
                        if let Some(rc) = self.self_ref.upgrade() {
                            spawn_local(async move {
                                let api = rc.try_borrow().ok().and_then(|app| {
                                    if app.comments_enabled && app.manifest.is_some() {
                                        app.comments_api.clone()
                                    } else {
                                        None
                                    }
                                });
                                if let Some(api) = api {
                                    spawn_comments_load(&rc, api);
                                }
                            });
                        }
                    }
                }
            }
            "comments-me" => {
                let next = normalize_opt_attr(&value);
                if next != self.my_author_id {
                    self.my_author_id = next;
                    if self.comments_open && self.mode != Mode::Double && self.comments_loaded {
                        self.render_comments_list();
                    }
                }
            }
            "comments-credentials" => {
                let next =
                    CommentsCredentials::parse(&value).unwrap_or(CommentsCredentials::SameOrigin);
                if next != self.comments_credentials {
                    self.comments_credentials = next;
                    self.can_moderate = false;
                    self.open_comment_menu = None;
                    self.confirm_comment_action = None;
                    self.reset_comments_scope_state();
                    if self.manifest.is_some()
                        && self.comments_enabled
                        && self.comments_api.is_some()
                    {
                        if let Some(rc) = self.self_ref.upgrade() {
                            spawn_local(async move {
                                let api = rc.try_borrow().ok().and_then(|app| {
                                    if app.comments_enabled && app.manifest.is_some() {
                                        app.comments_api.clone()
                                    } else {
                                        None
                                    }
                                });
                                if let Some(api) = api {
                                    spawn_comments_load(&rc, api);
                                }
                            });
                        }
                    }
                }
            }
            "comments-csrf" => {
                self.comments_csrf = normalize_opt_attr(&value);
            }
            "comments-csrf-header" => {
                self.comments_csrf_header =
                    normalize_header_name(&value).unwrap_or_else(|| "X-CSRF-Token".to_string());
            }
            "manifest" => {
                let url = manifest_to_absolute(&value);
                if url != self.manifest_url {
                    self.manifest_url = url;
                    self.inline_manifest = None;
                    self.reload();
                    // Атрибут может быть выставлен хостом (SPA/Vue) уже после
                    // подключения элемента — после reload нужно реально
                    // запустить загрузку, иначе читалка останется на «Загрузка…».
                    if let Some(rc) = self.self_ref.upgrade() {
                        spawn_local(async move {
                            start_manifest_load(&rc);
                        });
                    }
                }
            }
            _ => {}
        }
    }

    pub fn reload(&mut self) {
        self.manifest = None;
        self.current_series_key = None;
        self.recommended_direction = None;
        self.double_dir_warned = false;
        self.chapters_open = false;
        self.comments = CommentsData::default();
        self.comments_loaded = false;
        self.comments_loading = false;
        self.comments_next_cursor = None;
        self.comments_loading_more = false;
        self.comments_error = None;
        self.comments_url = None;
        self.comments_debounce_timer = None;
        self.comments_req_token = self.comments_req_token.wrapping_add(1);
        self.comments_supports_pages = false;
        self.comments_page_counts.clear();
        self.comments_chapter_count = None;
        self.comments_loaded_scope = None;
        self.comments_api = self.host_comments_api.clone();
        self.comments_sending = false;
        self.comments_liking.clear();
        self.can_moderate = false;
        self.open_comment_menu = None;
        self.confirm_comment_action = None;
        self.spread_timer = None;
        self.chrome_timer = None;
        self.page_urls.clear();
        self.spreads.clear();
        self.feed_pages.clear();
        self.feed_track_reset();
        self.preload_imgs.clear();
        self.current_page = 0;
        self.emitted_page = None;
        self.error = None;
        self.loading = true;
        self.end_screen = false;
        set_hidden(&self.dom.series, true);
        set_text(&self.dom.series, "");
        set_text(&self.dom.chapter_title, "Загрузка…");
        set_hidden(&self.dom.chapter_capsule_label, true);
        set_text(&self.dom.chapter_capsule_label, "");
        self.reset_spread_layers();
        self.reset_single_layers();
        self.cancel_sheet_anim();
        self.refresh_shell_classes();
        self.refresh_controls();
        self.refresh_overlays();
        self.reset_comments_dom();
    }

    pub fn apply_load_error(&mut self, message: String) {
        self.loading = false;
        self.error = Some(message.clone());
        self.emit(
            "mrv-error",
            &js_object(&[("message", JsValue::from_str(&message))]),
        );
        self.refresh_overlays();
        self.refresh_controls();
    }

    pub fn feed_track_reset(&self) {
        self.dom.feed_track.set_inner_html("");
    }

    /// Полное снятие слушателей (элемент отключён от DOM). Разрывает цикл
    /// «замыкания → Rc<ReaderApp> → слушатели», иначе приложение и его DOM
    /// остаются в памяти после каждого mount/unmount.
    pub fn detach_listeners(&mut self) {
        self.spread_timer = None;
        self.single_timer = None;
        self.sheet_timer = None;
        self.chrome_timer = None;
        self.listeners.clear();
        self.comments_listeners.clear();
        self.chapters_listeners.clear();
        self.feed_listeners.clear();
        self.spread_listeners.clear();
        self.single_listeners.clear();
        self.end_listeners.clear();
        APPS.with(|registry| {
            registry
                .borrow_mut()
                .retain(|(key, _)| *key != JsValue::from(&self.host));
        });
    }

    /// Повторное подключение элемента к DOM: восстановить слушатели и UI.
    pub fn reattach(rc: &Rc<RefCell<ReaderApp>>) {
        let need_manifest_load = {
            let Ok(mut app) = rc.try_borrow_mut() else {
                return;
            };
            app.detach_listeners();
            app.self_ref = Rc::downgrade(rc);
            APPS.with(|registry| {
                let mut registry = registry.borrow_mut();
                registry.retain(|(_, weak)| weak.strong_count() > 0);
                registry.push((JsValue::from(&app.host), Rc::downgrade(rc)));
            });
            app.manifest.is_none() && !app.loading && app.error.is_none()
        };
        let listeners = attach_events(rc);
        {
            let Ok(mut app) = rc.try_borrow_mut() else {
                return;
            };
            app.listeners = listeners;
            if app.manifest.is_some() {
                app.refresh_shell_classes();
                app.build_feed_pages();
                if app.mode == Mode::Feed {
                    app.setup_feed_mode(false);
                } else if app.mode == Mode::Double {
                    app.render_spread();
                }
                app.render_end_pages();
                if app.chapters_open || !app.chapters.is_empty() || app.chapters_error.is_some() {
                    app.render_chapters_list();
                }
                if app.comments_open && app.mode != Mode::Double {
                    app.render_comments_list();
                }
            }
            app.refresh_shell_classes();
            app.refresh_controls();
            app.refresh_overlays();
        }
        if need_manifest_load {
            start_manifest_load(rc);
        }
    }

    /// Событие на элементе-хосте: сайт подписывается через
    /// `el.addEventListener("mrv-…", …)`. bubbles + composed — чтобы событие
    /// гарантированно поднималось выше Shadow DOM.
    pub fn emit(&self, name: &str, detail: &JsValue) {
        let init = web_sys::CustomEventInit::new();
        init.set_bubbles(true);
        init.set_composed(true);
        init.set_detail(detail);
        if let Ok(event) = web_sys::CustomEvent::new_with_event_init_dict(name, &init) {
            let _ = self.host.dispatch_event(&event);
        }
    }

    /// mrv-page-change: текущая страница изменилась (нумерация с 1).
    /// Вызывается из refresh_controls, дубли отбрасываются.
    pub fn emit_page_change(&mut self) {
        let total = self.total_pages();
        if self.manifest.is_none() || self.loading || total == 0 {
            return;
        }
        let page = (self.current_page + 1) as u32;
        if self.emitted_page == Some(page) {
            return;
        }
        self.emitted_page = Some(page);
        let chapter_id = self.manifest.as_ref().map(|m| m.id.trim()).unwrap_or("");
        self.emit(
            "mrv-page-change",
            &js_object(&[
                ("chapterId", JsValue::from_str(chapter_id)),
                ("page", JsValue::from(page)),
                ("pages", JsValue::from(total as u32)),
            ]),
        );
    }
}

fn viewport_width_hint(host: &HtmlElement) -> i32 {
    let host_w = host.client_width();
    if host_w > 0 {
        host_w
    } else {
        dom::window()
            .inner_width()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(1280.0) as i32
    }
}

/// Объект detail для событий: пары ключ–значение в простой JS-объект.
fn js_object(pairs: &[(&str, JsValue)]) -> JsValue {
    let object = js_sys::Object::new();
    for (key, value) in pairs {
        let _ = js_sys::Reflect::set(&object, &JsValue::from_str(key), value);
    }
    object.into()
}

/// Вернуть фокус хосту, не прокручивая страницу (`preventScroll`).
/// `FocusOptions` в web-sys не подключён, поэтому options передаём через Reflect.
fn focus_host_without_scroll(host: &HtmlElement) {
    let host_js: &JsValue = AsRef::<JsValue>::as_ref(host);
    let Ok(focus) = js_sys::Reflect::get(host_js, &JsValue::from_str("focus")) else {
        return;
    };
    let Some(focus) = focus.dyn_ref::<js_sys::Function>() else {
        return;
    };
    let opts = js_object(&[("preventScroll", JsValue::from_bool(true))]);
    let _ = focus.call1(host_js, &opts);
}

pub(crate) fn compute_series_key(
    manifest: &Manifest,
    chapters_url: Option<&str>,
) -> Option<String> {
    if let Some(id) = manifest
        .series_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(format!("id:{id}"));
    }
    let series = manifest.series.trim();
    if !series.is_empty() {
        return Some(format!("series:{}", series.to_lowercase()));
    }
    chapters_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|u| format!("ch:{u}"))
}

/// База для разрешения относительных путей при inline-манифесте.
fn document_base_href() -> String {
    dom::window()
        .location()
        .href()
        .unwrap_or_else(|_| "http://localhost/".to_string())
}

fn parse_query_params() -> HashMap<String, String> {
    let mut out = HashMap::new();
    let search = dom::window()
        .location()
        .search()
        .unwrap_or_else(|_| String::new());
    if let Ok(params) = UrlSearchParams::new_with_str(&search) {
        for entry in params.entries() {
            let Ok(entry) = entry else {
                continue;
            };
            if let Ok(pair) = entry.dyn_into::<js_sys::Array>() {
                let key = pair.get(0).as_string();
                let value = pair.get(1).as_string();
                if let (Some(k), Some(v)) = (key, value) {
                    out.insert(k, v);
                }
            }
        }
    }
    out
}

fn qsa(root: &HtmlElement, selector: &str) -> Vec<HtmlElement> {
    let list = root
        .query_selector_all(selector)
        .expect("query_selector_all");
    (0..list.length())
        .filter_map(|i| list.item(i))
        .map(|node| node.unchecked_into::<HtmlElement>())
        .collect()
}

fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Пропустить URL только если это http(s) или относительный путь/якорь.
/// Защита от `javascript:`, `data:` и других схем в href/src.
pub(crate) fn safe_url(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("/")
        || lower.starts_with("./")
        || lower.starts_with("../")
        || lower.starts_with('#')
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

/// Строгий вариант `safe_url` для сетевых URL (API, аватарки, изображения):
/// запрещает протокол-относительные `//host`, якоря `#...` и любые схемы,
/// кроме http/https и обычных относительных путей.
pub(crate) fn safe_url_strict(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('#') {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("/")
        || lower.starts_with("./")
        || lower.starts_with("../")
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn build_dom(root: &HtmlElement, home_url: Option<&str>) -> DomRefs {
    let home = match home_url.and_then(safe_url) {
        Some(url) => format!(
            r#"<a class="icon-btn home-btn" href="{}" title="Демо-меню" aria-label="Демо-меню">{}</a>"#,
            escape_attr(&url),
            icons::icon("home")
        ),
        None => String::new(),
    };
    let mut presets_html = String::from(
        r#"<button type="button" class="sp-preset sp-preset-default" data-preset="default" title="По умолчанию"><span class="sp-preset-name">По умолчанию</span></button>"#,
    );
    for (id, label, gradient) in STAGE_PRESETS {
        presets_html.push_str(&format!(
            r#"<button type="button" class="sp-preset" data-preset="{id}" title="{label}" style="--preset-bg: {gradient}"><span class="sp-preset-name">{label}</span></button>"#
        ));
    }
    let html = format!(
        r##"<div class="mr-app mode-single layout-auto">
  <header class="mr-top">
    <div class="mr-toolbar">
      <div class="tb-left">
        {home}
        <div class="chapter-meta">
          <div class="series"></div>
          <div class="chapter-line"><span class="chapter-title">Загрузка…</span></div>
        </div>
        <div class="chapter-capsule" hidden>
          <button type="button" class="capsule-nav ch-nav-prev" title="Предыдущая глава ([)" aria-label="Предыдущая глава">{i_chev_l}</button>
          <button type="button" class="chapters-toggle" title="Список глав" aria-label="Список глав" aria-expanded="false"><span class="chapter-capsule-label"></span><span class="capsule-ic" hidden>{i_chapters}</span></button>
          <button type="button" class="capsule-nav ch-nav-next" title="Следующая глава (])" aria-label="Следующая глава">{i_chev_r}</button>
        </div>
      </div>
      <div class="tb-center">
        <div class="seg mode-seg" role="group" aria-label="Режим чтения">
          <button type="button" class="seg-btn mode-btn" data-mode="feed" title="Вертикальная лента" aria-label="Вертикальная лента">{i_feed}<span class="seg-label">Лента</span></button>
          <button type="button" class="seg-btn mode-btn" data-mode="single" title="Одностраничный режим" aria-label="Одностраничный режим">{i_single}<span class="seg-label">Страница</span></button>
          <button type="button" class="seg-btn mode-btn" data-mode="double" title="Двустраничный разворот" aria-label="Двустраничный разворот">{i_double}<span class="seg-label">Разворот</span></button>
        </div>
        <div class="seg fit-seg" role="group" aria-label="Масштаб страницы">
          <button type="button" class="seg-btn fit-btn" data-fit="original" title="Натуральный размер 1:1">1:1</button>
          <button type="button" class="seg-btn fit-btn" data-fit="width" title="Вписать по ширине экрана">Ширина</button>
          <button type="button" class="seg-btn fit-btn" data-fit="height" title="Вписать по высоте экрана">Высота</button>
        </div>
      </div>
      <div class="tb-right">
        <button type="button" class="icon-btn comments-toggle" title="Комментарии" aria-label="Комментарии">{i_msg}<span class="comments-badge" hidden>0</span></button>
        <button type="button" class="icon-btn fullscreen-toggle" title="На весь экран" aria-label="На весь экран" aria-pressed="false" hidden>{i_max}</button>
        <div class="settings-wrap">
          <button type="button" class="icon-btn settings-toggle" title="Настройки" aria-label="Настройки">{i_settings}</button>
          <div class="settings-pop" hidden>
            <div class="sp-main">
              <div class="sp-section">
                <div class="sp-label-row">
                  <div class="sp-label">Тема</div>
                  <button type="button" class="sp-appearance-btn" title="Оформление" aria-label="Оформление">{i_gear}<span class="sp-appearance-dot"></span></button>
                </div>
                <div class="seg sp-seg theme-options">
                  <button type="button" class="seg-btn" data-theme-opt="auto">{i_monitor}<span>Авто</span></button>
                  <button type="button" class="seg-btn" data-theme-opt="light">{i_sun}<span>Светлая</span></button>
                  <button type="button" class="seg-btn" data-theme-opt="dark">{i_moon}<span>Тёмная</span></button>
                </div>
              </div>
              <div class="sp-section">
                <div class="sp-label">Верхняя панель</div>
                <div class="seg sp-seg chrome-options">
                  <button type="button" class="seg-btn" data-chrome-opt="auto">Автоскрытие</button>
                  <button type="button" class="seg-btn" data-chrome-opt="pinned">Всегда видна</button>
                </div>
              </div>
              <div class="sp-section">
                <div class="sp-label">Комментарии</div>
                <div class="seg sp-seg comments-layout-options">
                  <button type="button" class="seg-btn" data-layout-opt="auto">Авто</button>
                  <button type="button" class="seg-btn" data-layout-opt="pinned">Сбоку</button>
                  <button type="button" class="seg-btn" data-layout-opt="floating">Всплывающие</button>
                  <button type="button" class="seg-btn" data-layout-opt="bottom">Снизу</button>
                </div>
              </div>
              <div class="sp-section">
                <div class="sp-label">Направление чтения</div>
                <div class="seg sp-seg direction-options">
                  <button type="button" class="seg-btn" data-dir-opt="rtl">RTL · справа налево</button>
                  <button type="button" class="seg-btn" data-dir-opt="ltr">LTR · слева направо</button>
                </div>
                <div class="sp-dir-hint" hidden></div>
              </div>
              <div class="sp-section sp-feed-width" hidden>
                <div class="sp-label">Ширина ленты</div>
                <div class="seg sp-seg feed-width-options">
                  <button type="button" class="seg-btn" data-feed-w="narrow">720px</button>
                  <button type="button" class="seg-btn" data-feed-w="standard">960px</button>
                  <button type="button" class="seg-btn" data-feed-w="full">100%</button>
                </div>
              </div>
              <div class="sp-section sp-cover-alone" hidden>
                <div class="sp-label">Обложка отдельно</div>
                <div class="seg sp-seg cover-alone-options">
                  <button type="button" class="seg-btn" data-cover-alone="yes">Да</button>
                  <button type="button" class="seg-btn" data-cover-alone="no">Нет</button>
                </div>
              </div>
              <div class="sp-section sp-auto-tablet-spread" hidden>
                <div class="sp-label">Разворот в альбоме</div>
                <div class="seg sp-seg auto-tablet-spread-options">
                  <button type="button" class="seg-btn" data-auto-spread="yes">Да</button>
                  <button type="button" class="seg-btn" data-auto-spread="no">Нет</button>
                </div>
              </div>
              <div class="sp-note">Настройки сохраняются в этом браузере.</div>
            </div>
            <div class="sp-appearance" hidden>
              <div class="sp-appearance-head">
                <button type="button" class="sp-back-btn" title="Назад к настройкам">← Оформление</button>
              </div>
              <div class="sp-section">
                <div class="sp-label">Доп. палитры</div>
                <div class="seg sp-seg palette-options">
                  <button type="button" class="seg-btn" data-theme-opt="sepia">Сепия</button>
                  <button type="button" class="seg-btn" data-theme-opt="amoled">AMOLED</button>
                </div>
              </div>
              <div class="sp-section">
                <div class="sp-label">Фон сцены</div>
                <div class="sp-stage-color-row">
                  <input type="color" class="sp-stage-color" value="#101010" aria-label="Цвет фона сцены">
                  <input type="text" class="sp-stage-hex" maxlength="7" placeholder="#RRGGBB" aria-label="HEX-цвет фона сцены" spellcheck="false" autocomplete="off">
                </div>
                <div class="sp-stage-presets">{presets}</div>
                <div class="sp-range-row">
                  <span class="sp-range-label">Интенсивность</span>
                  <input type="range" class="sp-stage-alpha" min="0" max="100" step="5" value="100" aria-label="Интенсивность фона сцены">
                  <span class="sp-range-val sp-stage-alpha-val">100%</span>
                </div>
              </div>
              <div class="sp-section">
                <div class="sp-label">Яркость страниц</div>
                <div class="sp-range-row">
                  <input type="range" class="sp-brightness" min="60" max="100" step="5" value="100" aria-label="Яркость страниц">
                  <span class="sp-range-val sp-brightness-val">100%</span>
                </div>
              </div>
              <div class="sp-section">
                <div class="sp-label">Тёплый фильтр (Сепия)</div>
                <div class="sp-range-row">
                  <input type="range" class="sp-sepia" min="0" max="60" step="5" value="0" aria-label="Тёплый фильтр страниц">
                  <span class="sp-range-val sp-sepia-val">0%</span>
                </div>
              </div>
              <div class="sp-section">
                <div class="sp-label">Шкала прогресса</div>
                <div class="seg sp-seg progress-options">
                  <button type="button" class="seg-btn" data-progress-opt="bottom">Снизу</button>
                  <button type="button" class="seg-btn" data-progress-opt="top">Сверху</button>
                </div>
              </div>
              <button type="button" class="btn ghost sp-reset-appearance">Сбросить оформление</button>
            </div>
          </div>
        </div>
      </div>
    </div>
  </header>
  <div class="chapters-scrim" aria-hidden="true"></div>
  <section class="chapters-sheet" role="dialog" aria-label="Список глав" aria-hidden="true">
    <div class="chapters-head">
      <div class="chapters-heading">
        <div class="chapters-kicker">Содержание</div>
        <div class="chapters-heading-title">Список глав</div>
      </div>
      <button type="button" class="icon-btn chapters-close" title="Закрыть список глав" aria-label="Закрыть список глав">{i_x}</button>
    </div>
    <div class="chapters-list"></div>
  </section>
  <main class="mr-main">
    <section class="mr-stage">
      <div class="single-view">
        <div class="single-frame">
          <div class="single-layer center">
            <div class="single-viewport fit-height">
              <div class="single-canvas"><img class="single-img" alt="Страница" draggable="false"></div>
            </div>
          </div>
          <div class="single-layer" hidden>
            <div class="single-viewport fit-height">
              <div class="single-canvas"><img class="single-img" alt="Страница" draggable="false"></div>
            </div>
          </div>
        </div>
        <div class="horiz-scroll" hidden>
          <div class="horiz-track"></div>
          <div class="horiz-thumb"></div>
        </div>
        <button type="button" class="stage-nav nav-left" title="Назад / вперёд по направлению чтения" aria-label="Назад или вперёд">{i_chev_l}</button>
        <button type="button" class="stage-nav nav-right" title="Назад / вперёд по направлению чтения" aria-label="Назад или вперёд">{i_chev_r}</button>
      </div>
      <div class="feed-view">
        <div class="feed-scroll">
          <div class="feed-track"></div>
          <div class="feed-end-page" hidden></div>
        </div>
      </div>
      <div class="double-view">
        <div class="double-frame">
          <div class="spread-layer center"><div class="spread"></div></div>
          <div class="spread-layer" hidden><div class="spread"></div></div>
        </div>
        <div class="chrome-hotspot" aria-hidden="true"></div>
        <button type="button" class="stage-nav double-nav nav-left" title="Назад / вперёд" aria-label="Назад или вперёд">{i_chev_l}</button>
        <button type="button" class="stage-nav double-nav nav-right" title="Назад / вперёд" aria-label="Назад или вперёд">{i_chev_r}</button>
        <div class="double-hint">Esc — выйти в одностраничный режим</div>
      </div>
      <div class="page-jump-wrap" hidden>
        <button type="button" class="page-jump" title="Перейти к странице" aria-haspopup="dialog" aria-expanded="false"><span class="page-jump-face">– / –</span></button>
        <div class="page-jump-pop" role="dialog" aria-label="Переход к странице" hidden>
          <div class="page-jump-row">
            <input type="number" class="page-jump-input" min="1" max="1" value="1" inputmode="numeric" aria-label="Номер страницы">
            <span class="page-jump-of">/ <span class="page-jump-total">1</span></span>
            <button type="button" class="btn primary page-jump-go">Перейти</button>
          </div>
          <input type="range" class="page-jump-range" min="1" max="1" value="1" aria-label="Ползунок страницы">
          <div class="page-jump-grid"></div>
        </div>
      </div>
      <div class="progress-track"><div class="progress-fill"></div></div>
      <div class="chapter-end" hidden></div>
      <div class="state-overlay loading-overlay">
        <div class="spinner"></div>
        <div class="state-title">Загрузка главы…</div>
      </div>
      <div class="state-overlay error-overlay" hidden>
        <div class="state-icon">{i_comment}</div>
        <div class="state-title">Не удалось открыть главу</div>
        <div class="state-text"></div>
        <button type="button" class="btn primary retry-btn">Повторить</button>
      </div>
      <div class="toast" hidden></div>
    </section>
    <aside class="comments-panel" aria-label="Комментарии">
      <div class="cp-head">
        <div class="cp-grab" aria-hidden="true"></div>
        <div class="cp-top">
          <div class="cp-title-wrap"><span class="cp-title">Комментарии</span><span class="cp-total">0</span></div>
          <button type="button" class="icon-btn cp-close" title="Скрыть комментарии" aria-label="Скрыть комментарии">{i_x}</button>
        </div>
        <div class="seg cp-tabs" role="tablist" aria-label="Комментарии к странице или главе">
          <button type="button" class="seg-btn cp-tab" data-tab="page" role="tab">К странице</button>
          <button type="button" class="seg-btn cp-tab" data-tab="chapter" role="tab">К главе</button>
        </div>
        <div class="cp-context"></div>
      </div>
      <button type="button" class="cp-pending" hidden>Показать комментарии к стр. <span class="cp-pending-num">2</span>{i_arrow}</button>
      <div class="cp-scroll"><div class="cp-list"></div></div>
      <form class="cp-compose" autocomplete="off">
        <textarea class="cp-input" rows="1" placeholder="Написать комментарий…" aria-label="Текст комментария"></textarea>
        <button type="submit" class="icon-btn cp-send" title="Отправить комментарий" aria-label="Отправить комментарий">{i_send}</button>
      </form>
    </aside>
  </main>
</div>"##,
        home = home,
        i_feed = icons::icon("feed"),
        i_single = icons::icon("single"),
        i_double = icons::icon("double"),
        i_chapters = icons::icon("chapters"),
        i_msg = icons::icon("message"),
        i_settings = icons::icon("settings"),
        i_monitor = icons::icon("monitor"),
        i_sun = icons::icon("sun"),
        i_moon = icons::icon("moon"),
        i_chev_l = icons::icon("chevron-left"),
        i_chev_r = icons::icon("chevron-right"),
        i_comment = icons::icon("comment"),
        i_x = icons::icon("x"),
        i_arrow = icons::icon("arrow-right"),
        i_send = icons::icon("send"),
        i_gear = icons::icon("gear"),
        i_max = icons::icon("maximize"),
        presets = presets_html,
    );
    root.set_inner_html(&html);

    let app = qs::<HtmlElement>(root, ".mr-app");
    let top = qs::<HtmlElement>(root, ".mr-top");
    let main = qs::<HtmlElement>(root, ".mr-main");
    let comments_panel = qs::<HtmlElement>(root, ".comments-panel");
    let chapters_toggle = qs::<HtmlElement>(root, ".chapters-toggle");
    let chapters_toggle_icon = qs::<HtmlElement>(root, ".capsule-ic");
    let chapter_capsule = qs::<HtmlElement>(root, ".chapter-capsule");
    let chapter_capsule_label = qs::<HtmlElement>(root, ".chapter-capsule-label");
    let ch_nav_prev = qs::<HtmlElement>(root, ".ch-nav-prev");
    let ch_nav_next = qs::<HtmlElement>(root, ".ch-nav-next");
    let chapters_sheet = qs::<HtmlElement>(root, ".chapters-sheet");
    let chapters_scrim = qs::<HtmlElement>(root, ".chapters-scrim");
    let chapters_list = qs::<HtmlElement>(root, ".chapters-list");
    let chapters_close = qs::<HtmlElement>(root, ".chapters-close");
    let series = qs::<HtmlElement>(root, ".series");
    let chapter_title = qs::<HtmlElement>(root, ".chapter-title");
    let progress_fill = qs::<HtmlElement>(root, ".progress-fill");
    let mode_seg = qs::<HtmlElement>(root, ".mode-seg");
    let fullscreen_btn = qs::<HtmlElement>(root, ".fullscreen-toggle");
    let mode_btns = vec![
        (Mode::Feed, qs::<HtmlElement>(root, "[data-mode=\"feed\"]")),
        (
            Mode::Single,
            qs::<HtmlElement>(root, "[data-mode=\"single\"]"),
        ),
        (
            Mode::Double,
            qs::<HtmlElement>(root, "[data-mode=\"double\"]"),
        ),
    ];
    let fit_btns = vec![
        (
            Fit::Original,
            qs::<HtmlElement>(root, "[data-fit=\"original\"]"),
        ),
        (Fit::Width, qs::<HtmlElement>(root, "[data-fit=\"width\"]")),
        (
            Fit::Height,
            qs::<HtmlElement>(root, "[data-fit=\"height\"]"),
        ),
    ];
    let comments_toggle = qs::<HtmlElement>(root, ".comments-toggle");
    let comments_badge = qs::<HtmlElement>(root, ".comments-badge");
    let settings_toggle = qs::<HtmlElement>(root, ".settings-toggle");
    let settings_wrap = qs::<HtmlElement>(root, ".settings-wrap");
    let settings_pop = qs::<HtmlElement>(root, ".settings-pop");
    let settings_main = qs::<HtmlElement>(root, ".sp-main");
    let settings_appearance = qs::<HtmlElement>(root, ".sp-appearance");
    let sp_appearance_btn = qs::<HtmlElement>(root, ".sp-appearance-btn");
    let sp_back_btn = qs::<HtmlElement>(root, ".sp-back-btn");
    let stage_color = qs::<web_sys::HtmlInputElement>(root, ".sp-stage-color");
    let stage_hex = qs::<web_sys::HtmlInputElement>(root, ".sp-stage-hex");
    let stage_alpha = qs::<web_sys::HtmlInputElement>(root, ".sp-stage-alpha");
    let stage_alpha_val = qs::<HtmlElement>(root, ".sp-stage-alpha-val");
    let stage_presets = qs::<HtmlElement>(root, ".sp-stage-presets");
    let brightness = qs::<web_sys::HtmlInputElement>(root, ".sp-brightness");
    let brightness_val = qs::<HtmlElement>(root, ".sp-brightness-val");
    let sepia = qs::<web_sys::HtmlInputElement>(root, ".sp-sepia");
    let sepia_val = qs::<HtmlElement>(root, ".sp-sepia-val");
    let reset_appearance_btn = qs::<HtmlElement>(root, ".sp-reset-appearance");
    let feed_width_section = qs::<HtmlElement>(root, ".sp-feed-width");
    let feed_width_opts = vec![
        (
            FeedWidth::Narrow,
            qs::<HtmlElement>(root, "[data-feed-w=\"narrow\"]"),
        ),
        (
            FeedWidth::Standard,
            qs::<HtmlElement>(root, "[data-feed-w=\"standard\"]"),
        ),
        (
            FeedWidth::Full,
            qs::<HtmlElement>(root, "[data-feed-w=\"full\"]"),
        ),
    ];
    let cover_alone_section = qs::<HtmlElement>(root, ".sp-cover-alone");
    let cover_alone_opts = vec![
        (true, qs::<HtmlElement>(root, "[data-cover-alone=\"yes\"]")),
        (false, qs::<HtmlElement>(root, "[data-cover-alone=\"no\"]")),
    ];
    let auto_tablet_spread_section = qs::<HtmlElement>(root, ".sp-auto-tablet-spread");
    let auto_tablet_spread_opts = vec![
        (true, qs::<HtmlElement>(root, "[data-auto-spread=\"yes\"]")),
        (false, qs::<HtmlElement>(root, "[data-auto-spread=\"no\"]")),
    ];
    let progress_opts = vec![
        (
            ProgressPos::Bottom,
            qs::<HtmlElement>(root, "[data-progress-opt=\"bottom\"]"),
        ),
        (
            ProgressPos::Top,
            qs::<HtmlElement>(root, "[data-progress-opt=\"top\"]"),
        ),
    ];
    let theme_opts = vec![
        (
            Theme::Auto,
            qs::<HtmlElement>(root, "[data-theme-opt=\"auto\"]"),
        ),
        (
            Theme::Light,
            qs::<HtmlElement>(root, "[data-theme-opt=\"light\"]"),
        ),
        (
            Theme::Sepia,
            qs::<HtmlElement>(root, "[data-theme-opt=\"sepia\"]"),
        ),
        (
            Theme::Dark,
            qs::<HtmlElement>(root, "[data-theme-opt=\"dark\"]"),
        ),
        (
            Theme::Amoled,
            qs::<HtmlElement>(root, "[data-theme-opt=\"amoled\"]"),
        ),
    ];
    let chrome_opts = vec![
        (
            ChromeMode::Auto,
            qs::<HtmlElement>(root, "[data-chrome-opt=\"auto\"]"),
        ),
        (
            ChromeMode::Pinned,
            qs::<HtmlElement>(root, "[data-chrome-opt=\"pinned\"]"),
        ),
    ];
    let layout_opts = vec![
        (
            CommentsLayout::Auto,
            qs::<HtmlElement>(root, "[data-layout-opt=\"auto\"]"),
        ),
        (
            CommentsLayout::Pinned,
            qs::<HtmlElement>(root, "[data-layout-opt=\"pinned\"]"),
        ),
        (
            CommentsLayout::Floating,
            qs::<HtmlElement>(root, "[data-layout-opt=\"floating\"]"),
        ),
        (
            CommentsLayout::Bottom,
            qs::<HtmlElement>(root, "[data-layout-opt=\"bottom\"]"),
        ),
    ];
    let dir_opts = vec![
        (
            Direction::Rtl,
            qs::<HtmlElement>(root, "[data-dir-opt=\"rtl\"]"),
        ),
        (
            Direction::Ltr,
            qs::<HtmlElement>(root, "[data-dir-opt=\"ltr\"]"),
        ),
    ];
    let dir_hint = qs::<HtmlElement>(root, ".sp-dir-hint");
    let page_jump_wrap = qs::<HtmlElement>(root, ".page-jump-wrap");
    let page_jump = qs::<HtmlElement>(root, ".page-jump");
    let page_jump_face = qs::<HtmlElement>(root, ".page-jump-face");
    let page_jump_pop = qs::<HtmlElement>(root, ".page-jump-pop");
    let page_jump_input = qs::<web_sys::HtmlInputElement>(root, ".page-jump-input");
    let page_jump_total = qs::<HtmlElement>(root, ".page-jump-total");
    let page_jump_go = qs::<HtmlElement>(root, ".page-jump-go");
    let page_jump_range = qs::<web_sys::HtmlInputElement>(root, ".page-jump-range");
    let page_jump_grid = qs::<HtmlElement>(root, ".page-jump-grid");
    let single_view = qs::<HtmlElement>(root, ".single-view");
    let single_layers = qsa(root, ".single-layer");
    let single_viewports = qsa(root, ".single-viewport");
    let single_imgs: Vec<HtmlImageElement> = qsa(root, ".single-img")
        .into_iter()
        .map(|el| el.unchecked_into())
        .collect();
    let horiz_progress = qs::<HtmlElement>(root, ".horiz-scroll");
    let horiz_scroll = qs::<HtmlElement>(root, ".horiz-thumb");
    let nav_lefts = qsa(root, ".nav-left");
    let nav_rights = qsa(root, ".nav-right");
    let feed_scroll = qs::<HtmlElement>(root, ".feed-scroll");
    let feed_track = qs::<HtmlElement>(root, ".feed-track");
    let feed_end = qs::<HtmlElement>(root, ".feed-end-page");
    let double_view = qs::<HtmlElement>(root, ".double-view");
    let spread_layers = qsa(root, ".spread-layer");
    let chapter_end = qs::<HtmlElement>(root, ".chapter-end");
    let loading_overlay = qs::<HtmlElement>(root, ".loading-overlay");
    let error_overlay = qs::<HtmlElement>(root, ".error-overlay");
    let error_text = qs::<HtmlElement>(root, ".error-overlay .state-text");
    let retry_btn = qs::<HtmlElement>(root, ".retry-btn");
    let toast = qs::<HtmlElement>(root, ".toast");
    let cp_total = qs::<HtmlElement>(root, ".cp-total");
    let cp_close = qs::<HtmlElement>(root, ".cp-close");
    let cp_tabs_wrap = qs::<HtmlElement>(root, ".cp-tabs");
    let cp_tabs = vec![
        (
            CommentsTab::Page,
            qs::<HtmlElement>(root, "[data-tab=\"page\"]"),
        ),
        (
            CommentsTab::Chapter,
            qs::<HtmlElement>(root, "[data-tab=\"chapter\"]"),
        ),
    ];
    let cp_context = qs::<HtmlElement>(root, ".cp-context");
    let cp_pending = qs::<HtmlElement>(root, ".cp-pending");
    let cp_pending_num = qs::<HtmlElement>(root, ".cp-pending-num");
    let cp_scroll = qs::<HtmlElement>(root, ".cp-scroll");
    let cp_list = qs::<HtmlElement>(root, ".cp-list");
    let cp_compose = qs::<HtmlElement>(root, ".cp-compose");
    let cp_input = qs::<web_sys::HtmlTextAreaElement>(root, ".cp-input");
    let cp_send = qs::<HtmlElement>(root, ".cp-send");

    DomRefs {
        app,
        top,
        main,
        comments_panel,
        chapters_toggle,
        chapters_toggle_icon,
        chapter_capsule,
        chapter_capsule_label,
        ch_nav_prev,
        ch_nav_next,
        chapters_sheet,
        chapters_scrim,
        chapters_list,
        chapters_close,
        series,
        chapter_title,
        progress_fill,
        mode_seg,
        mode_btns,
        fit_btns,
        comments_toggle,
        comments_badge,
        fullscreen_btn,
        settings_toggle,
        settings_wrap,
        settings_pop,
        settings_main,
        settings_appearance,
        sp_appearance_btn,
        sp_back_btn,
        stage_color,
        stage_hex,
        stage_alpha,
        stage_alpha_val,
        stage_presets,
        brightness,
        brightness_val,
        sepia,
        sepia_val,
        reset_appearance_btn,
        feed_width_section,
        feed_width_opts,
        cover_alone_section,
        cover_alone_opts,
        auto_tablet_spread_section,
        auto_tablet_spread_opts,
        progress_opts,
        theme_opts,
        chrome_opts,
        layout_opts,
        dir_opts,
        dir_hint,
        page_jump_wrap,
        page_jump,
        page_jump_face,
        page_jump_pop,
        page_jump_input,
        page_jump_total,
        page_jump_go,
        page_jump_range,
        page_jump_grid,
        single_view,
        single_layers,
        single_viewports,
        single_imgs,
        horiz_progress,
        horiz_scroll,
        nav_lefts,
        nav_rights,
        feed_scroll,
        feed_track,
        feed_end,
        double_view,
        spread_layers,
        chapter_end,
        loading_overlay,
        error_overlay,
        error_text,
        retry_btn,
        toast,
        cp_total,
        cp_close,
        cp_tabs_wrap,
        cp_tabs,
        cp_context,
        cp_pending,
        cp_pending_num,
        cp_scroll,
        cp_list,
        cp_compose,
        cp_input,
        cp_send,
    }
}

fn attach_events(rc: &Rc<RefCell<ReaderApp>>) -> ListenerSet {
    let mut listeners = ListenerSet::default();
    let (
        mode_btns,
        fit_btns,
        theme_opts,
        chrome_opts,
        progress_opts,
        layout_opts,
        dir_opts,
        cp_tabs,
    ) = {
        let app = rc.borrow();
        (
            app.dom.mode_btns.clone(),
            app.dom.fit_btns.clone(),
            app.dom.theme_opts.clone(),
            app.dom.chrome_opts.clone(),
            app.dom.progress_opts.clone(),
            app.dom.layout_opts.clone(),
            app.dom.dir_opts.clone(),
            app.dom.cp_tabs.clone(),
        )
    };

    for (mode, btn) in mode_btns {
        let rc = rc.clone();
        listeners.push(&btn, "click", move |_ev: web_sys::MouseEvent| {
            rc.borrow_mut().set_mode_user(mode);
        });
    }
    for (fit, btn) in fit_btns {
        let rc = rc.clone();
        listeners.push(&btn, "click", move |_ev: web_sys::MouseEvent| {
            rc.borrow_mut().set_fit_user(fit);
        });
    }
    for (theme, btn) in theme_opts {
        let rc = rc.clone();
        listeners.push(&btn, "click", move |_ev: web_sys::MouseEvent| {
            rc.borrow_mut().set_theme_user(theme);
        });
    }
    for (chrome_mode, btn) in chrome_opts {
        let rc = rc.clone();
        listeners.push(&btn, "click", move |_ev: web_sys::MouseEvent| {
            rc.borrow_mut().set_chrome_mode_user(chrome_mode);
        });
    }
    for (pos, btn) in progress_opts {
        let rc = rc.clone();
        listeners.push(&btn, "click", move |_ev: web_sys::MouseEvent| {
            rc.borrow_mut().set_progress_pos_user(pos);
        });
    }
    for (layout, btn) in layout_opts {
        let rc = rc.clone();
        listeners.push(&btn, "click", move |_ev: web_sys::MouseEvent| {
            rc.borrow_mut().set_comments_layout_user(layout);
        });
    }
    for (dir, btn) in dir_opts {
        let rc = rc.clone();
        listeners.push(&btn, "click", move |_ev: web_sys::MouseEvent| {
            rc.borrow_mut().set_direction_user(dir);
        });
    }
    let (feed_width_opts, sp_presets, stage_color, stage_hex, stage_alpha, brightness, sepia) = {
        let app = rc.borrow();
        (
            app.dom.feed_width_opts.clone(),
            qsa(&app.dom.stage_presets, ".sp-preset"),
            app.dom.stage_color.clone(),
            app.dom.stage_hex.clone(),
            app.dom.stage_alpha.clone(),
            app.dom.brightness.clone(),
            app.dom.sepia.clone(),
        )
    };
    for (width, btn) in feed_width_opts {
        let rc = rc.clone();
        listeners.push(&btn, "click", move |_ev: web_sys::MouseEvent| {
            rc.borrow_mut().set_feed_width_user(width);
        });
    }
    let cover_alone_opts = {
        let app = rc.borrow();
        app.dom.cover_alone_opts.clone()
    };
    for (alone, btn) in cover_alone_opts {
        let rc = rc.clone();
        listeners.push(&btn, "click", move |_ev: web_sys::MouseEvent| {
            rc.borrow_mut().set_cover_alone_user(alone);
        });
    }
    let auto_tablet_spread_opts = {
        let app = rc.borrow();
        app.dom.auto_tablet_spread_opts.clone()
    };
    for (enabled, btn) in auto_tablet_spread_opts {
        let rc = rc.clone();
        listeners.push(&btn, "click", move |_ev: web_sys::MouseEvent| {
            if let Ok(mut app) = rc.try_borrow_mut() {
                app.set_auto_tablet_spread_user(enabled);
            }
        });
    }
    for preset in sp_presets {
        let rc = rc.clone();
        let preset_el = preset.clone();
        listeners.push(&preset, "click", move |_ev: web_sys::MouseEvent| {
            let id = preset_el.get_attribute("data-preset").unwrap_or_default();
            rc.borrow_mut().set_stage_preset_user(&id);
        });
    }
    for (tab, btn) in cp_tabs {
        let rc = rc.clone();
        listeners.push(&btn, "click", move |_ev: web_sys::MouseEvent| {
            rc.borrow_mut().set_comments_tab_user(tab);
        });
    }
    {
        let rc = rc.clone();
        listeners.push(&stage_color, "input", move |_ev: web_sys::Event| {
            rc.borrow_mut().on_stage_color_input();
        });
    }
    {
        let rc = rc.clone();
        listeners.push(&stage_hex, "change", move |_ev: web_sys::Event| {
            rc.borrow_mut().on_stage_hex_change();
        });
    }
    {
        let rc = rc.clone();
        listeners.push(&stage_alpha, "input", move |_ev: web_sys::Event| {
            rc.borrow_mut().on_stage_alpha_input();
        });
    }
    {
        let rc = rc.clone();
        listeners.push(&brightness, "input", move |_ev: web_sys::Event| {
            rc.borrow_mut().on_brightness_input();
        });
    }
    {
        let rc = rc.clone();
        listeners.push(&sepia, "input", move |_ev: web_sys::Event| {
            if let Ok(mut app) = rc.try_borrow_mut() {
                app.on_sepia_input();
            }
        });
    }

    let refs = {
        let app = rc.borrow();
        EventRefs {
            app: app.dom.app.clone(),
            top: app.dom.top.clone(),
            fullscreen_btn: app.dom.fullscreen_btn.clone(),
            chapters_toggle: app.dom.chapters_toggle.clone(),
            chapters_close: app.dom.chapters_close.clone(),
            chapters_scrim: app.dom.chapters_scrim.clone(),
            ch_nav_prev: app.dom.ch_nav_prev.clone(),
            ch_nav_next: app.dom.ch_nav_next.clone(),
            settings_toggle: app.dom.settings_toggle.clone(),
            sp_appearance_btn: app.dom.sp_appearance_btn.clone(),
            sp_back_btn: app.dom.sp_back_btn.clone(),
            reset_appearance_btn: app.dom.reset_appearance_btn.clone(),
            comments_panel: app.dom.comments_panel.clone(),
            comments_toggle: app.dom.comments_toggle.clone(),
            cp_close: app.dom.cp_close.clone(),
            cp_pending: app.dom.cp_pending.clone(),
            cp_compose: app.dom.cp_compose.clone(),
            cp_input: app.dom.cp_input.clone(),
            nav_lefts: app.dom.nav_lefts.clone(),
            nav_rights: app.dom.nav_rights.clone(),
            retry_btn: app.dom.retry_btn.clone(),
            feed_scroll: app.dom.feed_scroll.clone(),
            main: app.dom.main.clone(),
            single_imgs: app.dom.single_imgs.clone(),
            single_view: app.dom.single_view.clone(),
            single_viewports: app.dom.single_viewports.clone(),
            horiz_progress: app.dom.horiz_progress.clone(),
            double_view: app.dom.double_view.clone(),
            page_jump_wrap: app.dom.page_jump_wrap.clone(),
            page_jump: app.dom.page_jump.clone(),
            page_jump_pop: app.dom.page_jump_pop.clone(),
            page_jump_input: app.dom.page_jump_input.clone(),
            page_jump_go: app.dom.page_jump_go.clone(),
            page_jump_range: app.dom.page_jump_range.clone(),
            page_jump_grid: app.dom.page_jump_grid.clone(),
            shadow: app.shadow.clone(),
        }
    };

    {
        let rc = rc.clone();
        listeners.push(
            &refs.ch_nav_prev,
            "click",
            move |_ev: web_sys::MouseEvent| {
                rc.borrow_mut().open_prev_chapter();
            },
        );
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.ch_nav_next,
            "click",
            move |_ev: web_sys::MouseEvent| {
                rc.borrow_mut().open_next_chapter();
            },
        );
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.sp_appearance_btn,
            "click",
            move |_ev: web_sys::MouseEvent| {
                rc.borrow_mut().open_settings_appearance();
            },
        );
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.sp_back_btn,
            "click",
            move |_ev: web_sys::MouseEvent| {
                rc.borrow_mut().back_to_settings_main();
            },
        );
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.reset_appearance_btn,
            "click",
            move |_ev: web_sys::MouseEvent| {
                rc.borrow_mut().reset_appearance_user();
            },
        );
    }
    {
        let rc = rc.clone();
        listeners.push(&refs.page_jump, "click", move |_ev: web_sys::MouseEvent| {
            rc.borrow_mut().toggle_page_jump();
        });
    }
    for el in [&refs.page_jump_wrap, &refs.page_jump_pop] {
        {
            let el = el.clone();
            listeners.push(&el, "pointerdown", move |ev: PointerEvent| {
                ev.stop_propagation();
            });
        }
        {
            let el = el.clone();
            listeners.push(&el, "click", move |ev: web_sys::Event| {
                ev.stop_propagation();
            });
        }
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.page_jump_go,
            "click",
            move |_ev: web_sys::MouseEvent| {
                rc.borrow_mut().commit_page_jump_input();
            },
        );
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.page_jump_input,
            "keydown",
            move |ev: KeyboardEvent| {
                if ev.key() == "Enter" {
                    ev.prevent_default();
                    rc.borrow_mut().commit_page_jump_input();
                } else if ev.key() == "Escape" {
                    ev.prevent_default();
                    ev.stop_propagation();
                    rc.borrow_mut().close_page_jump();
                }
            },
        );
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.page_jump_range,
            "input",
            move |_ev: web_sys::Event| {
                rc.borrow_mut().jump_from_range();
            },
        );
    }
    {
        let rc = rc.clone();
        listeners.push(&refs.page_jump_pop, "keydown", move |ev: KeyboardEvent| {
            if ev.key() == "Escape" {
                ev.prevent_default();
                rc.borrow_mut().close_page_jump();
            }
        });
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.page_jump_grid,
            "click",
            move |ev: web_sys::MouseEvent| {
                let Some(target) = ev.target() else {
                    return;
                };
                let Some(el) = target.dyn_ref::<web_sys::Element>() else {
                    return;
                };
                let Some(num_el) = el.closest("[data-page]").ok().flatten() else {
                    return;
                };
                if let Some(raw) = num_el.get_attribute("data-page") {
                    if let Ok(idx) = raw.parse::<usize>() {
                        rc.borrow_mut().jump_to_page_index_and_close(idx);
                    }
                }
            },
        );
    }
    {
        let rc = rc.clone();
        let app_el = refs.app.clone();
        listeners.push(&app_el, "pointermove", move |ev: PointerEvent| {
            if let Ok(mut app) = rc.try_borrow_mut() {
                app.on_chrome_pointer_move(&ev);
            }
        });
    }
    {
        let rc = rc.clone();
        let app_el = refs.app.clone();
        listeners.push(&app_el, "pointerleave", move |ev: PointerEvent| {
            if let Ok(mut app) = rc.try_borrow_mut() {
                app.on_chrome_pointer_leave(&ev);
            }
        });
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.chapters_toggle,
            "click",
            move |_ev: web_sys::MouseEvent| {
                if let Ok(mut app) = rc.try_borrow_mut() {
                    let has_list = app.chapters_loading
                        || !app.chapters.is_empty()
                        || app.chapters_error.is_some();
                    if has_list {
                        app.toggle_chapters();
                    }
                }
            },
        );
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.chapters_close,
            "click",
            move |_ev: web_sys::MouseEvent| {
                rc.borrow_mut().close_chapters();
            },
        );
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.chapters_scrim,
            "click",
            move |_ev: web_sys::MouseEvent| {
                rc.borrow_mut().close_chapters();
            },
        );
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.settings_toggle,
            "click",
            move |_ev: web_sys::MouseEvent| {
                rc.borrow_mut().toggle_settings();
            },
        );
    }
    {
        let rc = rc.clone();
        listeners.push(&refs.shadow, "pointerdown", move |ev: PointerEvent| {
            let target = ev.target();
            if let Ok(mut app) = rc.try_borrow_mut() {
                if !target_inside(target.as_ref(), ".settings-wrap") {
                    app.close_settings();
                }
                if app.page_jump_open && !target_inside(target.as_ref(), ".page-jump-wrap") {
                    app.close_page_jump();
                }
                if app.open_comment_menu.is_some()
                    && !target_inside(target.as_ref(), ".comment-menu-wrap")
                {
                    app.close_comment_menu();
                }
            }
        });
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.comments_toggle,
            "click",
            move |_ev: web_sys::MouseEvent| {
                rc.borrow_mut().toggle_comments_from_button();
            },
        );
    }
    {
        let rc = rc.clone();
        listeners.push(&refs.cp_close, "click", move |_ev: web_sys::MouseEvent| {
            rc.borrow_mut().set_comments_open_user(false);
        });
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.cp_pending,
            "click",
            move |_ev: web_sys::MouseEvent| {
                rc.borrow_mut().accept_pending_page();
            },
        );
    }
    {
        let rc = rc.clone();
        let compose = refs.cp_compose.clone();
        let input_for_form = refs.cp_input.clone();
        let submit_comment: Rc<dyn Fn()> = {
            let rc = rc.clone();
            let input = input_for_form.clone();
            Rc::new(move || {
                let value = input.value().trim().to_string();
                if value.is_empty() {
                    return;
                }
                let (sending, api_none) = {
                    let Ok(app) = rc.try_borrow() else {
                        return;
                    };
                    (app.comments_sending, app.comments_api.is_none())
                };
                if sending {
                    return;
                }
                if api_none {
                    if let Ok(mut app) = rc.try_borrow_mut() {
                        app.show_toast("Комментарии через API не настроены");
                    }
                    return;
                }
                let text = value;
                {
                    let Ok(mut app) = rc.try_borrow_mut() else {
                        return;
                    };
                    app.comments_sending = true;
                    app.comments_debounce_timer = None;
                    let _ = app.dom.cp_send.set_attribute("disabled", "");
                }
                let rc_inner = rc.clone();
                let clear = input.clone();
                let send_btn = {
                    let Ok(app) = rc.try_borrow() else {
                        return;
                    };
                    app.dom.cp_send.clone()
                };
                let (req_load_token, req_comments_token) = {
                    let Ok(app) = rc.try_borrow() else {
                        return;
                    };
                    (app.load_token, app.comments_req_token)
                };
                spawn_local(async move {
                    match post_comment_api(&rc_inner, &text).await {
                        Ok((comment, can_mod)) => {
                            if let Ok(mut app) = rc_inner.try_borrow_mut() {
                                if app.load_token != req_load_token
                                    || app.comments_req_token != req_comments_token
                                {
                                    app.comments_sending = false;
                                    let _ = send_btn.remove_attribute("disabled");
                                    return;
                                }
                                app.comments_sending = false;
                                if let Some(flag) = can_mod {
                                    app.can_moderate = flag;
                                }
                                let expected_page = if app.comments_supports_pages
                                    && !app.is_page_tab_hidden()
                                    && app.comments_tab == CommentsTab::Page
                                {
                                    Some(app.current_page + 1)
                                } else {
                                    None
                                };
                                let matches_scope = app.comments_loaded_scope
                                    == Some(expected_page)
                                    && comment.page == expected_page;
                                if matches_scope {
                                    app.comments.chapter.push(comment);
                                    app.sort_chapter_comments();
                                    if let Some(page) = expected_page {
                                        if app.comments_chapter_count.is_some()
                                            || !app.comments_page_counts.is_empty()
                                        {
                                            *app.comments_page_counts.entry(page).or_insert(0) += 1;
                                        }
                                    } else if let Some(count) = app.comments_chapter_count.as_mut()
                                    {
                                        *count = count.saturating_add(1);
                                    }
                                }
                                app.rerender_comments_preserve_scroll();
                                app.refresh_comments_ui();
                                clear.set_value("");
                                let input_focused = app
                                    .shadow
                                    .active_element()
                                    .map_or(false, |el| el.is_same_node(Some(&clear)));
                                if input_focused {
                                    let _ = clear.blur();
                                    focus_host_without_scroll(&app.host);
                                }
                                let _ = send_btn.remove_attribute("disabled");
                            }
                        }
                        Err(err) => {
                            if let Ok(mut app) = rc_inner.try_borrow_mut() {
                                if app.load_token != req_load_token
                                    || app.comments_req_token != req_comments_token
                                {
                                    app.comments_sending = false;
                                    let _ = send_btn.remove_attribute("disabled");
                                    return;
                                }
                                app.comments_sending = false;
                                app.show_toast(&format!("Не удалось отправить: {err}"));
                                let _ = send_btn.remove_attribute("disabled");
                            }
                        }
                    }
                });
            })
        };
        let submit_for_enter = submit_comment.clone();
        let input_for_enter = input_for_form.clone();
        listeners.push(&input_for_enter, "keydown", move |ev: KeyboardEvent| {
            // Enter отправляет комментарий, Shift+Enter — новая строка.
            // Вызываем отправку напрямую (без синтетического submit-события),
            // иначе в части браузеров форма уходит в нативную перезагрузку.
            if ev.key() == "Enter"
                && !ev.shift_key()
                && !ev.ctrl_key()
                && !ev.alt_key()
                && !ev.meta_key()
                && !ev.is_composing()
            {
                ev.prevent_default();
                submit_for_enter();
            }
        });
        listeners.push(&compose, "submit", move |ev: web_sys::Event| {
            ev.prevent_default();
            submit_comment();
        });
        let rc_for_focus = rc.clone();
        let input_for_focus = input_for_form.clone();
        let compose_for_focus = compose.clone();
        listeners.push(&input_for_form, "focus", move |_ev: web_sys::Event| {
            let Ok(mut app) = rc_for_focus.try_borrow_mut() else {
                return;
            };
            if !app.is_narrow() && !app.is_sheet_layout() {
                return;
            }
            let weak = app.self_ref.clone();
            let input_check = input_for_focus.clone();
            let compose_target = compose_for_focus.clone();
            app.input_focus_timer = dom::TimeoutGuard::new(150, move || {
                let Some(rc) = weak.upgrade() else {
                    return;
                };
                let Ok(app) = rc.try_borrow() else {
                    return;
                };
                let still_focused = app
                    .shadow
                    .active_element()
                    .map(|el| {
                        let expected: &web_sys::Node = input_check.unchecked_ref();
                        el.is_same_node(Some(expected))
                    })
                    .unwrap_or(false);
                if still_focused {
                    let opts = web_sys::ScrollIntoViewOptions::new();
                    opts.set_block(web_sys::ScrollLogicalPosition::Nearest);
                    opts.set_behavior(if render::prefers_reduced_motion() {
                        web_sys::ScrollBehavior::Auto
                    } else {
                        web_sys::ScrollBehavior::Smooth
                    });
                    compose_target.scroll_into_view_with_scroll_into_view_options(&opts);
                }
            });
        });
    }
    for btn in refs.nav_lefts {
        let rc = rc.clone();
        listeners.push(&btn, "click", move |_ev: web_sys::MouseEvent| {
            rc.borrow_mut().step_visual(-1);
        });
    }
    for btn in refs.nav_rights {
        let rc = rc.clone();
        listeners.push(&btn, "click", move |_ev: web_sys::MouseEvent| {
            rc.borrow_mut().step_visual(1);
        });
    }
    {
        let rc = rc.clone();
        listeners.push(&refs.retry_btn, "click", move |_ev: web_sys::MouseEvent| {
            let mut app = rc.borrow_mut();
            app.reload();
            drop(app);
            start_manifest_load(&rc);
        });
    }
    for (idx, image) in refs.single_imgs.iter().enumerate() {
        let rc = rc.clone();
        listeners.push(image, "error", move |_ev: web_sys::Event| {
            if let Ok(mut app) = rc.try_borrow_mut() {
                app.on_single_image_error(idx);
            }
        });
    }
    {
        let rc = rc.clone();
        listeners.push(&refs.feed_scroll, "scroll", move |_ev: web_sys::Event| {
            rc.borrow_mut().request_feed_scroll();
        });
    }
    {
        let rc = rc.clone();
        listeners.push(&refs.main, "scroll", move |_ev: web_sys::Event| {
            rc.borrow_mut().on_main_scroll();
        });
    }
    for (idx, viewport) in refs.single_viewports.iter().enumerate() {
        {
            let rc = rc.clone();
            listeners.push(viewport, "scroll", move |_ev: web_sys::Event| {
                if let Ok(mut app) = rc.try_borrow_mut() {
                    app.on_single_hscroll(idx);
                }
            });
        }
        {
            let rc = rc.clone();
            listeners.push(viewport, "wheel", move |ev: web_sys::WheelEvent| {
                if let Ok(mut app) = rc.try_borrow_mut() {
                    app.on_single_flow_wheel(&ev);
                }
            });
        }
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.comments_panel,
            "pointerdown",
            move |ev: PointerEvent| {
                if let Ok(mut app) = rc.try_borrow_mut() {
                    app.on_sheet_pointer_down(&ev);
                }
            },
        );
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.horiz_progress,
            "pointerdown",
            move |ev: PointerEvent| {
                rc.borrow_mut().on_horiz_slider_down(&ev);
            },
        );
    }
    {
        let rc = rc.clone();
        let win_obj = dom::window();
        let win: &EventTarget = win_obj.unchecked_ref();
        listeners.push(win, "pointermove", move |ev: PointerEvent| {
            if let Ok(mut app) = rc.try_borrow_mut() {
                app.on_horiz_slider_move(&ev);
                app.on_sheet_pointer_move(&ev);
            }
        });
    }
    {
        let rc = rc.clone();
        let win_obj = dom::window();
        let win: &EventTarget = win_obj.unchecked_ref();
        listeners.push(win, "pointerup", move |ev: PointerEvent| {
            if let Ok(mut app) = rc.try_borrow_mut() {
                app.on_horiz_slider_up();
                app.on_sheet_pointer_up(&ev);
                app.on_stage_pointer_up(&ev);
            }
        });
    }
    {
        let rc = rc.clone();
        let win_obj = dom::window();
        let win: &EventTarget = win_obj.unchecked_ref();
        listeners.push(win, "pointercancel", move |ev: PointerEvent| {
            if let Ok(mut app) = rc.try_borrow_mut() {
                app.on_horiz_slider_up();
                app.on_sheet_pointer_cancel(&ev);
                app.on_stage_pointer_cancel(&ev);
            }
        });
    }
    for (view, mode) in [
        (&refs.single_view, Mode::Single),
        (&refs.double_view, Mode::Double),
        (&refs.feed_scroll, Mode::Feed),
    ] {
        {
            let rc = rc.clone();
            listeners.push(view, "pointerdown", move |ev: PointerEvent| {
                if let Ok(mut app) = rc.try_borrow_mut() {
                    app.on_stage_pointer_down(&ev, mode);
                }
            });
        }
        {
            let rc = rc.clone();
            listeners.push(view, "pointerup", move |ev: PointerEvent| {
                if let Ok(mut app) = rc.try_borrow_mut() {
                    app.on_stage_pointer_up(&ev);
                }
            });
        }
        {
            let rc = rc.clone();
            listeners.push(view, "pointercancel", move |ev: PointerEvent| {
                if let Ok(mut app) = rc.try_borrow_mut() {
                    app.on_stage_pointer_cancel(&ev);
                }
            });
        }
    }
    for (view, mode) in [
        (&refs.single_view, Mode::Single),
        (&refs.double_view, Mode::Double),
    ] {
        {
            let rc = rc.clone();
            listeners.push(view, "touchstart", move |ev: web_sys::TouchEvent| {
                if let Ok(mut app) = rc.try_borrow_mut() {
                    app.on_stage_touch_start(&ev, mode);
                }
            });
        }
        {
            let rc = rc.clone();
            listeners.push_non_passive(view, "touchmove", move |ev: web_sys::TouchEvent| {
                if let Ok(mut app) = rc.try_borrow_mut() {
                    app.on_stage_touch_move(&ev);
                }
            });
        }
        {
            let rc = rc.clone();
            listeners.push_non_passive(view, "touchend", move |ev: web_sys::TouchEvent| {
                if let Ok(mut app) = rc.try_borrow_mut() {
                    app.on_stage_touch_end(&ev);
                }
            });
        }
        {
            let rc = rc.clone();
            listeners.push(view, "touchcancel", move |ev: web_sys::TouchEvent| {
                if let Ok(mut app) = rc.try_borrow_mut() {
                    app.on_stage_touch_cancel(&ev);
                }
            });
        }
    }
    {
        let rc = rc.clone();
        let win_obj = dom::window();
        let win: &EventTarget = win_obj.unchecked_ref();
        listeners.push(win, "keydown", move |ev: KeyboardEvent| {
            rc.borrow_mut().on_key_down(&ev);
        });
    }
    {
        let rc = rc.clone();
        let top_el = refs.top.clone();
        listeners.push_capture(&top_el, "click", move |ev: web_sys::MouseEvent| {
            if let Ok(app) = rc.try_borrow() {
                if app.should_block_ghost_chrome_click() {
                    ev.prevent_default();
                    ev.stop_propagation();
                }
            }
        });
    }
    {
        let rc = rc.clone();
        listeners.push(
            &refs.fullscreen_btn,
            "click",
            move |_ev: web_sys::MouseEvent| {
                if let Ok(mut app) = rc.try_borrow_mut() {
                    app.toggle_fullscreen();
                }
            },
        );
    }
    {
        let rc = rc.clone();
        let doc_obj = document();
        let doc_target: &EventTarget = doc_obj.unchecked_ref();
        listeners.push(
            doc_target,
            "fullscreenchange",
            move |_ev: web_sys::Event| {
                if let Ok(app) = rc.try_borrow() {
                    app.refresh_fullscreen_ui();
                }
            },
        );
    }
    {
        let rc = rc.clone();
        let win_obj = dom::window();
        let win: &EventTarget = win_obj.unchecked_ref();
        listeners.push(win, "resize", move |_ev: web_sys::Event| {
            rc.borrow_mut().on_resize();
        });
    }
    listeners
}

struct EventRefs {
    app: HtmlElement,
    top: HtmlElement,
    fullscreen_btn: HtmlElement,
    chapters_toggle: HtmlElement,
    chapters_close: HtmlElement,
    chapters_scrim: HtmlElement,
    ch_nav_prev: HtmlElement,
    ch_nav_next: HtmlElement,
    settings_toggle: HtmlElement,
    sp_appearance_btn: HtmlElement,
    sp_back_btn: HtmlElement,
    reset_appearance_btn: HtmlElement,
    comments_panel: HtmlElement,
    comments_toggle: HtmlElement,
    cp_close: HtmlElement,
    cp_pending: HtmlElement,
    cp_compose: HtmlElement,
    cp_input: web_sys::HtmlTextAreaElement,
    nav_lefts: Vec<HtmlElement>,
    nav_rights: Vec<HtmlElement>,
    retry_btn: HtmlElement,
    feed_scroll: HtmlElement,
    main: HtmlElement,
    single_imgs: Vec<HtmlImageElement>,
    single_view: HtmlElement,
    single_viewports: Vec<HtmlElement>,
    horiz_progress: HtmlElement,
    double_view: HtmlElement,
    page_jump_wrap: HtmlElement,
    page_jump: HtmlElement,
    page_jump_pop: HtmlElement,
    page_jump_input: web_sys::HtmlInputElement,
    page_jump_go: HtmlElement,
    page_jump_range: web_sys::HtmlInputElement,
    page_jump_grid: HtmlElement,
    shadow: ShadowRoot,
}

fn start_manifest_load(rc: &Rc<RefCell<ReaderApp>>) {
    let (source, token) = {
        let mut app = rc.borrow_mut();
        app.load_token = app.load_token.wrapping_add(1);
        let source = if app.manifest_url.is_empty() {
            app.inline_manifest.clone().map(ManifestSource::Inline)
        } else {
            Some(ManifestSource::Url(app.manifest_url.clone()))
        };
        (source, app.load_token)
    };
    let Some(source) = source else {
        rc.borrow_mut().apply_load_error(
            "Не указан источник данных главы: атрибут manifest, параметр ?manifest= \
             или set_manifest_data(el, obj)."
                .to_string(),
        );
        return;
    };
    let rc_inner = rc.clone();
    spawn_local(async move {
        let loaded: Result<(Manifest, String), String> = match &source {
            ManifestSource::Url(url) => fetch_text(url).await.and_then(|text| {
                serde_json::from_str::<Manifest>(&text)
                    .map(|manifest| (manifest, url.clone()))
                    .map_err(|e| format!("Ошибка JSON: {e}"))
            }),
            ManifestSource::Inline(manifest) => Ok((manifest.clone(), document_base_href())),
        };
        match loaded {
            Ok((mut manifest, base_url)) => {
                if rc_inner.borrow().load_token != token {
                    return;
                }
                for page in &mut manifest.pages {
                    page.url = absolutize(&base_url, &page.url);
                }
                let chapters_url = manifest
                    .chapters_url
                    .take()
                    .filter(|u| !u.trim().is_empty())
                    .map(|u| absolutize(&base_url, &u));
                let comments_url = manifest
                    .comments_url
                    .take()
                    .filter(|u| !u.trim().is_empty())
                    .map(|u| absolutize(&base_url, &u))
                    .filter(|u| safe_url_strict(u).is_some());
                let manifest_comments_api = manifest
                    .comments_api
                    .take()
                    .filter(|u| !u.trim().is_empty())
                    .map(|u| absolutize(&base_url, &u))
                    .filter(|u| safe_url_strict(u).is_some());
                let comments_api = rc_inner
                    .borrow()
                    .host_comments_api
                    .clone()
                    .map(|u| manifest_to_absolute(&u))
                    .or(manifest_comments_api);
                let has_comments = {
                    let mut app = rc_inner.borrow_mut();
                    if app.load_token != token {
                        return;
                    }
                    if !app.comments_enabled {
                        app.comments_open = false;
                    }
                    app.apply_manifest(
                        manifest,
                        comments_url.clone(),
                        comments_api.clone(),
                        chapters_url.clone(),
                    ) && app.comments_enabled
                };
                if let Some(chapters_url) = chapters_url {
                    let result = fetch_text(&chapters_url).await.and_then(|text| {
                        serde_json::from_str::<ChaptersIndex>(&text)
                            .map_err(|e| format!("Ошибка JSON списка глав: {e}"))
                    });
                    let mut app = rc_inner.borrow_mut();
                    if app.load_token != token {
                        return;
                    }
                    app.apply_chapters(result, &chapters_url);
                }
                if has_comments {
                    if let Some(api) = comments_api {
                        if rc_inner.borrow().load_token != token {
                            return;
                        }
                        spawn_comments_load(&rc_inner, api);
                    } else if let Some(comments_url) = comments_url {
                        let req_token = {
                            let mut app = rc_inner.borrow_mut();
                            if app.load_token != token {
                                return;
                            }
                            app.comments_req_token = app.comments_req_token.wrapping_add(1);
                            app.comments_loading = true;
                            app.comments_error = None;
                            app.refresh_comments_ui();
                            app.comments_req_token
                        };
                        let result = fetch_text(&comments_url).await.and_then(|text| {
                            serde_json::from_str::<CommentsData>(&text)
                                .map_err(|e| format!("Ошибка JSON комментариев: {e}"))
                        });
                        if let Ok(mut app) = rc_inner.try_borrow_mut() {
                            if app.load_token != token || app.comments_req_token != req_token {
                                return;
                            }
                            app.apply_comments(result);
                        }
                    } else {
                        let mut app = rc_inner.borrow_mut();
                        if app.load_token != token {
                            return;
                        }
                        app.apply_no_comments();
                    }
                } else {
                    let mut app = rc_inner.borrow_mut();
                    if app.load_token != token {
                        return;
                    }
                    app.apply_no_comments();
                }
            }
            Err(err) => {
                let mut app = rc_inner.borrow_mut();
                if app.load_token == token {
                    app.apply_load_error(err);
                }
            }
        }
    });
}

/// JS API: найти приложение по элементу и передать ему манифест объектом.
pub fn set_manifest_data_for_element(
    element: &web_sys::Element,
    data: JsValue,
) -> Result<(), JsValue> {
    let lookup = JsValue::from(element);
    let rc = APPS
        .with(|registry| {
            registry
                .borrow()
                .iter()
                .find(|(key, _)| *key == lookup)
                .and_then(|(_, weak)| weak.upgrade())
        })
        .ok_or_else(|| {
            JsValue::from_str(
                "manga-reader: элемент не найден — дождитесь инициализации WASM и убедитесь, \
             что это тот же <manga-reader>, который сейчас в DOM",
            )
        })?;
    let manifest: Manifest = serde_wasm_bindgen::from_value(data).map_err(|err| {
        JsValue::from_str(&format!(
            "manga-reader: не удалось разобрать манифест: {err}"
        ))
    })?;
    let mut app = rc.try_borrow_mut().map_err(|_| {
        JsValue::from_str(
            "manga-reader: приложение занято — не вызывайте set_manifest_data синхронно \
             из обработчика mrv-события, оберните в queueMicrotask/setTimeout(0)",
        )
    })?;
    app.use_inline_manifest(manifest);
    Ok(())
}

async fn fetch_text(url: &str) -> Result<String, String> {
    let window = dom::window();
    let response_value = JsFuture::from(window.fetch_with_str(url))
        .await
        .map_err(js_error_string)?;
    let response: Response = response_value
        .dyn_into()
        .map_err(|_| "Некорректный ответ сервера".to_string())?;
    if !response.ok() {
        return Err(format!(
            "Сервер вернул HTTP {}. Проверьте путь к манифесту: {}",
            response.status(),
            url
        ));
    }
    let text_value = JsFuture::from(response.text().map_err(js_error_string)?)
        .await
        .map_err(js_error_string)?;
    Ok(text_value.as_string().unwrap_or_default())
}

fn js_error_string(value: JsValue) -> String {
    if let Some(text) = value.as_string() {
        return text;
    }
    if let Ok(message) = js_sys::Reflect::get(&value, &JsValue::from_str("message")) {
        if let Some(text) = message.as_string() {
            return text;
        }
    }
    format!("{:?}", value)
}

/// Пустой/пробельный атрибут — это None.
fn normalize_opt_attr(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Запустить загрузку комментариев к главе через API (первый GET всегда без `page`).
fn spawn_comments_load(rc: &Rc<RefCell<ReaderApp>>, api: String) {
    comments::spawn_comments_scope_load(rc, api, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_url_and_strict_filter_schemes_and_prefixes() {
        assert_eq!(
            safe_url_strict("https://example.com/a.jpg").as_deref(),
            Some("https://example.com/a.jpg")
        );
        assert_eq!(
            safe_url_strict("/api/comments").as_deref(),
            Some("/api/comments")
        );
        assert_eq!(
            safe_url_strict("./pages/01.jpg").as_deref(),
            Some("./pages/01.jpg")
        );
        assert_eq!(
            safe_url_strict("../pages/01.jpg").as_deref(),
            Some("../pages/01.jpg")
        );

        for rejected in [
            "",
            "   ",
            "javascript:alert(1)",
            "JAVASCRIPT:alert(1)",
            "data:text/html,<script>",
            "//evil.com/x.png",
            "#section",
            "pages/01.jpg",
        ] {
            assert_eq!(
                safe_url_strict(rejected),
                None,
                "safe_url_strict should reject {rejected:?}"
            );
        }

        assert_eq!(
            safe_url("https://example.com/").as_deref(),
            Some("https://example.com/")
        );
        assert_eq!(safe_url("/manga/demo").as_deref(), Some("/manga/demo"));
        assert_eq!(safe_url("#top").as_deref(), Some("#top"));
        assert_eq!(safe_url("javascript:alert(1)"), None);
        assert_eq!(safe_url("data:image/png;base64,abc"), None);
        assert_eq!(safe_url("   "), None);
        assert_eq!(safe_url("pages/01.jpg"), None);
    }
}
