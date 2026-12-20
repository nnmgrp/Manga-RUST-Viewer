# Изменения Manga-RUST-Viewer (v0.2.2 → v0.2.3)

Дата: 2026-12-19. Все пункты проверены компиляцией (`cargo check --workspace`, 0 предупреждений),
полной сборкой (`trunk build --release`, `embed-loader`) и живым смоук-тестом в браузере.

## Часть 1. Фиксы после ревью v0.2.2

### F1. Фокус клавиатуры без прокрутки страницы хоста

- `apply_manifest()` вызывает `focus_host_if_safe()` сразу после `reveal_chrome_after_manifest()`;
  из `reveal_chrome_after_manifest()` вызов убран (ранний `return` при не-overlay больше не
  обрезает возврат фокуса в `chrome="pinned"` и на узких экранах `layout-flow`).
- `focus_host_if_safe()` использует `FocusOptions { preventScroll: true }` и
  `focus_with_options` (в `web-sys` подключена фича `FocusOptions`).

### F2. Порядок инициализации и фолбэк аватарок

- `apply_avatar_fallback(avatar, author)` — свободная функция (не метод `&mut self`).
- В `render_comments_list()` атрибуты `alt`, `referrerpolicy="no-referrer"`, `loading="lazy"`
  и слушатель `error` вешаются строго до `img.set_src(&url)`; в колбэке фолбэк вызывается
  напрямую без `try_borrow_mut()`, `set_inner_html("")` сам удаляет битый `<img>`.

### F3. Разрыв Rc-цикла в таймере шапки и удаление дублей

- `schedule_chrome_hide_delay()` передаёт в `TimeoutGuard` слабую ссылку (`self_ref.clone()`)
  и поднимает её через `weak.upgrade()`.
- Удалены дублирующие `on_chrome_header_enter` / `on_chrome_header_leave` и их слушатели
  на `refs.top` (покрыты `pointermove` / `pointerleave` на `.mr-app`); неиспользуемые
  `show_chrome_for_hover` и `DomRefs.top` удалены.

### F4. Настоящая блокировка кнопок «Верхняя панель» в режиме Double

- В `refresh_controls()` кнопкам `chrome_opts` в Double выставляется реальный `disabled=""`
  (в остальных режимах снимается); `set_chrome_mode_user()` делает ранний выход в Double.
- CSS: `.seg-btn:disabled { opacity: .45; cursor: not-allowed; pointer-events: none; }`.

### F5. Изоляция `--mrv-*` по темам

- `[data-theme="dark"]` и `@media (prefers-color-scheme: dark) { .mr-root[data-theme="auto"] }`
  читают только `var(--mrv-dark-*, …)`; `[data-theme="sepia"]` — `var(--mrv-sepia-*, …)`;
  `[data-theme="amoled"]` — `var(--mrv-amoled-*, …)`.
- Акцентные переменные (`--accent`, `--accent-strong`, `--accent-soft`, `--accent-contrast`)
  сохраняют фолбэк на общий `--mrv-accent*` во всех темах. Светлые `--mrv-bg` / `--mrv-text`
  больше не перекрашивают Dark/Sepia/AMOLED.

## Часть 2. Новые возможности v0.2.3

### B1. Счётчик и переход на страницу в левом нижнем углу

- Счётчик страниц убран из `.mr-top`; в `.mr-stage` добавлен `.page-jump-wrap` с кнопкой
  `.page-jump` и поповером `.page-jump-pop` (поле номера + `/ total`, кнопка «Перейти»,
  ползунок с живым переходом, сетка номеров 5 колонок с подсветкой активной и прокруткой
  к ней). Скрывается при `total_pages() == 0`, загрузке, ошибке и экране конца главы.
- Кнопка расширена `padding: 5px 10px`; `.page-jump-face` без рамки/фона, `color: var(--jump-color, var(--text))`,
  `opacity: 0.9`, `letter-spacing: 0.04em`, чёткий контур `-webkit-text-stroke: 2px var(--jump-halo, var(--stage))`
  (`paint-order: stroke fill`, без `text-shadow`), при наведении/фокусе/открытии — капсула на `--nav-bg`
  с `color: var(--text)` и `stroke: 0`. При кастомном фоне сцены задаётся
  `--jump-halo: color-mix(in srgb, var(--stage) 82%, transparent)`.
- `pointerdown`/`click` внутри `.page-jump-wrap`/`.page-jump-pop` вызывают `stop_propagation()`;
  закрытие — по клику вне, `Esc` (в т.ч. из поля ввода) и выбору номера в сетке; после закрытия
  `focus_host_if_safe()`. Переход: `go_to_page(idx)` — Single/Feed/Double через разворот с нужной
  страницей.

### B2. Капсула глав `‹ Глава N ›` и горячие клавиши `[` / `]`

- В `.tb-left` бейдж главы и отдельная кнопка ≡ заменены капсулой `.chapter-capsule`:
  `‹` (`.ch-nav-prev`), центральная `.chapters-toggle` с текстом `chapterLabel` и иконкой списка,
  `›` (`.ch-nav-next`). При `chapters.len() < 2` стрелки скрыты; на первой/последней главе —
  `disabled`. Центральная кнопка без списка глав показывает только подпись.
- `chapters.rs`: `prev_chapter(&self) -> Option<ChapterEntry>` и `open_prev_chapter()`
  симметрично `next_chapter()`; `refresh_chapters_ui()` обновляет состояние капсулы.
- В `on_key_down` добавлены `[` (предыдущая глава) и `]` (следующая) вне полей ввода и без
  модификаторов; на узкой ширине подпись капсулы обрезается по `text-overflow: ellipsis`.

### B3. Настройки в стиле Zen: ⚙ → «Оформление», яркость и ширина ленты

- Основной экран `.sp-main`: «Тема» снова 3 кнопки (Авто, Светлая, Тёмная) и кнопка-шестерёнка
  `.sp-appearance-btn` с акцентной точкой `.has-custom` (сепия/AMOLED, кастомный фон сцены,
  яркость < 100%); секция «Ширина ленты» (720px / 960px / 100%) видна только в режиме ленты и
  задаёт `--feed-max-w` для `.feed-track` / `.feed-end-page`.
