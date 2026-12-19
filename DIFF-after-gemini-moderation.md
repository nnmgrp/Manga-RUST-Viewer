# Diff после патча модерации (Gemini)

Патч модерации от Gemini (`COMMENTS-CONTRACT.md`, `manifest.rs`, `icons.rs`, `app/mod.rs`, `app/render.rs`, `app/comments.rs`, `style.css`, `tools/demo-server/src/main.rs`) применён полностью. Ниже — всё, что изменено **после него** (включая две правки, внесённые при применении по договорённости: безопасный `auth_user` и реальная UTC-строка в `now_iso`).

Все изменения собраны и проверены: `cargo fmt --all`, `cargo check --workspace`, `cargo check -p manga-reader --target wasm32-unknown-unknown` — чисто; `trunk build --release`, `embed-loader` — ок; живой смоук в браузере пройден.

## Сводка изменённых файлов

| Файл | Что изменено после патча Gemini |
| --- | --- |
| `crates/manga-reader/src/app/nav.rs` | ввод в поле (`composed_path()`) не перехватывается навигацией; `[contenteditable]:not([contenteditable="false"])` |
| `crates/manga-reader/src/app/mod.rs` | Enter/Shift+Enter, возврат фокуса читалке (`preventScroll`), устранение перезагрузки по Enter, проверка токенов в ветке `comments` off→open |
| `crates/manga-reader/src/style.css` | `white-space: pre-wrap` для `.comment-text` |
| `demo/embed-api-example.html` | переключатель «Ты / Модератор» и индикатор роли; синхронизация при загрузке и на `pageshow` |
| `demo/index.html` | карточка «Пример с API и модерацией» (`.card.full`) |
| `tools/demo-server/src/main.rs` | безопасный `auth_user`, реальная UTC-строка в `now_iso` |
| `CHANGES.md` | дополнения к разделу 11 «Модерация комментариев» |

---

## 1. `crates/manga-reader/src/app/nav.rs` — ввод в поле не перехватывается навигацией

**Проблема:** слушатель `keydown` висит на `window`, а события из Shadow DOM ретаргетируются к хосту `<manga-reader>` (`ev.target()` = хост, не `textarea`). Проверка «цель — поле ввода» не срабатывала, и пробел/стрелки при наборе комментария перелистывали страницы (плюс `prevent_default` не давал напечатать пробел).

```diff
     pub fn on_key_down(&mut self, ev: &KeyboardEvent) {
         if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
             return;
         }
-        if let Some(target) = ev.target() {
-            if target_inside(
-                Some(&target),
-                "input, textarea, select, [contenteditable=\"true\"]",
-            ) {
-                return;
-            }
-        }
+        if event_in_typing_field(ev) {
+            return;
+        }
         if !self.keyboard_active() {
             return;
         }
```

Добавлено в конец файла:

```rust
const TYPING_SELECTOR: &str =
    "input, textarea, select, [contenteditable]:not([contenteditable=\"false\"])";

/// Событие пришло из поля ввода? Слушатель keydown висит на `window`, а события
/// из Shadow DOM ретаргетируются к хосту `<manga-reader>`, поэтому `ev.target()`
/// не показывает textarea — проверяем `composed_path()` (реальный путь события).
fn event_in_typing_field(ev: &KeyboardEvent) -> bool {
    if let Some(target) = ev.target() {
        if target_inside(Some(&target), TYPING_SELECTOR) {
            return true;
        }
    }
    let path = ev.composed_path();
    for i in 0..path.length() {
        let item = path.get(i);
        let Some(el) = item.dyn_ref::<web_sys::Element>() else {
            continue;
        };
        if el.closest(TYPING_SELECTOR).ok().flatten().is_some() {
            return true;
        }
    }
    false
}
```

---

## 2. `crates/manga-reader/src/app/mod.rs` — Enter/Shift+Enter и возврат фокуса

### 2.1 Enter отправляет, Shift+Enter — новая строка

