use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex};
use std::thread;
use std::time::Duration;

/// Мок своей системы комментариев (вариант 3): хранит комментарии в памяти
/// процесса, реализует контракт COMMENTS-CONTRACT.md (GET/POST/DELETE/like/pin/hide/restore/report).
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct MockComment {
    id: String,
    author: String,
    author_id: String,
    text: String,
    likes: u32,
    liked_by_me: bool,
    pinned: bool,
    deleted: bool,
    hidden: bool,
    hidden_by: String,
    moderated_at: String,
    time: String,
    created_at: String,
    updated_at: String,
    replies: u32,
    page: Option<usize>,
}

static COMMENTS: LazyLock<Mutex<Vec<MockComment>>> = LazyLock::new(seed_comments);

fn now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let sod = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hh = sod / 3600;
    let mm = (sod % 3600) / 60;
    let ss = sod % 60;
    format!("{year:04}-{month:02}-{day:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

/// Дни от 1970-01-01 → (год, месяц, день), алгоритм Ховарда Хиннанта.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

fn seed_comments() -> Mutex<Vec<MockComment>> {
    Mutex::new(vec![
        MockComment {
            id: "c1".into(),
            author: "Кирилл".into(),
            author_id: "k1".into(),
            text: "Классная сцена, жду продолжения!".into(),
            likes: 14,
            liked_by_me: false,
            pinned: true,
            deleted: false,
            hidden: false,
            hidden_by: String::new(),
            moderated_at: String::new(),
            time: "2 дня назад".into(),
            created_at: "2026-12-16T10:00:00Z".into(),
            updated_at: "2026-12-16T10:00:00Z".into(),
            replies: 2,
            page: None,
        },
        MockComment {
            id: "c2".into(),
            author: "Аня".into(),
            author_id: "a2".into(),
            text: "Атмосфера как в старом кино.".into(),
            likes: 5,
            liked_by_me: false,
            pinned: false,
            deleted: false,
            hidden: false,
            hidden_by: String::new(),
            moderated_at: String::new(),
            time: "вчера".into(),
            created_at: "2026-12-17T12:30:00Z".into(),
            updated_at: "2026-12-17T12:30:00Z".into(),
            replies: 0,
            page: None,
        },
        MockComment {
            id: "c4".into(),
            author: "Игорь".into(),
            author_id: "i4".into(),
            text: "Спойлер: в конце трамвай уезжает в прошлое!".into(),
            likes: 1,
            liked_by_me: false,
            pinned: false,
            deleted: false,
            hidden: true,
            hidden_by: "Модератор".into(),
            moderated_at: "2026-12-17T18:00:00Z".into(),
            time: "вчера".into(),
            created_at: "2026-12-17T17:45:00Z".into(),
            updated_at: "2026-12-17T18:00:00Z".into(),
            replies: 0,
            page: None,
        },
        MockComment {
            id: "c3".into(),
            author: "Модератор".into(),
            author_id: "mod-1".into(),
            text: "Правила: без спама.".into(),
            likes: 0,
            liked_by_me: false,
            pinned: false,
            deleted: true,
            hidden: false,
            hidden_by: String::new(),
            moderated_at: String::new(),
            time: "3 дня назад".into(),
            created_at: "2026-12-15T08:00:00Z".into(),
            updated_at: "2026-12-15T08:00:00Z".into(),
            replies: 0,
            page: None,
        },
        MockComment {
            id: "c5".into(),
            author: "Кирилл".into(),
            author_id: "k1".into(),
            text: "На первой странице отличный кадр!".into(),
            likes: 3,
            liked_by_me: false,
            pinned: false,
            deleted: false,
            hidden: false,
            hidden_by: String::new(),
            moderated_at: String::new(),
            time: "вчера".into(),
            created_at: "2026-12-17T13:00:00Z".into(),
            updated_at: "2026-12-17T13:00:00Z".into(),
            replies: 0,
            page: Some(1),
        },
        MockComment {
            id: "c6".into(),
            author: "Аня".into(),
            author_id: "a2".into(),
            text: "Согласна, очень атмосферно.".into(),
            likes: 1,
            liked_by_me: false,
            pinned: false,
            deleted: false,
            hidden: false,
            hidden_by: String::new(),
            moderated_at: String::new(),
            time: "вчера".into(),
            created_at: "2026-12-17T13:10:00Z".into(),
            updated_at: "2026-12-17T13:10:00Z".into(),
            replies: 0,
            page: Some(1),
        },
        MockComment {
            id: "c7".into(),
            author: "Игорь".into(),
            author_id: "i4".into(),
            text: "Вторая страница — лучший разворот главы.".into(),
            likes: 2,
            liked_by_me: false,
            pinned: false,
            deleted: false,
            hidden: false,
            hidden_by: String::new(),
            moderated_at: String::new(),
            time: "вчера".into(),
            created_at: "2026-12-17T14:00:00Z".into(),
            updated_at: "2026-12-17T14:00:00Z".into(),
            replies: 0,
            page: Some(2),
        },
    ])
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let open_browser = args.iter().any(|a| a == "--open");
    let explicit_port = args
        .windows(2)
        .find(|w| w[0] == "--port")
        .and_then(|w| w[1].parse::<u16>().ok());

    let root = find_root();
    let dist = root.join("dist");
    let demo = root.join("demo");
    if !dist.join("index.html").is_file() {
        eprintln!("Не найден dist/index.html. Соберите проект: trunk build --release");
        std::process::exit(1);
    }

    let listener = match bind_listener(explicit_port.unwrap_or(4173)) {
        Ok((listener, port)) => {
            println!("Manga Rust Viewer — локальное демо");
            println!("  http://127.0.0.1:{port}/");
            println!("  Читалка:    http://127.0.0.1:{port}/index.html");
            println!("  Демо-меню:  http://127.0.0.1:{port}/demo/");
            println!("  Остановить: Ctrl+C");
            println!();
            (listener, port)
        }
        Err(err) => {
            eprintln!("Не удалось запустить локальный сервер: {err}");
            std::process::exit(1);
        }
    };
    let (listener, port) = listener;

    if open_browser {
        let url = format!("http://127.0.0.1:{port}/demo/");
        open_in_browser(&url);
    }

    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                let dist = dist.clone();
                let demo = demo.clone();
                thread::spawn(move || {
                    let _ = handle_client(stream, &dist, &demo);
                });
            }
            Err(err) => {
                eprintln!("Ошибка подключения: {err}");
            }
        }
    }
}

