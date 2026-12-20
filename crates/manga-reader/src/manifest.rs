use serde::Deserialize;
use std::collections::HashMap;
use web_sys::Url;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub series_id: Option<String>,
    #[serde(default)]
    pub series: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub chapter_label: String,
    #[serde(default)]
    pub reading_direction: Option<String>,
    #[serde(default)]
    pub default_mode: Option<String>,
    #[serde(default)]
    pub cover_alone: Option<bool>,
    #[serde(default)]
    pub comments_url: Option<String>,
    /// URL JSON-эндпоинта своей системы комментариев (вариант 3).
    /// Приоритетнее comments_url; контракт: COMMENTS-CONTRACT.md.
    /// Ответ: {ok:true, data:{items:[Comment], nextCursor}}.
    #[serde(default)]
    pub comments_api: Option<String>,
    #[serde(default)]
    pub chapters_url: Option<String>,
    #[serde(default)]
    pub pages: Vec<Page>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChaptersIndex {
    #[serde(default)]
    pub chapters: Vec<ChapterRef>,
    #[serde(default, alias = "final", alias = "isFinal", alias = "isFinished")]
    pub finished: bool,
    #[serde(default)]
    pub forum_url: Option<String>,
    #[serde(default)]
    pub forum_enabled: Option<bool>,
    #[serde(default, alias = "hideForumButton", alias = "hideForum")]
    pub hide_forum: Option<bool>,
    #[serde(default)]
    pub auth: Option<AuthConfig>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct AuthConfig {
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub login_url: Option<String>,
    #[serde(default)]
    pub required: bool,
    /// Bearer-токен для commentsApi (сессия хоста).
    #[serde(default)]
    pub token: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChapterRef {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub cover: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ChapterEntry {
    pub label: String,
    pub title: String,
    pub url: String,
    pub cover: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Page {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub title: Option<String>,
}

impl Page {
    pub fn is_wide(&self) -> bool {
        match (self.width, self.height) {
            (Some(w), Some(h)) => w > h,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct CommentsData {
    #[serde(default)]
    pub chapter: Vec<Comment>,
    #[serde(default)]
    pub pages: HashMap<String, Vec<Comment>>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub author_id: String,
    #[serde(default)]
    pub avatar: String,
    #[serde(default)]
    pub time: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub likes: u32,
    #[serde(default)]
    pub liked_by_me: bool,
    #[serde(default)]
    pub replies: u32,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub page: Option<usize>,
    #[allow(dead_code)]
    #[serde(default)]
    pub hidden_by: String,
    #[allow(dead_code)]
    #[serde(default)]
    pub moderated_at: String,
    #[allow(dead_code)]
    #[serde(default)]
    pub created_at: String,
    #[allow(dead_code)]
    #[serde(default)]
    pub updated_at: String,
}

/// Ошибка API комментариев: {code, message}.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct CommentsApiError {
    #[allow(dead_code)]
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub message: String,
}

impl CommentsData {
    pub fn for_page(&self, page_index: usize) -> &[Comment] {
        self.pages
            .get(&(page_index + 1).to_string())
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }
}

/// Ответ API комментариев: {ok, data:{items, nextCursor}, error?}.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentsApiPage {
    pub ok: bool,
    #[serde(default)]
    pub data: CommentsApiData,
    #[serde(default)]
    pub error: Option<CommentsApiError>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CommentsApiData {
    #[serde(default)]
    pub items: Vec<Comment>,
    #[serde(default)]
    pub next_cursor: Option<String>,
    #[serde(default)]
    pub can_moderate: bool,
    #[serde(default)]
    pub supports_pages: Option<bool>,
    #[serde(default)]
    pub page_counts: Option<HashMap<String, usize>>,
    #[serde(default)]
    pub chapter_count: Option<usize>,
}

/// Ответ на POST комментария / лайк: {ok, data:{comment}|{likes, likedByMe}, error?}.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentsApiMutation {
    pub ok: bool,
    #[serde(default)]
    pub data: CommentsApiMutationData,
    #[serde(default)]
    pub error: Option<CommentsApiError>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CommentsApiMutationData {
    #[serde(default)]
    pub comment: Option<Comment>,
    #[serde(default)]
    pub can_moderate: Option<bool>,
    #[serde(default)]
    pub likes: Option<u32>,
    #[serde(default)]
    pub liked_by_me: Option<bool>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub hidden: Option<bool>,
    #[serde(default)]
    pub hidden_by: Option<String>,
    #[serde(default)]
    pub moderated_at: Option<String>,
    #[serde(default)]
    pub reported: Option<bool>,
}

pub fn absolutize(base: &str, path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    match Url::new_with_base(path, base) {
        Ok(url) => url.href(),
        Err(_) => path.to_string(),
    }
}

pub fn manifest_to_absolute(manifest_url: &str) -> String {
    let href = web_sys::window()
        .and_then(|w| w.location().href().ok())
        .unwrap_or_else(|| "http://localhost/".to_string());
    absolutize(&href, manifest_url)
}