Тело submit-обработчика вынесено в общую функцию `submit_comment: Rc<dyn Fn()>`. Её вызывают и `submit`-обработчик формы (кнопка отправки), и `keydown`-обработчик текстового поля по Enter. `Shift+Enter` не перехватывается — браузер вставляет перенос строки. Ниже — фрагмент с сокращениями (тело замыкания — прежняя логика отправки, строки 1629–1743):

```rust
        let submit_comment: Rc<dyn Fn()> = {
            let rc = rc.clone();
            let input = input_for_form.clone();
            Rc::new(move || {
                // прежнее тело submit-обработчика без изменений
                let value = input.value().trim().to_string();
                if value.is_empty() {
                    return;
                }
                // ... проверки comments_sending / comments_api, POST, разбор ответа ...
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
```

> Примечание: первая версия Enter-обработчика диспатчила синтетическое `Event::new("submit")` на форме. Событие не `cancelable`, поэтому `prevent_default()` в submit-обработчике не срабатывал, и в части браузеров это приводило к нативной отправке формы и перезагрузке страницы. Итоговое решение — прямой вызов `submit_comment()` без синтетического события.

### 2.2 После успешной отправки фокус возвращается читалке (если поле ещё в фокусе)

```rust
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
```

Вспомогательная функция рядом с `js_object` (`FocusOptions` в web-sys не подключён, поэтому options передаются через `Reflect`):

```rust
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
```

### 2.3 Ветка `comments` off→open для статического `commentsUrl` — проверка токенов

Добавлены `load_token`/`comments_req_token` (как в `start_manifest_load` и `spawn_comments_load`), чтобы поздний ответ не применился после смены главы/токена или повторного переключения:

```rust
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
```

---

## 3. `crates/manga-reader/src/style.css` — переносы строк в комментариях

**Проблема:** текст комментария с `\n` отображался в одну строку — CSS `white-space: normal` схлопывал переносы.

```diff
 .comment-text {
   margin-top: 5px;
   color: var(--text);
   font-size: 13px;
   line-height: 1.5;
+  white-space: pre-wrap;
   overflow-wrap: anywhere;
 }
```

---

## 4. `demo/embed-api-example.html` — переключатель «Ты / Модератор» и индикатор роли

Добавлен переключатель ролей (радио-пилюли), который меняет у `<manga-reader>` атрибуты `comments-token` и `comments-me`, и строка-индикатор текущей роли.

CSS (после `p.note`, строки 46–55):

```css
    .role-switch { display: inline-flex; align-items: center; gap: 4px; margin-top: 16px; padding: 4px; border: 1px solid var(--border); border-radius: 999px; background: var(--panel); }
    .role-switch .role-label { padding: 0 10px 0 12px; color: var(--muted); font-size: 13px; }
    .role-switch input { position: absolute; width: 1px; height: 1px; opacity: 0; pointer-events: none; }
    .role-switch label { cursor: pointer; padding: 6px 14px; border-radius: 999px; color: var(--muted); font-size: 13px; font-weight: 650; user-select: none; transition: background-color .15s, color .15s; }
    .role-switch label:hover { color: var(--text); }
    .role-switch input:checked + label { background: var(--accent); color: #fff; }
    .role-switch input:focus-visible + label { outline: 2px solid var(--accent); outline-offset: 2px; }
    .role-status { margin-top: 10px; color: var(--muted); font-size: 13px; }
    .role-status strong { color: var(--text); font-weight: 700; }
    .role-status.mod strong { color: var(--accent); }
```

Разметка (после `</header>`):

```html
    <div class="role-switch" role="group" aria-label="Пользователь для проверки комментариев">
      <span class="role-label">Пользователь:</span>
      <input type="radio" name="demo-role" id="role-user" autocomplete="off" checked>
      <label for="role-user">Ты</label>
      <input type="radio" name="demo-role" id="role-mod" autocomplete="off">
      <label for="role-mod">Модератор</label>
    </div>
    <div class="role-status" id="role-status" aria-live="polite"></div>
```

Скрипт (после `<script type="module" src="/embed.js"></script>`):