fn find_root() -> PathBuf {
    if let Ok(cwd) = env::current_dir() {
        if cwd.join("demo").is_dir() && cwd.join("dist").is_dir() {
            return cwd;
        }
    }
    if let Ok(exe) = env::current_exe() {
        for ancestor in exe.ancestors().skip(1) {
            if ancestor.join("demo").is_dir() && ancestor.join("dist").is_dir() {
                return ancestor.to_path_buf();
            }
        }
        if let Some(parent) = exe.parent() {
            return parent.to_path_buf();
        }
    }
    PathBuf::from(".")
}

fn bind_listener(base_port: u16) -> Result<(TcpListener, u16), String> {
    let mut last_err = String::new();
    for offset in 0..30u16 {
        let port = base_port.saturating_add(offset);
        match TcpListener::bind(("127.0.0.1", port)) {
            Ok(listener) => return Ok((listener, port)),
            Err(err) => last_err = err.to_string(),
        }
    }
    Err(last_err)
}

fn open_in_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("cmd").args(["/C", "start", "", url]).status();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).status();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(url).status();
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", unix)))]
    {
        let _ = url;
    }
}

fn handle_client(mut stream: TcpStream, dist: &Path, demo: &Path) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(8)));
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    let read = reader.read_line(&mut request_line)?;
    if read == 0 {
        return Ok(());
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("/");
    let mut header_lines: Vec<String> = Vec::new();
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        header_lines.push(line.trim_end().to_string());
    }
    let headers_joined = header_lines.join("\n");

    if handle_api(
        &mut stream,
        method,
        raw_target,
        &headers_joined,
        &mut reader,
    )? {
        return Ok(());
    }

    if method != "GET" && method != "HEAD" {
        return write_response(
            &mut stream,
            405,
            "Method Not Allowed",
            "text/plain; charset=utf-8",
            b"Method Not Allowed",
            method == "HEAD",
        );
    }
    let is_head = method == "HEAD";
    let path_only = raw_target.split('?').next().unwrap_or("/");
    let decoded = match percent_decode(path_only) {
        Some(value) => value,
        None => {
            return write_response(
                &mut stream,
                400,
                "Bad Request",
                "text/plain; charset=utf-8",
                b"Bad Request",
                is_head,
            );
        }
    };

    if decoded == "/" {
        let location = "/demo/";
        let body = b"Redirecting to /demo/";
        let headers = format!(
            "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(headers.as_bytes())?;
        stream.write_all(body)?;
        return Ok(());
    }
    if decoded == "/demo" {
        let headers = "HTTP/1.1 302 Found\r\nLocation: /demo/\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 0\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n";
        stream.write_all(headers.as_bytes())?;
        return Ok(());
    }
    if decoded == "/favicon.ico" {
        return write_response(&mut stream, 204, "No Content", "image/x-icon", b"", is_head);
    }

    let (base, rel) = if let Some(rest) = decoded.strip_prefix("/demo/") {
        (demo, rest)
    } else if decoded == "/demo/" {
        (demo, "index.html")
    } else if decoded.starts_with('/') {
        (dist, decoded.trim_start_matches('/'))
    } else {
        return write_response(
            &mut stream,
            400,
            "Bad Request",
            "text/plain; charset=utf-8",
            b"Bad Request",
            is_head,
        );
    };

    let relative = match sanitize_relative(rel) {
        Some(path) => path,
        None => {
            return write_response(
                &mut stream,
                403,
                "Forbidden",
                "text/plain; charset=utf-8",
                b"Forbidden",
                is_head,
            );
        }
    };
    let mut target = base.join(&relative);
    if target.is_dir() {
        target = target.join("index.html");
    }
    let canonical_base = match fs::canonicalize(base) {
        Ok(path) => path,
        Err(_) => {
            return write_response(
                &mut stream,
                404,
                "Not Found",
                "text/plain; charset=utf-8",
                b"Not Found",
                is_head,
            )
        }
    };
    let canonical_target = match fs::canonicalize(&target) {
        Ok(path) => path,
        Err(_) => {
            return write_response(
                &mut stream,
                404,
                "Not Found",
                "text/plain; charset=utf-8",
                b"Not Found",
                is_head,
            );
        }
    };
    if !canonical_target.starts_with(&canonical_base) || !canonical_target.is_file() {
        return write_response(
            &mut stream,
            403,
            "Forbidden",
            "text/plain; charset=utf-8",
            b"Forbidden",
            is_head,
        );
    }

    let mime = content_type(&canonical_target);
    let mut file = fs::File::open(&canonical_target)?;
    let mut body = Vec::new();
    file.read_to_end(&mut body)?;
    let cache = if mime.starts_with("image/") {
        "public, max-age=3600"
    } else {
        "no-cache"
    };
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: {cache}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    if !is_head {
        stream.write_all(&body)?;
    }
    Ok(())
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
    head_only: bool,
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    if !head_only {
        stream.write_all(body)?;
    }
    Ok(())
}