- Вложенный экран `.sp-appearance` внутри того же `.settings-pop` (кнопка «← Оформление»,
  сброс на `.sp-main` при закрытии поповера): переключатель Сепия / AMOLED; фон сцены — цвет
  `<input type="color">` + строго валидируемый hex `#RRGGBB`, сетка 8 градиентов
  (midnight, ocean, forest, plum, amber, slate, graphite, crimson) + «По умолчанию», ползунок
  интенсивности 0–100% (шаг 5); яркость страниц 60–100% (шаг 5, `--page-brightness` →
  `filter: brightness()` только у `.single-img`, `.spread-img`, `.feed-img`); кнопка
  «Сбросить оформление».
- Фон сцены реализован через `.mr-stage::before` (`--stage-custom`, `--stage-custom-alpha`),
  содержимое сцены выше (`z-index: 1`).
- `settings.rs`: новые поля `stageBg` (`"preset:<id>"` / `"#rrggbb"`), `stageBgAlpha` (0–100),
  `pageBrightness` (60–100), `feedWidth` (`narrow` | `standard` | `full`) с `#[serde(default)]`.

### B4. Чистка панели комментариев в API-режиме

- При `page_tab_hidden` (API-комментарии или Flow в ленте) скрывается весь контейнер `.cp-tabs`.
- Пустое состояние вкладки «К главе» при скрытой вкладке «К странице» выводит текст
  «Пока нет комментариев к этой главе. Будьте первым!».

## Версия и документация

- Версия пакета `manga-reader` — `0.2.3`.
- README: атрибуты `chrome` и `theme` (`sepia`, `amoled`), таблица `--mrv-*` с разделением
  на `--mrv-dark-*` / `--mrv-sepia-*` / `--mrv-amoled-*`, горячие клавиши `[` / `]`,
  переход к странице.

## Дополнение к v0.2.3 (2026-12-20)

- Бесшовный стык разворота: `.spread` без зазора, тень через `filter: drop-shadow(...)`,
  у `.spread-img` убраны скругление и собственная тень; шов между страницами пары
  компенсирован с учётом направления (в RTL — с левой стороны).
- Переключатель «Обложка отдельно» на главном экране настроек (под «Шириной ленты»,
  только в режиме разворота) пересобирает `spreads` на лету и остаётся на текущей странице.
- Лёгкая тонировка интерфейса от фона сцены: класс `has-stage-bg` (в т.ч. из
  `apply_appearance()`) и подложка `.mr-app::before` с `opacity: calc(var(--stage-custom-alpha, 0) * 0.15)`;
  шапка и закреплённая панель комментариев приоткрываются через `color-mix` (86%), floating/bottom —
  плотнее (92%), у закреплённой карточки комментариев `backdrop-filter` отключён, `.settings-pop`
  остаётся на `--panel-solid`; без SVG-шума и лишнего blur.
- Симметричные отступы 1:1 с уменьшенными вертикальными полями: `.spread-layer` `3px 18px`
  и `.fit-height .single-canvas` `3px 18px` (на узких экранах `.spread-layer` `3px 8px`,
  `.fit-height .single-canvas` `3px 10px`), `.single-img`/`.spread-img` — `max-height: 100%`,
  `.double-hint` абсолютна и не сдвигает разворот.
- Панель комментариев — скруглённая карточка без обрезания `.cp-compose`: `border-radius: 18px`,
  `border: 1px solid var(--border-strong)`, `box-shadow: var(--shadow-lg)`, `overflow: hidden`.
  Внешние отступы: `pinned` и `auto` на десктопе (`align-self: stretch`, `box-sizing: border-box`,
  `height: auto`) — `margin-top/right/bottom: 12px`, под показанной шапкой
  `margin-top: calc(var(--chrome-h) + 12px)`; `floating` — исходные 14px (`top/right/bottom`),
  `auto` 720–1099 — 12px. У `pinned`/`auto`-колонки `backdrop-filter: none`, у `floating` и
  `auto`-карточки сохранён blur; `bottom` не менялся. Переменная `--chrome-h` (63px; 100px при
  ширине ≤760px; 98px при ≤560px) управляет только `margin-top`/`top` с кривыми 0.28s (показ)
  и 0.7s (скрытие), внутренний flex-каркас (`cp-scroll`: `flex: 1 1 auto; min-height: 0;
  overflow-y: auto`, `.cp-compose`: `flex-shrink: 0`) держит поле ввода внутри карточки.
  Появление — `@keyframes comments-card-in` (`opacity 0→1`, `translateX(12px)→0`, 0.2s ease-out),
  в `prefers-reduced-motion` переходы и анимация отключены.
- Защита шапки от наведения на комментарии: `on_chrome_pointer_move` использует
  `event_path_inside()` через `composed_path()` + `closest()` (учёт Shadow DOM); при
  `y > 18px` от верха `.mr-app` события внутри `.comments-panel` не показывают `.mr-top`
  (наведение на «Комментарии», ✕ и вкладки не уводит шапку), а верхняя полоса `y <= 18px`
  (зазор и край над карточкой) вызывает шапку так же, как над сценой; над видимой `.mr-top`
  шапка удерживается открытой.
- Шкала прогресса `progress="bottom|top"`: атрибут → `localStorage` → `bottom`, поле
  `progress` в `StoredSettings`, ветка в `on_attribute_changed`, переключатель «Шкала прогресса»
  в «Оформлении»; трек перенесён из `.mr-top` в `.mr-stage`, `pointer-events: none`,
  `height: 3px`, `z-index: 24`, трек `rgba(128, 128, 128, 0.22)` (при `has-stage-bg` —
  `color-mix(in srgb, var(--text) 14%, transparent)`), заливка `var(--accent)` с `opacity: 0.9`;
  в `progress-top` в overlay сдвигается на `--chrome-h` вместе с шапкой.
- Комментарии API «К странице» (`COMMENTS-CONTRACT.md`): опциональные `page` в `GET`/`POST` и
  модели `Comment`, `supportsPages`, `pageCounts` (`{"1": n}`), `chapterCount`, `400 bad_request`
  на невалидный `page`; первый GET по главе идёт без `page`, при `supportsPages: true` вкладка
  «К странице» включается автоматически (иначе поведение v0.2.3 «только к главе»).
  Клиент: поля `comments_supports_pages`, `comments_page_counts`, `comments_chapter_count`,
  `comments_loaded_scope`, `comments_debounce_timer`; загрузка по скоупу с дебаунсом 280 мс при
  листании (только при открытой панели), сброс списка/курсора и инкремент `comments_req_token`
  при смене главы/скоупа/токена, проверка токена и `chapter_id` в ответах, `POST` с `page` и
  обновлением счётчиков, уменьшение счётчиков при `DELETE`, бейдж по `chapterCount + pageCounts`.
  `demo-server`: фильтр `page`, валидация, `supportsPages`/`pageCounts`/`chapterCount`, стартовые
  комментарии к страницам 1 и 2. README обновлён.
