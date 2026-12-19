use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let dist = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("dist"));
    let index_path = dist.join("index.html");
    let html = match fs::read_to_string(&index_path) {
        Ok(value) => value,
        Err(err) => {
            eprintln!("Не удалось прочитать {}: {err}", index_path.display());
            std::process::exit(1);
        }
    };

    let marker = "<script type=\"module\">";
    let Some(start_idx) = html.find(marker) else {
        eprintln!("В index.html не найден сгенерированный Trunk module-скрипт.");
        std::process::exit(1);
    };
    let after_start = start_idx + marker.len();
    let rest = &html[after_start..];
    let Some(end_rel) = rest.find("</script>") else {
        eprintln!("Не найден закрывающий тег скрипта.");
        std::process::exit(1);
    };
    let script = rest[..end_rel].trim();
    if script.is_empty() {
        eprintln!("Сгенерированный скрипт пуст.");
        std::process::exit(1);
    }

    // Trunk генерирует строки вида:
    //   import init, * as bindings from '/manga-reader-<hash>.js';
    //   ... init({ module_or_path: '/manga-reader-<hash>_bg.wasm' }) ...
    // Вытаскиваем оба пути и делаем их относительными к самому embed.js
    // (через import.meta.url), чтобы виджет можно было положить в любую
    // подпапку сайта, например /static/mrv/embed.js.
    let glue_path =
        extract_quoted(script, "import init, * as bindings from '").unwrap_or_else(|| {
            eprintln!("Не найден import glue-модуля в сгенерированном скрипте.");
            std::process::exit(1);
        });
    let wasm_path = extract_quoted(script, "module_or_path: '").unwrap_or_else(|| {
        eprintln!("Не найден путь к WASM в сгенерированном скрипте.");
        std::process::exit(1);
    });
    let glue_rel = to_relative(&glue_path);
    let wasm_rel = to_relative(&wasm_path);

    let out_path = dist.join("embed.js");
    let banner = "// Сгенерировано из index.html после trunk build. Рукописный JS не требуется.\n\
                  // Пути строятся от import.meta.url: embed.js и рядом лежащие JS/WASM\n\
                  // можно размещать в любой подпапке сайта.\n";
    let body = format!(
        r#"const base = new URL('.', import.meta.url);

try {{
  const bindings = await import(new URL('{glue}', base).href);
  const wasm = await bindings.default({{ module_or_path: new URL('{wasm}', base).href }});
  window.mrvBindings = bindings;
  dispatchEvent(new CustomEvent("mrv-ready", {{ detail: {{ wasm }} }}));
}} catch (error) {{
  // Явный сигнал сайту и в консоль: без этого провал загрузки WASM
  // выглядит как «молча пустой» <manga-reader>.
  console.error('[manga-reader] не удалось загрузить WASM-модуль:', error);
  dispatchEvent(new CustomEvent("mrv-failed", {{ detail: {{ error: String(error) }} }}));
}}
"#,
        glue = glue_rel,
        wasm = wasm_rel,
    );
    if let Err(err) = fs::write(&out_path, format!("{banner}{body}")) {
        eprintln!("Не удалось записать {}: {err}", out_path.display());
        std::process::exit(1);
    }
    println!("Создан {}", out_path.display());
}

/// Текст между `prefix` и следующей одинарной кавычкой.
fn extract_quoted<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let start = text.find(prefix)? + prefix.len();
    let end = start + text[start..].find('\'')?;
    Some(&text[start..end])
}

/// '/path/file.js?x#y' -> './file.js' (имя файла рядом с embed.js, независимо от public_url).
fn to_relative(raw: &str) -> String {
    let clean = raw.trim().split(['?', '#']).next().unwrap_or("");
    let file = clean.rsplit('/').next().unwrap_or(clean);
    format!("./{file}")
}