```html
  <script>
    (function () {
      const reader = document.getElementById('reader');
      if (!reader) return;
      const user = document.getElementById('role-user');
      const mod = document.getElementById('role-mod');
      const status = document.getElementById('role-status');
      function renderStatus(moderator) {
        if (!status) return;
        status.classList.toggle('mod', moderator);
        if (moderator) {
          status.innerHTML = '<strong>Сейчас: Модератор</strong> — <code>canModerate: true</code>: в меню «⋮» у любых комментариев доступны «Закрепить/Открепить», «Скрыть/Восстановить» и «Удалить».';
        } else {
          status.innerHTML = '<strong>Сейчас: Ты</strong> — обычный пользователь: можно писать, лайкать, жаловаться и удалять свои комментарии.';
        }
      }
      function applyRole() {
        if (mod.checked) {
          reader.setAttribute('comments-token', 'demo-mod');
          reader.setAttribute('comments-me', 'mod-1');
        } else {
          reader.setAttribute('comments-token', 'demo-token');
          reader.setAttribute('comments-me', 'me-1');
        }
        renderStatus(mod.checked);
      }
      user.addEventListener('change', applyRole);
      mod.addEventListener('change', applyRole);
      window.addEventListener('pageshow', applyRole);
      applyRole();
    })();
  </script>
```

Инициализация — `applyRole()`, а не `renderStatus(mod.checked)`. Браузер может восстановить выбранный радиопункт после возврата на страницу (Firefox — после F5, Chrome — при навигации «назад») уже после выполнения скрипта, поэтому у радиокнопок стоит `autocomplete="off"`, а `pageshow` повторно применяет роль — атрибуты читалки и индикатор не расходятся с переключателем.

Также обновлён вводный абзац про доступные действия и добавлен токен в список:

```html
      <li><code>demo-mod</code> → «Модератор» (id <code>mod-1</code>, <code>canModerate: true</code>) — закрепление, скрытие/восстановление, удаление чужих</li>
```

---

## 5. `demo/index.html` — карточка «Пример с API и модерацией»

CSS:

```diff
     .card.wide { grid-column: span 6; }
     .card.feature { grid-column: span 4; }
+    .card.full { grid-column: span 12; }
```

Новая секция (перед `<div class="note">`):

```html
    <div class="section-head">
      <h2>Комментарии и модерация</h2>
      <p>Пример встройки с собственной системой комментариев: отправка, лайки, удаление и модерация через API.</p>
    </div>

    <div class="grid">
      <article class="card full">
        <div class="card-top">
          <span class="badge neutral">commentsApi · мок-сервер</span>
          <span class="icon" aria-hidden="true"><svg viewBox="0 0 24 24"><path d="M21 11.5a8.4 8.4 0 0 1-8.5 8.3H8l-5 2 1.4-4.2A8.2 8.2 0 0 1 3.5 12 8.4 8.4 0 0 1 12 3.5a8.4 8.4 0 0 1 9 8z"/></svg></span>
        </div>
        <h2>Пример с API и модерацией</h2>
        <p>Отправка комментариев, лайки, удаление своих и модерация: закрепление, скрытие и восстановление, удаление чужих. На странице есть переключатель «Ты / Модератор» — он меняет <code>comments-token</code> и <code>comments-me</code>.</p>
        <pre>&lt;manga-reader
  manifest="/api/chapters/42/manifest.json"
  comments="open"
  comments-api="/api/comments"
  comments-token="session-token-из-хоста"
  comments-me="author-id-текущего-пользователя"&gt;&lt;/manga-reader&gt;</pre>
        <div class="card-actions">
          <a class="btn primary" href="/demo/embed-api-example.html">Открыть пример с API и модерацией</a>
        </div>
      </article>
    </div>
```

---

## 6. `tools/demo-server/src/main.rs` — правки при применении патча

### 6.1 `auth_user` — безопасное сравнение `Authorization: Bearer` (без байтового среза)

```diff
-        let val = raw_val.trim();
-        if val.len() > 7 && val[..7].eq_ignore_ascii_case("bearer ") {
-            let token = val[7..].trim();
+        let val = raw_val.trim();
+        let bytes = val.as_bytes();
+        if bytes.len() > 7 && bytes[..7].eq_ignore_ascii_case(b"bearer ") {
+            let token = val[7..].trim();
```