- Анти-заикание разворота: поля `spread_anim_token`, `spread_animating`, `last_spread_nav_ms`
  (`performance.now()`); `spread_index` и `current_page` обновляются синхронно до анимации;
  токен инкрементируется при перелистывании, смене главы, пересборке `spreads` и в
  `reset_spread_layers()` и проверяется в `TimeoutGuard` (через `Weak`), `transitionend`, `rAF`
  и после `decode()`. `transitionend` проверяет целевой `.spread-layer` и `transform`.
  Плавный slide запускается только без активной анимации, не на `KeyboardEvent.repeat()`,
  не чаще 220 мс и без `prefers-reduced-motion`; иначе слайд отменяется, `transition` убирается
  и новый разворот рисуется мгновенно. В `render_single` устаревшие `decode()`/`onload`
  отсекаются по токену.
- README: пример `--mrv-stage` / `--mrv-dark-stage`, атрибут `progress`, переключатели
  «Обложка отдельно» в режиме разворота и «Шкала прогресса», тонировка интерфейса от фона сцены.
- Кнопки навигации `<` / `>`: скрыты на тач-устройствах (`@media (hover: none), (pointer: coarse)`)
  и на узких экранах (`< 720px`); на десктопе (`@media (hover: hover) and (pointer: fine)`)
  невидимы в покое (`opacity: 0`) и плавно проявляются (`0.2s ease`) при наведении на край сцены
  (`nav-edge-left`/`nav-edge-right`), саму кнопку или при `:focus-visible`, сохраняя кликабельность
  краевых зон.
- Плавный slide в `Mode::Single` по тому же анти-заикание паттерну, что и в `Double`:
  два слоя `.single-layer` внутри `.single-frame`, единый монотонный `single_anim_token`,
  `single_animating`, `single_busy`, `last_single_nav_ms`, `single_timer` (через `Weak`) и
  `single_listeners`; синхронное обновление `current_page` до анимации, проверка `target` и
  `property_name == "transform"` в `transitionend`, отмена при быстром листании/`repeat`/смене
  главы, режима, масштаба или `layout-flow`, сохранение `Fit::Height`/`Fit::Width`/`Fit::Original`
  (включая `horiz_slider` и открытие входящего слоя с `scrollTop = 0`), обработка ошибок и
  `wait_image_loaded` без утечек.
- Мобильная шторка комментариев: на узких экранах (`< 720px` при инициализации) без явного
  `comments="open"` стартует закрытой (явные `comments="open"` и `comments="off"` сохранены);
  сверху в `.cp-head` добавлена визуальная «ручка» `.cp-grab` (`36×4px`) и плавное закрытие
  свайпом вниз (>64px за шапку или список при `scrollTop == 0`).
- Жесты для шапки на мобильном: тап по центральной трети остаётся основным; в `Mode::Feed`
  (`.chrome-overlay` на таче/узком экране) прокрутка вниз >48px прячет шапку, уверенная
  прокрутка вверх >48px или верх (`scrollTop < 24`) показывает; в `Single` (`Fit::Height`) и
  `Double` вертикальный свайп (`dy >= 55px`, `|dy| > |dx| * 1.3`, старт ниже `48px`) показывает
  шапку (вниз) и прячет (вверх при закрытых комментариях).
- Защита шторки и `Single`: `pointerdown` игнорируется во время `sheet-closing` (вместо
  сброса класса — очистка inline-стилей и `sheet-dragging`), а на `.single-frame` и
  `.single-layer` добавлен `overscroll-behavior: contain` (с `.single-layer` убран `touch-action: pan-y`).

---

# Изменения Manga-RUST-Viewer (v0.2.1 → v0.2.2)

Дата: 2026-12-19. Все пункты проверены компиляцией (`cargo check --workspace`, 0 предупреждений),
полной сборкой (`trunk build --release`, `embed-loader`) и живым смоук-тестом в браузере.

## A5. Плавное автоскрытие шапки во всех режимах (без дёрганья)

- Единый класс `.chrome-overlay` вместо жёсткого `.mode-double`: шапка лежит поверх сцены
  (`position: absolute; top: 0; left: 0; right: 0;`), поэтому показ/скрытие не двигает страницу
  и даёт 100% высоты в Single/Feed и в Double.
- В настройках добавлен переключатель «Верхняя панель: Автоскрытие / Закреплена»
  (атрибут `chrome="auto|pinned"`, дефолт `auto`, сохраняется в localStorage;
  в Double автоскрытие активно всегда — кнопка блокируется).
- Никакого узкого 18px-триггера и блокирующего оверлея: `.chrome-hotspot` отключён
  (`display: none !important`), наведение отслеживается через `pointermove` на `.mr-stage`/`.mr-top`
  (только мышь/перо, не touch) с гистерезисом: показ при входе в верхние 68px за 0.24s;
  удержание, пока курсор выше 96px/над `.mr-top`/открыты настройки-главы-экран конца;
  уход ниже 96px или `pointerleave` → пауза 750ms → растворение за 700ms со смещением −6px;
  возврат мыши разворачивает анимацию.
- Защита панели комментариев: `pointermove` внутри `.comments-panel` шапку не вызывает
  (наведение на ✕ не накрывает панель).
- На touch-тапе по центральной трети страницы — тумблер `chrome_hidden`.
- Файлы: `app/mod.rs` (ChromeMode, chrome_opts, поля chrome_mode/chrome_pointer_in_zone,
  события, ветка `chrome` в on_attribute_changed), `app/nav.rs` (`is_chrome_overlay`,
  `chrome_pinned_open`, гистерезис-логика), `app/render.rs` (классы в refresh_shell_classes,
  refresh_controls, close_settings), `app/chapters.rs` (close_chapters), `lib.rs`
  (observed_attributes), `style.css`.

## A1. Фокус клавиатуры при смене главы и открытых комментариях

- `keyboard_active()` больше не блокирует клавиатуру, когда открыта панель комментариев:
  разрешены клавиши, если активный элемент — `<body>`, host или элемент внутри shadow
  (не поле ввода — `event_in_typing_field` по-прежнему отсекает).