/// Прочитать тело запроса по Content-Length (до 1 МБ) и вернуть заголовки
/// как строку (для проверки Authorization при моке).
fn read_body(reader: &mut BufReader<TcpStream>, headers: &str) -> std::io::Result<Vec<u8>> {
    let mut len = 0usize;
    for line in headers.lines() {
        let line = line.trim_end_matches('\r').to_ascii_lowercase();
        if let Some(rest) = line.strip_prefix("content-length:") {
            if let Ok(v) = rest.trim().parse::<usize>() {
                len = v;
            }
        }
    }
    if len == 0 || len > 1_048_576 {
        return Ok(Vec::new());
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    Ok(body)
}

struct AuthUser {
    author_id: String,
    author: String,
    can_moderate: bool,
}

fn auth_user(headers: &str) -> AuthUser {
    for line in headers.lines() {
        let line = line.trim_end_matches('\r');
        let Some((name, raw_val)) = line.split_once(':') else {
            continue;
        };
        if !name.trim().eq_ignore_ascii_case("authorization") {
            continue;
        }
        let val = raw_val.trim();
        let bytes = val.as_bytes();
        if bytes.len() > 7 && bytes[..7].eq_ignore_ascii_case(b"bearer ") {
            let token = val[7..].trim();
            if token.is_empty() {
                break;
            }
            return match token {
                "demo-token" => AuthUser {
                    author_id: "me-1".into(),
                    author: "Ты".into(),
                    can_moderate: false,
                },
                "demo-kirill" => AuthUser {
                    author_id: "k1".into(),
                    author: "Кирилл".into(),
                    can_moderate: false,
                },
                "demo-mod" => AuthUser {
                    author_id: "mod-1".into(),
                    author: "Модератор".into(),
                    can_moderate: true,
                },
                _ => AuthUser {
                    author_id: format!("u-{token}"),
                    author: "Пользователь".into(),
                    can_moderate: false,
                },
            };
        }
    }
    AuthUser {
        author_id: String::new(),
        author: String::new(),
        can_moderate: false,
    }
}

/// Обработать запрос к мок-API комментариев. Возвращает true, если обработано.
fn handle_api(
    stream: &mut TcpStream,
    method: &str,
    raw_target: &str,
    headers: &str,
    reader: &mut BufReader<TcpStream>,
) -> std::io::Result<bool> {
    let path_only = raw_target.split('?').next().unwrap_or("/");
    if path_only != "/api/comments" && !path_only.starts_with("/api/comments/") {
        return Ok(false);
    }
    let is_head = method == "HEAD";
    let respond = |stream: &mut TcpStream, status: u16, reason: &str, val: &serde_json::Value| {
        let bytes = serde_json::to_vec(val).unwrap_or_default();
        write_response(
            stream,
            status,
            reason,
            "application/json; charset=utf-8",
            &bytes,
            is_head,
        )
    };
    let user = auth_user(headers);

    match method {
        "GET" => {
            let page_filter = match query_param(raw_target, "page") {
                None => None,
                Some(raw) => match raw.trim().parse::<usize>() {
                    Ok(page) if page >= 1 => Some(page),
                    _ => {
                        return respond(
                            stream,
                            400,
                            "Bad Request",
                            &serde_json::json!({ "ok": false, "error": { "code": "bad_request", "message": "Некорректный номер страницы" } }),
                        )
                        .map(|_| true)
                    }
                },
            };
            let store = COMMENTS.lock().unwrap();
            let mut page_count_map = std::collections::BTreeMap::<usize, usize>::new();
            let mut chapter_count = 0usize;
            for comment in store.iter().filter(|c| !c.deleted) {
                match comment.page {
                    Some(page) => *page_count_map.entry(page).or_insert(0) += 1,
                    None => chapter_count += 1,
                }
            }
            let mut page_counts = serde_json::Map::new();
            for (page, count) in page_count_map {
                page_counts.insert(page.to_string(), serde_json::Value::from(count));
            }
            let mut items: Vec<MockComment> = store
                .iter()
                .filter(|c| c.page == page_filter)
                .cloned()
                .map(|mut c| {
                    // Обычным читателям текст скрытого комментария по сети не отдаём.
                    if c.hidden && !user.can_moderate {
                        c.text.clear();
                    }
                    c
                })
                .collect();
            drop(store);
            items.sort_by_key(|c| !(c.pinned && !c.deleted && !c.hidden));
            let offset = query_param(raw_target, "cursor")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0);
            let limit = query_param(raw_target, "limit")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(3)
                .clamp(1, 50);
            let total = items.len();
            let start = offset.min(total);
            let end = start.saturating_add(limit).min(total);
            let page_items = items[start..end].to_vec();
            let next_cursor = (end < total).then(|| end.to_string());
            let payload = serde_json::json!({
                "ok": true,
                "data": {
                    "items": page_items,
                    "nextCursor": next_cursor,
                    "canModerate": user.can_moderate,
                    "supportsPages": true,
                    "pageCounts": page_counts,
                    "chapterCount": chapter_count
                }
            });
            respond(stream, 200, "OK", &payload)
        }
        "POST" => {
            let body = read_body(reader, headers)?;
            // POST /api/comments/{id}/report
            if let Some(raw_id) = path_only
                .strip_prefix("/api/comments/")
                .and_then(|s| s.strip_suffix("/report"))
                .filter(|s| !s.is_empty() && !s.contains('/'))
            {
                let Some(id) = percent_decode(raw_id) else {
                    return respond(
                        stream,
                        400,
                        "Bad Request",
                        &serde_json::json!({ "ok": false, "error": { "code": "bad_id", "message": "Некорректный ID" } }),
                    )
                    .map(|_| true);
                };
                let store = COMMENTS.lock().unwrap();
                let found = store.iter().find(|c| c.id == id).cloned();
                drop(store);
                return match found {
                    Some(c) if !c.deleted && !c.hidden => {
                        let reporter = if user.author.is_empty() {
                            "Гость"
                        } else {
                            user.author.as_str()
                        };
                        println!("[demo-server] жалоба на комментарий {id} от {reporter}");
                        respond(
                            stream,
                            200,
                            "OK",
                            &serde_json::json!({ "ok": true, "data": { "reported": true } }),
                        )
                        .map(|_| true)
                    }
                    Some(_) => respond(
                        stream,
                        400,
                        "Bad Request",
                        &serde_json::json!({ "ok": false, "error": { "code": "invalid_state", "message": "Нельзя пожаловаться на удалённый или скрытый комментарий" } }),
                    )
                    .map(|_| true),
                    None => respond(
                        stream,
                        404,
                        "Not Found",
                        &serde_json::json!({ "ok": false, "error": { "code": "not_found", "message": "Комментарий не найден" } }),
                    )
                    .map(|_| true),
                };
            }

            if path_only != "/api/comments" && path_only != "/api/comments/" {
                return respond(
                    stream,
                    404,
                    "Not Found",
                    &serde_json::json!({ "ok": false, "error": { "code": "not_found", "message": "Эндпоинт не найден" } }),
                )
                .map(|_| true);
            }

            let parsed: serde_json::Value = match serde_json::from_slice(&body) {
                Ok(v) => v,
                Err(_) => {
                    return respond(
                        stream,
                        400,
                        "Bad Request",
                        &serde_json::json!({ "ok": false, "error": { "code": "bad_json", "message": "Невалидный JSON" } }),
                    )
                    .map(|_| true);
                }
            };
            let text = parsed
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if text.is_empty() {
                return respond(
                    stream,
                    400,
                    "Bad Request",
                    &serde_json::json!({ "ok": false, "error": { "code": "empty", "message": "Пустой текст" } }),
                )
                .map(|_| true);
            }
            let author_id = if user.author_id.is_empty() {
                "guest-1".into()
            } else {
                user.author_id.clone()
            };
            let author = if user.author.is_empty() {
                "Гость".into()
            } else {
                user.author.clone()
            };
            let page = match parsed.get("page") {
                None | Some(serde_json::Value::Null) => None,
                Some(value) => match value.as_u64() {
                    Some(page) if page >= 1 => Some(page as usize),
                    _ => {
                        return respond(
                            stream,
                            400,
                            "Bad Request",
                            &serde_json::json!({ "ok": false, "error": { "code": "bad_request", "message": "Некорректный номер страницы" } }),
                        )
                        .map(|_| true)
                    }
                },
            };
            let mut store = COMMENTS.lock().unwrap();
            let next_id = store.len() + 1000;
            let comment = MockComment {
                id: format!("c{next_id}"),
                author,
                author_id,
                text,
                likes: 0,
                liked_by_me: false,
                pinned: false,
                deleted: false,
                hidden: false,
                hidden_by: String::new(),
                moderated_at: String::new(),
                time: "только что".into(),
                created_at: now_iso(),
                updated_at: now_iso(),
                replies: 0,
                page,
            };
            store.push(comment.clone());
            drop(store);
            let payload = serde_json::json!({
                "ok": true,
                "data": {
                    "comment": comment,
                    "canModerate": user.can_moderate
                }
            });
            respond(stream, 200, "OK", &payload)
        }
        "DELETE" => {
            let Some(raw_id) = path_only
                .strip_prefix("/api/comments/")
                .map(|s| s.trim_end_matches('/'))
                .filter(|s| !s.is_empty() && !s.contains('/'))
            else {
                return respond(
                    stream,
                    404,
                    "Not Found",
                    &serde_json::json!({ "ok": false, "error": { "code": "not_found", "message": "Эндпоинт не найден" } }),
                )
                .map(|_| true);
            };
            let Some(id) = percent_decode(raw_id) else {
                return respond(
                    stream,
                    400,
                    "Bad Request",
                    &serde_json::json!({ "ok": false, "error": { "code": "bad_id", "message": "Некорректный ID" } }),
                )
                .map(|_| true);
            };
            let mut store = COMMENTS.lock().unwrap();
            if let Some(idx) = store.iter().position(|c| c.id == id) {
                let is_owner =
                    !user.author_id.is_empty() && store[idx].author_id == user.author_id;
                if !user.can_moderate && !is_owner {
                    drop(store);
                    return respond(
                        stream,
                        403,
                        "Forbidden",
                        &serde_json::json!({ "ok": false, "error": { "code": "forbidden", "message": "Нет прав на удаление этого комментария" } }),
                    )
                    .map(|_| true);
                }
                store[idx].deleted = true;
                store[idx].pinned = false;
                store[idx].hidden = false;
                store[idx].liked_by_me = false;
                store[idx].updated_at = now_iso();
                drop(store);
                respond(
                    stream,
                    200,
                    "OK",
                    &serde_json::json!({ "ok": true, "data": {} }),
                )
            } else {
                drop(store);
                respond(
                    stream,
                    404,
                    "Not Found",
                    &serde_json::json!({ "ok": false, "error": { "code": "not_found", "message": "Комментарий не найден" } }),
                )
            }
        }
        "PUT" => {
            let Some((raw_id, action)) = path_only
                .strip_prefix("/api/comments/")
                .and_then(|s| s.rsplit_once('/'))
                .filter(|(id, act)| !id.is_empty() && !id.contains('/') && !act.is_empty())
            else {
                return respond(
                    stream,
                    404,
                    "Not Found",
                    &serde_json::json!({ "ok": false, "error": { "code": "not_found", "message": "Эндпоинт не найден" } }),
                )
                .map(|_| true);
            };
            let Some(id) = percent_decode(raw_id) else {
                return respond(
                    stream,
                    400,
                    "Bad Request",
                    &serde_json::json!({ "ok": false, "error": { "code": "bad_id", "message": "Некорректный ID" } }),
                )
                .map(|_| true);
            };
            match action {
                "like" => {
                    let mut store = COMMENTS.lock().unwrap();
                    if let Some(idx) = store.iter().position(|c| c.id == id) {
                        if store[idx].deleted || store[idx].hidden {
                            drop(store);
                            return respond(
                                stream,
                                400,
                                "Bad Request",
                                &serde_json::json!({ "ok": false, "error": { "code": "invalid_state", "message": "Нельзя оценить удалённый или скрытый комментарий" } }),
                            )
                            .map(|_| true);
                        }
                        store[idx].likes = if store[idx].liked_by_me {
                            store[idx].likes.saturating_sub(1)
                        } else {
                            store[idx].likes + 1
                        };
                        store[idx].liked_by_me = !store[idx].liked_by_me;
                        let likes = store[idx].likes;
                        let liked_by_me = store[idx].liked_by_me;
                        drop(store);
                        respond(
                            stream,
                            200,
                            "OK",
                            &serde_json::json!({ "ok": true, "data": { "likes": likes, "likedByMe": liked_by_me } }),
                        )
                    } else {
                        drop(store);
                        respond(
                            stream,
                            404,
                            "Not Found",
                            &serde_json::json!({ "ok": false, "error": { "code": "not_found", "message": "Комментарий не найден" } }),
                        )
                    }
                }
                "pin" => {
                    if !user.can_moderate {
                        return respond(
                            stream,
                            403,
                            "Forbidden",
                            &serde_json::json!({ "ok": false, "error": { "code": "forbidden", "message": "Закреплять комментарии может только модератор" } }),
                        )
                        .map(|_| true);
                    }
                    let mut store = COMMENTS.lock().unwrap();
                    if let Some(idx) = store.iter().position(|c| c.id == id) {
                        if store[idx].deleted || store[idx].hidden {
                            drop(store);
                            return respond(
                                stream,
                                400,
                                "Bad Request",
                                &serde_json::json!({ "ok": false, "error": { "code": "invalid_state", "message": "Нельзя закрепить удалённый или скрытый комментарий" } }),
                            )
                            .map(|_| true);
                        }
                        store[idx].pinned = !store[idx].pinned;
                        store[idx].updated_at = now_iso();
                        let pinned = store[idx].pinned;
                        drop(store);
                        respond(
                            stream,
                            200,
                            "OK",
                            &serde_json::json!({ "ok": true, "data": { "pinned": pinned } }),
                        )
                    } else {
                        drop(store);
                        respond(
                            stream,
                            404,
                            "Not Found",
                            &serde_json::json!({ "ok": false, "error": { "code": "not_found", "message": "Комментарий не найден" } }),
                        )
                    }
                }
                "hide" => {
                    if !user.can_moderate {
                        return respond(
                            stream,
                            403,
                            "Forbidden",
                            &serde_json::json!({ "ok": false, "error": { "code": "forbidden", "message": "Скрывать комментарии может только модератор" } }),
                        )
                        .map(|_| true);
                    }
                    let mut store = COMMENTS.lock().unwrap();
                    if let Some(idx) = store.iter().position(|c| c.id == id) {
                        if store[idx].deleted {
                            drop(store);
                            return respond(
                                stream,
                                400,
                                "Bad Request",
                                &serde_json::json!({ "ok": false, "error": { "code": "invalid_state", "message": "Комментарий уже удалён" } }),
                            )
                            .map(|_| true);
                        }
                        let ts = now_iso();
                        store[idx].hidden = true;
                        store[idx].pinned = false;
                        store[idx].hidden_by = user.author.clone();
                        store[idx].moderated_at = ts.clone();
                        store[idx].updated_at = ts.clone();
                        drop(store);
                        respond(
                            stream,
                            200,
                            "OK",
                            &serde_json::json!({
                                "ok": true,
                                "data": {
                                    "hidden": true,
                                    "hiddenBy": user.author,
                                    "moderatedAt": ts
                                }
                            }),
                        )
                    } else {
                        drop(store);
                        respond(
                            stream,
                            404,
                            "Not Found",
                            &serde_json::json!({ "ok": false, "error": { "code": "not_found", "message": "Комментарий не найден" } }),
                        )
                    }
                }
                "restore" => {
                    if !user.can_moderate {
                        return respond(
                            stream,
                            403,
                            "Forbidden",
                            &serde_json::json!({ "ok": false, "error": { "code": "forbidden", "message": "Восстанавливать комментарии может только модератор" } }),
                        )
                        .map(|_| true);
                    }
                    let mut store = COMMENTS.lock().unwrap();
                    if let Some(idx) = store.iter().position(|c| c.id == id) {
                        if store[idx].deleted {
                            drop(store);
                            return respond(
                                stream,
                                400,
                                "Bad Request",
                                &serde_json::json!({ "ok": false, "error": { "code": "invalid_state", "message": "Удалённый комментарий нельзя восстановить" } }),
                            )
                            .map(|_| true);
                        }
                        let ts = now_iso();
                        store[idx].hidden = false;
                        store[idx].hidden_by.clear();
                        store[idx].moderated_at = ts.clone();
                        store[idx].updated_at = ts.clone();
                        drop(store);
                        respond(
                            stream,
                            200,
                            "OK",
                            &serde_json::json!({
                                "ok": true,
                                "data": {
                                    "hidden": false,
                                    "moderatedAt": ts
                                }
                            }),
                        )
                    } else {
                        drop(store);
                        respond(
                            stream,
                            404,
                            "Not Found",
                            &serde_json::json!({ "ok": false, "error": { "code": "not_found", "message": "Комментарий не найден" } }),
                        )
                    }
                }
                _ => respond(
                    stream,
                    404,
                    "Not Found",
                    &serde_json::json!({ "ok": false, "error": { "code": "not_found", "message": "Эндпоинт не найден" } }),
                ),
            }
        }
        _ => respond(
            stream,
            405,
            "Method Not Allowed",
            &serde_json::json!({ "ok": false, "error": { "code": "method", "message": "Метод не поддерживается" } }),
        ),
    }
    .map(|_| true)
}

fn query_param(raw_target: &str, key: &str) -> Option<String> {
    let query = raw_target.split_once('?')?.1;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return percent_decode(&v.replace('+', " "));
        }
    }
    None
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_val(bytes[i + 1])?;
            let lo = hex_val(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    if out.contains(&0) || out.contains(&b'\\') {
        return None;
    }
    String::from_utf8(out).ok()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn sanitize_relative(rel: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in Path::new(rel).components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

fn content_type(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "txt" | "md" => "text/plain; charset=utf-8",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}
