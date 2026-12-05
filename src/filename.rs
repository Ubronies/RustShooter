//! Шаблон имени файла: {YYYY} {MM} {DD} {hh} {mm} {ss} {n} {w}. Результат — всегда допустимое имя Windows.
use chrono::{Datelike, NaiveDateTime, Timelike};
use std::path::{Path, PathBuf};

pub struct NameCtx<'a> { pub now: NaiveDateTime, pub counter: u32, pub window_title: &'a str }

const INVALID: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
const FALLBACK: &str = "Скриншот";

/// Готовые варианты для выпадающего списка: (подпись, шаблон).
pub const PRESETS: &[(&str, &str)] = &[
    ("Дата и время", "Скриншот {YYYY}-{MM}-{DD} {hh}-{mm}-{ss}"),
    ("Дата по-русски", "Скриншот {DD}.{MM}.{YYYY} {hh}-{mm}"),
    ("Порядковый номер", "Скриншот {n}"),
    ("Название окна и дата", "{w} — {YYYY}-{MM}-{DD} {hh}-{mm}"),
];

fn clean(s: &str) -> String {
    s.chars().map(|c| if INVALID.contains(&c) || c.is_control() { '_' } else { c }).collect()
}

/// Имя без расширения.
pub fn render(template: &str, ctx: &NameCtx) -> String {
    let t = ctx.now;
    let title: String = ctx.window_title.chars().take(80).collect();
    let s = template
        .replace("{YYYY}", &format!("{:04}", t.year()))
        .replace("{MM}", &format!("{:02}", t.month()))
        .replace("{DD}", &format!("{:02}", t.day()))
        .replace("{hh}", &format!("{:02}", t.hour()))
        .replace("{mm}", &format!("{:02}", t.minute()))
        .replace("{ss}", &format!("{:02}", t.second()))
        .replace("{n}", &format!("{:04}", ctx.counter))
        .replace("{w}", &title);
    // Windows не любит точки и пробелы в конце имени
    let s = clean(&s).trim().trim_end_matches('.').trim().to_string();
    if s.is_empty() { FALLBACK.into() } else { s }
}

/// Свободный путь: "x.png", затем "x (2).png", "x (3).png"…
pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() { return first; }
    (2..).map(|i| dir.join(format!("{stem} ({i}).{ext}"))).find(|p| !p.exists()).expect("бесконечный ряд")
}

/// Недопустимые символы шаблона — для подсветки в окне выбора имени.
pub fn invalid_chars(template: &str) -> Vec<char> {
    template.chars().filter(|c| INVALID.contains(c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn ctx(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32, n: u32, w: &str) -> NameCtx<'_> {
        NameCtx { now: NaiveDate::from_ymd_opt(y, mo, d).unwrap().and_hms_opt(h, mi, s).unwrap(), counter: n, window_title: w }
    }
    fn ctx_w(w: &str) -> NameCtx<'_> { ctx(2026, 12, 4, 23, 51, 33, 1, w) }

    #[test]
    fn renders_tokens() {
        assert_eq!(render("S-{YYYY}{MM}{DD}-{hh}{mm}{ss}-{n}", &ctx(2026, 12, 4, 23, 51, 33, 7, "")), "S-20261204-235133-0007");
    }

    #[test]
    fn sanitizes_window_title() { assert_eq!(render("{w}", &ctx_w(r#"a:b/c*?"#)), "a_b_c__"); }

    #[test]
    fn empty_falls_back() {
        assert_eq!(render("{w}", &ctx_w("")), "Скриншот");
        assert_eq!(render("   ", &ctx_w("x")), "Скриншот");
    }

    #[test]
    fn long_title_truncated() { assert_eq!(render("{w}", &ctx_w(&"я".repeat(200))).chars().count(), 80); }

    #[test]
    fn no_overwrite() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.png"), b"").unwrap();
        assert_eq!(unique_path(d.path(), "a", "png"), d.path().join("a (2).png"));
        assert_eq!(unique_path(d.path(), "b", "png"), d.path().join("b.png"));
    }

    #[test]
    fn flags_invalid() { assert_eq!(invalid_chars("a<b>|"), vec!['<', '>', '|']); }

    #[test]
    fn presets_render_clean() {
        for (_, t) in PRESETS {
            assert!(invalid_chars(t).is_empty(), "{t}");
            assert!(!render(t, &ctx_w("Окно")).is_empty());
        }
    }
}