- Добавлен `focus_host_if_safe()` — возврат фокуса на host (с проверками полей ввода
  и в document, и в shadow); вызывается в конце `apply_manifest()`, в `close_chapters()`
  и при выходе из экрана конца главы.
- Проверено: смена главы при открытых комментариях → фокус на `<manga-reader>`,
  стрелки листают страницы.

## A2. Отложенный показ спиннера (без мелькания)

- `.loading-overlay` получает `opacity: 0` и `animation: loading-reveal 0.16s ease 0.18s forwards`;
  в `prefers-reduced-motion` задержка 0.18s сохранена (`0.01ms linear 0.18s forwards !important`).

## A3. Аватарки в комментариях: обрезка, referrerpolicy и onerror-фолбэк

- `.comment-avatar` — 34×34, `overflow: hidden`, радиус 11px; `img` — `object-fit: cover`.
- В `comments.rs` — хелпер `apply_avatar_fallback(avatar, author)` (стабильная палитра
  `avatar-{n}` по `stable_hash(author)`, инициал) и `error`-слушатель через
  `comments_listeners`: битый URL превращается в цветной квадрат с инициалом.
- У img: `referrerpolicy="no-referrer"`, `loading="lazy"`.

## A4. Темы Sepia / AMOLED и внешние `--mrv-*` переменные

- Токены `.mr-root` обёрнуты в `var(--mrv-*, дефолт)`; тёмная тема — `var(--mrv-dark-*,
  var(--mrv-*, дефолт))`; то же продублировано в `@media (prefers-color-scheme: dark)`.
- Добавлены пресеты `[data-theme="sepia"]` и `[data-theme="amoled"]` (полные наборы токенов,
  включая `--stage-glow`, `--surface`, `--surface-hover`, `--faint`, `--border-strong`,
  `--chrome-bg`, `--nav-bg`, `--feed-bg`, `--page-bg`, `--comment-card`, `color-scheme`).
- `Theme` расширен до Auto/Light/Sepia/Dark/Amoled (`parse` принимает
  sepia|warm|paper / amoled|oled|pitch), 5 кнопок в `.theme-options` (flex-wrap; у сепии/AMOLED
  иконок нет).
- Проверено: `style="--mrv-accent:…; --mrv-stage:…"` на `<manga-reader>` меняет цвета внутри Shadow DOM.

---

# Изменения Manga-RUST-Viewer (v0.2.0 → v0.2.1)

Дата: 2026-12-18. Все пункты проверены компиляцией (`cargo check --workspace`, 0 предупреждений),
полной сборкой (`trunk build --release`) и живым смоук-тестом в headless Chrome (см. конец файла).

## Зачем

Раньше читалка общалась с сайтом только атрибутами: данные можно было подать только
URL-ом манифеста, а наружу не выходило ни одного события — сайт не мог узнать текущую
страницу, конец главы или ошибку загрузки. Плюс слушатели событий ставились «навсегда»
(`Closure::forget()` без снятия): при каждом повторном монтировании элемента
(SPA, модальное окно) старое приложение оставалось в памяти и продолжало ловить
события `window`. Теперь всё это исправлено.

## 1. События `mrv-*` (dispatch на элемент-хост, `bubbles + composed`)

| Событие | detail | Когда |
| --- | --- | --- |
| `mrv-chapter-change` | `{pages, series, title, chapterLabel, manifest, inline}` | Манифест главы применён; первое срабатывание = готовность читалки |
| `mrv-page-change` | `{page, pages}` (нумерация с 1) | Сменилась текущая страница; дубли отбрасываются |
| `mrv-chapter-end` | `{page, pages, hasNext}` | Достигнут конец главы (end-screen) |
| `mrv-error` | `{message}` | Не удалось загрузить/разобрать манифест |

Подписка: `el.addEventListener('mrv-page-change', e => e.detail.page)`.
В режиме «разворот» (double) `page` — первая страница разворота.

Файлы: `app/mod.rs` (`emit`, `emit_page_change`, `js_object`), `app/render.rs`
(emit в `refresh_controls` и `apply_manifest`), `app/nav.rs` (`show_end_screen`,
заодно защита от повторного открытия end-screen), `app/mod.rs::apply_load_error`.

## 2. `set_manifest_data` — данные главой объектом из JS

```js
mrvBindings.set_manifest_data(document.querySelector('manga-reader'), {
  series: '…', title: '…', chapterLabel: 'Глава 42', readingDirection: 'ltr',
  pages: [{url, width, height}], chaptersUrl, commentsUrl // последние — опционально
});
```

- Схема совпадает с `manifest.json` (парсинг тем же serde-типом `Manifest`,
  десериализация через `serde-wasm-bindgen`).
- Относительные пути страниц разрешаются от адреса текущей страницы.
- Повторный вызов `Retry` и «Повторить» при ошибке тоже работает (манифест
  хранится в `inline_manifest`).
- Синхронный вызов из обработчика `mrv-*` вернёт отклонение вместо паники
  (`try_borrow_mut`), т.к. событие уже находится внутри `borrow_mut` читалки.
- Экспорт: `lib.rs::set_manifest_data`; поиск приложения по элементу — реестр
  `APPS` в `app/mod.rs` (`Vec<(JsValue, Weak<…>)>`, мёртвые записи вычищаются).
  Также экспортирован `manga_reader_version()`.

## 3. Очистка слушателей: `disconnected_callback` + повторное подключение

- `dom.rs`: `listen()` (с `Closure::forget()`) заменён на `ListenerGuard` +
  `ListenerSet`. Guard при удалении снимает слушатель с цели
  (`remove_event_listener_with_callback`) и освобождает замыкание — цикл
  «замыкание → Rc<ReaderApp> → слушатели» разорван.
- Шесть наборов слушателей с разными жизненными циклами:
  - `listeners` — уровень приложения (навигация, клавиатура, window-события);
  - `comments_listeners` / `chapters_listeners` / `feed_listeners` /
    `spread_listeners` / `end_listeners` — пересоздаются при каждой
    перерисовке соответствующего блока (раньше утечкали при каждом рендере).
- `lib.rs`: реализован `disconnected_callback` → `ReaderApp::detach_listeners()`;
  в `connected_callback` при повторном подключении вызывается
  `ReaderApp::reattach()` (слушатели восстанавливаются, при незавершённой
  загрузке — повторный запрос манифеста).