### 6.2 `now_iso` — реальная UTC-строка ISO 8601

```rust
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
```

---

## 7. `CHANGES.md`

В раздел 11 «Модерация комментариев» добавлены пункты (строки 313–343):

```markdown
- `demo-server`: `AuthUser` + `auth_user` (безопасное сравнение Bearer без
  байтового среза), `demo-mod` → «Модератор» (`mod-1`, canModerate: true);
  ...
  `now_iso()` — реальная UTC-строка ISO 8601.
- Демо: `demo/embed-api-example.html` — добавлены токены `demo-mod`/`mod-1`
  и переключатель «Ты / Модератор» (меняет `comments-token` и `comments-me`);
  `demo/index.html` — карточка «Пример с API и модерацией» со ссылкой на него.
- Клавиатура: `on_key_down` проверяет `composed_path()` — ввод в
  `input`/`textarea`/`select`/`contenteditable` (в т.ч. в Shadow DOM) больше
  не перехватывается навигацией: пробел и стрелки печатаются/двигают курсор,
  страницы не листаются. После успешной отправки комментария textarea теряет
  фокус, а хост получает его — управление читалкой с клавиатуры возвращается.
- Поле комментария: Enter — отправить, Shift+Enter — новая строка (Enter с
  пустым полем не вставляет перенос; после отправки фокус возвращается
  читалке). Отправка по Enter вызывает общую логику отправки напрямую, без
  синтетического `submit`-события: в части браузеров его диспатч приводил к
  нативной перезагрузке формы. Отображение комментариев сохраняет переносы
  строк: `.comment-text { white-space: pre-wrap; }`. Под переключателем ролей на
  `embed-api-example.html` добавлен видимый индикатор: «Сейчас: Ты —
  обычный пользователь…» / «Сейчас: Модератор — canModerate: true…».
- Ветка `comments` off→open для статического `commentsUrl` проверяет
  `load_token` и `comments_req_token` перед `apply_comments` — как в
  `start_manifest_load` и `spawn_comments_load`.
```

---

## Проверка

- `cargo fmt --all`, `cargo check --workspace`, `cargo check -p manga-reader --target wasm32-unknown-unknown` — без ошибок/предупреждений.
- `trunk build --release`, `cargo run --quiet --release -p embed-loader -- dist` — `dist\embed.js` обновлён.
- Браузер (demo/embed-api-example.html): пробел/стрелки в `textarea` печатаются и не листают страницы; Enter отправляет комментарий без перезагрузки (страница остаётся живой, поле очищается, фокус возвращается на `<manga-reader>`); Shift+Enter не отменяется и вставляет перенос; многострочный комментарий отображается с переносами (`white-space: pre-wrap`); переключатель «Ты / Модератор» меняет `comments-token`/`comments-me`, индикатор роли обновляется; меню «⋮» отличается по ролям; консоль чистая.
- Правки по замечаниям ревью (повторный прогон):
  - Enter при сфокусированном `textarea`: после ответа поле очищено, карточек 13→14, `document.activeElement === <manga-reader>`, `shadow.activeElement === null`.
  - Enter с переводом фокуса на поле хост-страницы сразу после нажатия: комментарий отправлен (карточек 14→15), фокус остался на чужом поле — не перехвачен.
  - Переключатель ролей: выбор «Модератор» → `demo-mod`/`mod-1`, «Сейчас: Модератор…»; после перехода на `/demo/` и возврата «назад» состояние переключателя, `comments-token`/`comments-me` и индикатор согласованы (`demo-token` ↔ «Сейчас: Ты…»).
  - Селектор `input, textarea, select, [contenteditable]:not([contenteditable="false"])`: голый `contenteditable`, `""`, `true`, `plaintext-only` — совпадение; `false` и отсутствие атрибута — нет.
  - `auth_user`: `if token.is_empty() { break; }` после `let token = val[7..].trim();` на месте (`tools/demo-server/src/main.rs`, строки 465–470).
  - Ветка `comments` off→open для статического `commentsUrl` проверена чтением кода и сборкой (живой смоук не проводился).
  - Консоль чистая.