## 4. `embed.js`: относительные пути + видимый провал загрузки

`tools/embed-loader/src/main.rs` переписан: пути glue-JS и WASM извлекаются из
сгенерированного Trunk-скрипта и записываются относительными к самому `embed.js`
(`new URL('./…', import.meta.url)`). Теперь `dist/` кладётся в любую подпапку
сайта (например `/static/mrv/`) без правок. Провал загрузки оборачивается в
`try/catch`: сообщение в консоль + событие `mrv-failed` — вместо
«молча пустого» элемента. Глобальные имена не пересекаются с чужим
Trunk/WASM на сайте: `window.mrvBindings` (биндинги), события `mrv-ready` и
`mrv-failed` (подробнее — §13).

## 5. Прочее

- Версия поднята до 0.2.0; `start()` логирует `[manga-reader] v…`.
- `demo/embed-example.html`: пример встройки в подпапку + образцы подписки на
  события.
- Из зависимостей добавлена только `serde-wasm-bindgen = "0.6"` (замена
  deprecated `JsValue::into_serde`).

## Как пересобрать

```bash
trunk build --release          # dist/ + новый хеш
cargo run -p embed-loader      # dist/embed.js (относительные пути)
# локальный демо-сервер: start-demo.bat / cargo run -p demo-server
```

## 6. Вариант 3: своя система комментариев (`comments-api`)

Реализован интерфейс «своей системы» по контракту `COMMENTS-CONTRACT.md`
(замена read-only `commentsUrl`-режима; вариант 2 — адаптер под чужой API —
это та же интеграция, только источником становится прокси хоста).

Как подключить:

```html
<manga-reader
  manifest="/api/chapters/42/manifest.json"
  comments="open"
  comments-api="/api/comments"
  comments-token="session-token-из-хоста"
  comments-me="author-id-текущего-пользователя">
</manga-reader>
```

- `comments-api`: `GET {base}?chapter={id}&cursor=…` → `{ok, data:{items:[Comment], nextCursor, canModerate?}}`;
  приоритетнее `commentsUrl` (атрибут приоритетнее поля манифеста).
- `comments-token`: `Authorization: Bearer …` на все запросы API (читалка не знает паролей).
- `comments-me`: `authorId` текущего пользователя — для бейджа «Мой» и кнопки удаления.
- POST: `POST {base}` `{chapter, text}` → `{ok, data:{comment}}` (поле ввода в панели).
- DELETE: `DELETE {base}/{id}` → удаляет свой комментарий (кнопка на карточке «Мой»).
- Like: `PUT {base}/{id}/like` → `{ok, data:{likes, likedByMe}}`; счётчик берётся из ответа.
- Удалённые комментарии (`deleted:true`) рендерятся как «Комментарий удалён».
- Без `comments-api` поведение прежнее: static JSON read-only с локальным
  мгновенным лайком (без сети); без токена отправка возможна (гостем),
  кнопка удаления не показывается.
- Мок API для локальной проверки — в `demo-server`: `/api/comments`
  (GET/POST/DELETE/PUT like, состояние в памяти процесса, сбрасывается
  перезапуском). Демо-токены: `demo-token` («Ты»), `demo-kirill` («Кирилл»),
  без токена — «Гость». Пример: `demo/embed-api-example.html`.

Файлы: `manifest.rs` (`comments_api`, расширенная модель `Comment`,
`CommentsApiPage/Mutation`), `app/mod.rs` (атрибуты, загрузка с приоритетом,
DOM формы, обработчики), `app/comments.rs` (загрузка, `api_request`,
`post/delete/toggle_like`), `app/render.rs` (сброс состояния), `style.css`
(форма/бейджи), `icons.rs` (`send`).

## Что осталось (осознанно не тронуто)

- Ответы на комментарии (`parentId`/дерево) и realtime-обновления не
  реализованы — только плоский список по вкладкам «К странице»/«К главе».
- Авторизация целиком на стороне хоста: читалка принимает готовый токен и
  `authorId`, логин/регистрацию/антифрод не знает.
- Лайки без `comments-api` по-прежнему только в памяти (исчезают при
  перезагрузке) — это режим «статического JSON», не API.

## Смоук-тест (живой Chrome; demo/embed-example.html + demo/embed-api-example.html)

Базовый сценарий (embed-example):
- элемент рендерится, манифест загружен (8 страниц);
- `mrv-page-change` `{page:2,pages:8}` при клике по навигации;
- `mrv-chapter-end` `{page:8,pages:8,hasNext:true}` при выходе за последнюю
  страницу (в RTL-манифесте «вперёд» — ArrowLeft);
- `set_manifest_data` с inline-объектом: глава «Глава из JS» загружена,
  `mrv-chapter-change` c `inline:true`;
- `el.remove()` → клавиатура/навигация мертвы (слушатели сняты), ошибок нет;
  повторный `appendChild` → слушатели работают, клик листает страницы;
- ошибок в консоли нет.

Сценарий варианта 3 (embed-api-example, мок `demo-server`):
- комментарии грузятся через `GET /api/comments?chapter=…` с Bearer-токеном;
- смена главы через список глав → новый запрос с актуальным `Authorization`,
  «Загрузка…» не зависает (фикс manifest-атрибута);
- POST нового комментария → карточка с бейджем «Мой» и кнопкой удаления;
- DELETE → комментарий помечается `deleted` (мягкое удаление, «Комментарий удалён»),
  после перезагрузки страницы остаётся удалённым;
- PUT like → счётчик и `likedByMe` из ответа, повторный клик не дублирует;
- `reattach()` после `remove()`/`appendChild()` при открытых комментариях:
  слушатели восстановлены, список на месте;
- ошибок в консоли нет.

## 7. Аудит Gemini 4 Helium: учтённые P0-правки

Внешний аудит подтвердил базовые инженерные решения (минимальный граф зависимостей,
`opt-level = "s"` / `lto` / `wasm-opt="z"`, RAII-слушатели, события `mrv-*`) и не нашёл
повода переписывать читалку на фреймворк. Найденные проблемы — точечные; закрыта
пачка P0 (критично для продакшена и встраивания):

- `dom.rs`: добавлен `TimeoutGuard` — RAII-таймер вместо `Closure::forget()`.
  Три таймера (`schedule_spread_complete`, `schedule_chrome_hover_hide`,
  `schedule_chrome_hide`) больше не удерживают `Rc<RefCell<ReaderApp>>` после
  отключения элемента; таймеры сбрасываются при смене режима/экрана.
- `lib.rs`: `observed_attributes` дополнен `comments-api`, `comments-token`,
  `comments-me`; колбэки custom element переведены на `try_borrow_mut` с
  отложенным применением через `spawn_local` (хост не сломает приложение
  синхронным вызовом из обработчика `mrv-*`).
- `manifest.rs`: `Comment` переведён на `#[serde(rename_all = "camelCase")]`
  (соответствует контракту), добавлены `updatedAt`, `CommentsApiError` и
  `error` в ответы `CommentsApiPage` / `CommentsApiMutation`.
- `app/mod.rs`: добавлены поля `host_comments_api`, `comments_req_token`,
  `spread_timer`, `chrome_timer`. `reload()` больше не сбрасывает
  `host_comments_api`/`comments_token`/`my_author_id`; атрибуты комментариев
  реактивны в `on_attribute_changed`; `reattach()` восстанавливает все 6
  наборов слушателей и UI (главы, лента, комментарии); загрузка API вынесена
  в `spawn_comments_load` с инвалидацией устаревших запросов.
- `app/render.rs`: убрано `self.comments_token = None;` из `apply_manifest()`
  (при переключении главы Bearer-токен больше не теряется).
- `app/comments.rs`: мягкое удаление (`deleted = true`, без `retain`),
  единый `api_request` с URL-кодированием сегментов и разбором
  `{ok:false, error:{message}}`; `fetch_json_api` удалён.
- `tools/demo-server`: `MockComment` в `camelCase` (+`updatedAt`), строгий
  роутинг `/api/comments[/…]`, декодирование ID в DELETE/PUT.
- `COMMENTS-CONTRACT.md` и `demo/embed-api-example.html` выровнены под
  фактический клиент (`comments-api` = URL коллекции; `comments-tab="chapter"`).

## 8. P1-правки (аудит, безопасность и состояние)

- URL-безопасность: добавлен `safe_url()` для href/src (`http(s)` и
  относительные пути); подстановки в `forumUrl` (`{series}`, `{title}`, …)
  URL-кодируются, чтобы спецсимволы не ломали параметры. Строгий вариант
  `safe_url_strict()` для API, манифеста и аватарок — в §9–§10.
- Состояние лайков: `toggle_like_api` обновляет `self.comments`
  (`likes`/`likedByMe`) — при перерисовке лайк не откатывается; добавлена
  защита от двойного клика (`comments_liking`). Проверки актуальности
  ответов (`load_token` / `comments_req_token`) — в §9.
- Форма отправки: лишний click-обработчик `.cp-send` убран (кнопка уже
  `type="submit"` внутри формы).
- CSS: добавлены `--danger`/`--danger-soft` (светлая и тёмная темы);
  `.feed-page.error` перестал мигать shimmer.

## 9. P1-добивка по ревью (гонки, URL, навигация, CSS)

- Чувствительные параметры `comments-api` / `comments-token` / `comments-me`
  читаются ТОЛЬКО из атрибутов хоста (`host.get_attribute`), а не из
  query-строки в standalone. Добавлен `safe_url_strict()`: запрещает
  протокол-относительные `//host` и якоря `#…` (применён к `comments-api`,
  `comment.avatar`, `chapter.cover`, `entry.url`). `on_attribute_changed`
  для `"comments"` понимает `open`/`closed`/`1`/`0`, а не только `off`.
- Гонки мутаций закрыты: POST/PUT like/DELETE проверяют `comments_req_token`
  (смена токена посреди запроса не применяет ответ и не блокирует форму);
  в `spawn_comments_load()` сбрасываются `comments_sending` и
  `comments_liking`; у кнопки удаления добавлена защита от двойного клика
  (ключ `del:{id}`); Err-ветки лайка/удаления/POST проверяют токен до
  показа тоста и снимают блокировку.
- Локальный лайк (без API): корректно учитывается изначально лайкнутый
  комментарий; обновление `self.comments` ограничено текущей вкладкой
  (см. §10).
- Кнопка отправки `.cp-send`: добавлен `disabled` на время запроса,
  снимается в Ok/Err/смене токена; submit переведён на `try_borrow`.
- `lib.rs`: отложенный `disconnected_callback` проверяет `is_connected()`
  — `remove()+appendChild()` во время заимствования не сносит слушатели.
- `nav.rs`: `on_resize` ленты сравнивает фактический класс `layout-flow`
  (не `was_flow = is_flow_layout()` до refresh); убран двойной
  `update_horiz_slider()`; в `Fit::Original` ресайз больше не перецентрирует
  (только ограничивает `scroll_left`), горизонтальный свайп не листает
  страницу (панорама); `Escape` в середине главы Double и `end_to_comments`
  учитывают `comments_enabled`.
- `end_page.rs`: кнопка `.end-comments` рисуется только при
  `comments_enabled`; обложка следующей главы проходит `safe_url_strict`,
  `decoding="async"`, `draggable="false"`. Поведение `chapter_number` для
  главы вне списка — в §10.
- `render.rs`: `render_single` не переприсваивает тот же `src`
  (центрирование в Original вызывается вручную); `complete_spread_slide`
  чистит `spread_listeners`; `decode()` вызывается только для успешно
  загруженных изображений.
- `mod.rs` `reattach()`: `refresh_shell_classes()` вызывается ДО
  `setup_feed_mode`/прокрутки, чтобы `--flow-stage-h` был актуален.
- CSS: `.cp-compose` в layout-flow получил `width:100%; max-width:none;
  margin:0` и потоковый padding (не сжимается узкой полосой); `--danger*`
  добавлены в `@media (prefers-color-scheme: dark)` для `auto`-темы;
  `.feed-page.error` получил `min-height:120px; padding`; `.state-overlay`
  поднят до `z-index:52` (перекрывает `.mr-top` в Double);
  `prefers-reduced-motion` отключает spinner/shimmer/pulse/toast.
- `HtmlImageElement::new().unwrap()` в аватарках заменён на `dom::img("")`
  (`decoding="async"`, `draggable="false"`).

## 10. Краевые случаи по ревью (источники данных, переключение на лету)

- `safe_url_strict()` применён и к `commentsApi`/`commentsUrl` из самого
  манифеста, а не только к атрибуту хоста (`start_manifest_load`):
  схемы `javascript:`/`data:`/`//host`/`#…` из чужого манифеста отбрасываются.
  Относительный `comment.avatar` без `./` определяется через `absolutize()`
  от `comments-api` (если так не находится — fallback-инициал).
- Локальный лайк обновляет только текущую вкладку комментариев
  (`chapter` или конкретный ключ страницы, 1-based), а не все
  `pages.values_mut()` — случайное совпадение `id` на разных страницах
  больше не задевает лишние карточки.
- `forumUrl`: при главе вне списка `chapter_number` теперь пустая строка,
  а параметр `chapter=` удаляется из ссылки целиком — вместо литерального
  `?`/`%3F`.
- Смена `comments="off"` → `"open"` на лету запускает дозагрузку
  комментариев (API или статичный JSON), а не оставляет пустую панель,
  помеченную `comments_loaded = true` от `apply_no_comments`.

## 11. Модерация комментариев

- Контракт (`COMMENTS-CONTRACT.md`): `PUT .../pin`, `PUT .../hide`,
  `PUT .../restore`, `POST .../report`, поля `hidden`/`hiddenBy`/`moderatedAt`
  и `data.canModerate` (право даёт только сервер по токену; при отсутствии
  поля — обратная совместимость со старыми серверами).
- Модель `Comment` расширена (`hidden`, `hidden_by`, `moderated_at`);
  `CommentsApiData.can_moderate`; `CommentsApiMutationData` — `can_moderate`,
  `pinned`, `hidden`, `hidden_by`, `moderated_at`, `reported`.
- UI: меню «⋮» на карточке, пункты по ролям: «Пожаловаться» (чужое),
  «Удалить» (своё или модератору), «Закрепить/Открепить»,
  «Скрыть/Восстановить» (модератор). Двухшаговое подтверждение
  «Точно удалить?»/«Точно скрыть?»; закрытие по клику мимо, Escape и
  повторному клику. Скрытый комментарий: бейдж «Скрыт» + заглушка
  «Комментарий скрыт модератором.»; модератору — пометка «Скрыт модератором»
  и приглушённый исходный текст. Лайк скрытого отключён.
- Блокировки `like:`, `del:`, `pin:`, `hide:`, `report:` в `comments_liking`;
  мутации проверяют `load_token` + `comments_req_token`.
- `can_moderate` сбрасывается при смене токена, `reload()`,
  `apply_manifest()`, `apply_no_comments()`, `spawn_comments_load()`.
- `demo-server`: `AuthUser` + `auth_user` (безопасное сравнение Bearer без
  байтового среза), `demo-mod` → «Модератор» (`mod-1`, canModerate: true);
  GET очищает текст hidden-комментариев для не-модераторов; DELETE —
  автору/модератору (иначе 403); pin/hide/restore — только модератору;
  report — любому; `now_iso()` — реальная UTC-строка ISO 8601.
- Демо: `demo/embed-api-example.html` — добавлены токены `demo-mod`/`mod-1`
  и переключатель «Ты / Модератор» (меняет `comments-token` и `comments-me`);
  `demo/index.html` — карточка «Пример с API и модерацией» со ссылкой на него.
  Выбранная роль применяется при загрузке и на `pageshow`, у радиокнопок
  `autocomplete="off"` — состояние переключателя и атрибуты читалки не
  расходятся после возврата на страницу.
- Клавиатура: `on_key_down` проверяет `composed_path()` — ввод в
  `input`/`textarea`/`select`/`contenteditable` (в т.ч. в Shadow DOM) больше
  не перехватывается навигацией: пробел и стрелки печатаются/двигают курсор,
  страницы не листаются. Селектор полей —
  `[contenteditable]:not([contenteditable="false"])` (голый атрибут, `true`,
  `plaintext-only`; `false` не считается). После успешной отправки комментария
  textarea теряет фокус, а хост получает его с `preventScroll` — управление
  читалкой с клавиатуры возвращается, но только если поле всё ещё было в
  фокусе (иначе фокус пользователя не перехватывается).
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

## 12. Направление чтения по сериям (per-series)

- `manifest.rs`: в `Manifest` добавлен `seriesId` (`series_id: Option<String>`,
  `#[serde(default)]` — старые манифесты совместимы).
- `settings.rs`: вместо неиспользуемого `direction` в `StoredSettings` —
  карта `seriesDirections` (`HashMap<String, String>`, алиас
  `series_directions`, `#[serde(default)]`); старые записи в `localStorage`
  читаются без ошибок.
- Ключ серии (`compute_series_key`): `id:{seriesId}` → `series:{series в
  нижнем регистре}` → `ch:{chaptersUrl}`.
- `app/mod.rs`: `Direction::stored()` / `label_short()` / `label_long()`;
  в настройках под сегментом направления — тихая подсказка `.sp-dir-hint`
  («Автор задумал: справа налево (RTL)»; при расхождении — «… · выбрано LTR»
  и класс `mismatch`); поля `series_directions`, `current_series_key`,
  `recommended_direction`, `double_dir_warned`; `stored_settings()` пишет
  карту; атрибут `direction` от хоста применяется сразу, не сохраняется как
  выбор пользователя и не показывает тост; `reload()` сбрасывает ключ серии и
  рекомендацию.
- `apply_manifest()`: приоритет направления — сохранённое переопределение
  серии → атрибут `direction` хоста → `readingDirection` манифеста → `RTL`.
- `set_direction_user()`: хранит только расхождения с автором (возврат к
  авторскому направлению удаляет запись из карты; карта ограничена 150
  сериями); тосты «Сохранено для этой серии (автор задумал RTL)»,
  «Включено LTR (автор задумал RTL)», «Возвращено направление автора (RTL)».
- `switch_mode()`: разовый тост при входе в «Разворот» с неавторским
  направлением («Для этой серии рекомендуется RTL — в развороте порядок
  страниц изменён»).

## 13. Предрелизные правки (передача dist/)

- `tools/embed-loader`: глобальные имена переименованы под префикс `mrv` —
  `window.mrvBindings`, события `mrv-ready` / `mrv-failed` (вместо
  `window.wasmBindings` / `TrunkApplicationStarted` /
  `TrunkApplicationFailed`), чтобы не пересечься с чужим WASM/Trunk на сайте.
  `to_relative()` берёт только имя файла (без `?`/`#`) из путей
  сгенерированного Trunk-скрипта, поэтому сборка не зависит от `public_url`;
  `embed.js` строит пути от `import.meta.url`.
- `demo/embed-example.html`, `lib.rs`: примеры переведены на `mrvBindings`.
- Корневой `Cargo.toml`: `[profile.release] strip = true`; добавлен `LICENSE`
  (MIT). В `index.html` у rust-ссылки добавлен `data-wasm-opt-params` с
  фичами (`--enable-bulk-memory` и др.): при `strip = true` rustc 1.96
  оставляет в `target_features` только `reference-types`, и старый wasm-opt
  123 падает на валидации без явных флагов (wasm-bindgen при сборке
  предупреждает о неполной секции — сборка и загрузка в браузере работают).
- `style.css`: `:host` — `text-align: left; letter-spacing: normal`;
  `.mr-root` — flex-колонка с `min-height: inherit`, `.mr-app` —
  `flex: 1 1 0%` (страховка от схлопывания без `height` у родителя);
  `.sp-dir-hint` (+ `.mismatch`); `.fit-width .single-canvas` —
  `height: auto; min-height: 100%`; `will-change` у `.spread-layer` —
  `auto`, `transform` — только у `.animated`; `-webkit-backdrop-filter`
  продублирован перед всеми `backdrop-filter` (7 `blur(...)` и 2 `none`).
- `demo-server` — локальный мок: нормализация переносов и лимит длины
  комментария не добавлялись (это ограничения боевого бэкенда).
- `README.md`: описание проекта, возможности, встраивание и атрибуты,
  локальное демо, памятка тестерам и обратная связь; скриншоты — в `docs/`.

## 14. Пагинация комментариев API по `nextCursor` (v0.2.1)

- `manifest.rs`: с `CommentsApiData.next_cursor` снят `#[allow(dead_code)]`.
- `app/mod.rs`: поля `comments_next_cursor` / `comments_loading_more`;
  сбросы в `reload()`, при смене `comments-token`, в `spawn_comments_load()`;
  начальная загрузка передаёт в `load_comments_api` курсор `None` и сохраняет
  `loaded.next_cursor` (при ошибке — `None`).
- `app/comments.rs`: `CommentsApiLoaded { data, next_cursor, can_moderate }`,
  `build_comments_list_url()` добавляет `cursor=` (с URL-кодированием) при
  сохранении существующих query-параметров и `#fragment`; `parse_api_page()`
  нормализует `nextCursor` (trim, пустой → `None`); `spawn_comments_load_more()`
  защищён от параллельного клика и зацикливания (тот же курсор → `None`),
  дедуплицирует элементы по `id`, сортирует и перерисовывает список с
  сохранением скролла; при ошибке курсор остаётся для повтора и показывается
  тост «Не удалось загрузить ещё: …».
- `app/render.rs`: сброс курсора и флага дозагрузки в `apply_manifest()`.
- UI (`app/comments.rs`, `style.css`): во вкладке «К главе» счётчик показывает
  `N+`, пока есть `comments_next_cursor`; в конце списка — кнопка
  `.cp-load-more` «Показать ещё» (во время запроса — «Загрузка…» + `disabled`).
- `tools/demo-server`: `GET /api/comments` разбирает `cursor` (offset) и
  `limit` (по умолчанию 3, 1–50), возвращает `nextCursor` до конца списка;
  добавлен `query_param()`.
- Проверено в браузере: первая страница — 3 карточки и счётчик `3+`;
  «Показать ещё» → `GET /api/comments?chapter=…&cursor=3`, скролл остаётся на
  месте, догружается остаток (`4`), кнопка исчезает; новый комментарий,
  отправленный до дозагрузки, не дублируется (сервер отдаёт его и во второй
  странице, в списке он один); смена роли «Ты → Модератор» и смена главы
  сбрасывают курсор и перезагружают первую страницу; статический JSON
  (`commentsUrl`) по-прежнему показывает обычный счётчик без `+` и без кнопки.
- Версия поднята до `0.2.1`.

## 15. Догонка для интеграции с сайтом (id глав в событиях, cookie/CSRF, вкладка API)

- `manifest.rs`: с `Manifest.id` снят `#[allow(dead_code)]`.
- События: `mrv-chapter-change` теперь содержит `id` главы (`detail.id`);
  `mrv-page-change` и `mrv-chapter-end` — `chapterId`. Хост может обновлять
  URL и писать прогресс без парсинга URL манифеста.
- Авторизация API комментариев: атрибут `comments-credentials` (`same-origin`
  по умолчанию, `include`, `omit`) управляет политикой `credentials` у fetch;
  `comments-csrf` + `comments-csrf-header` (по умолчанию `X-CSRF-Token`) —
  CSRF-заголовок для `POST`/`PUT`/`DELETE` (на `GET`/`HEAD` не уходит).
  Атрибуты добавлены в `observed_attributes` и читаются только из атрибутов
  хоста; смена `comments-credentials` сбрасывает права/меню и перезагружает
  комментарии. В `web-sys` добавлена фича `RequestCredentials`;
  все запросы идут через `ApiAuth` (`token`, `credentials`, `csrf`), общий
  `api_request()` используется во всех операциях API.
- Вкладка «К странице» в API-режиме скрыта (`effective_comments_tab()` при
  `comments-api` всегда «К главе»); бейдж кнопки комментариев показывает число
  комментариев главы, `title` — «Комментарии к главе (N)». В статическом
  JSON-режиме обе вкладки и бейдж страницы работают как раньше.
- `COMMENTS-CONTRACT.md`, `README.md`: описаны новые атрибуты и поля событий.
- Проверено в браузере (`demo/embed-api-example.html`): `mrv-chapter-change`
  при переходе на главу 2 содержит `id: "manga-demo-2"`; `mrv-page-change`
  (страницы 1→2→3) и `mrv-chapter-end` содержат `chapterId: "manga-demo-2"`;
  с `comments-csrf="test-csrf"` и `comments-csrf-header="X-CSRFToken"`
  заголовок `X-CSRFToken: test-csrf` уходит на `POST` и `PUT`, но не на `GET`;
  при `comments-credentials="include"` `fetch` идёт с `credentials: include`;
  невалидное имя заголовка откатывается к `X-CSRF-Token`; вкладка «К странице»
  скрыта, бейдж и `title` показывают «Комментарии к главе (3)». В статическом
  JSON (`embed-example.html`) обе вкладки видны, бейдж — по странице (2),
  счётчик главы — `4` без `+` и без кнопки «Показать ещё».
