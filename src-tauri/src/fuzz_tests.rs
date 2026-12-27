//! Deterministic fuzz tests for `Content-Disposition` parsing and file-name
//! sanitizing. No external crates: a seeded PRNG produces adversarial inputs
//! (traversal, separators, NUL/control bytes, bad percent-escapes, bidi and
//! emoji, reserved Windows names, long strings) so every `cargo test` run
//! checks the same corpus. Set `ZYLRA_FUZZ_ITERS` to raise the iteration count.

use std::path::{Component, Path};

use crate::ext_bridge::sanitize_capture_filename;
use crate::idm_engine::{
    filename_from_disposition, filename_from_url, percent_decode, safe_filename,
};
use crate::validate::{
    build_output_path, is_reserved_windows_name, sanitize_archive_name, sanitize_template,
};

const CHUNKS: &[&str] = &[
    "..",
    "...",
    "/",
    "\\",
    "%",
    "%2F",
    "%5c",
    "%00",
    "%2e",
    "%2e%2e",
    "%25",
    "%C3%A9",
    "%FF",
    "%GG",
    "''",
    "'",
    ";",
    "=",
    "\"",
    "\\\"",
    "filename=",
    "filename*=",
    "Filename*=",
    "UTF-8''",
    "UTF-8'en'",
    "attachment; ",
    "CON",
    "nul.txt",
    "COM1",
    "LPT9",
    "con ",
    "CON.",
    "\0",
    "\r",
    "\n",
    "\t",
    "\u{0007}",
    "\u{007f}",
    "\u{202e}",
    "\u{2066}",
    "é",
    "文件",
    "😀",
    " ",
    "  ",
    "\u{00a0}",
    "\u{3000}",
    "\u{200b}",
    ".",
    "a",
    "Z",
    "0",
    ":",
    "?",
    "<",
    ">",
    "|",
    "*",
    "\"quoted\"",
    "a;b",
    "-",
    "_",
];

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        // splitmix64: tiny, deterministic and good enough for corpus generation.
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    fn pick<'a>(&mut self, items: &'a [&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

fn iterations() -> usize {
    std::env::var("ZYLRA_FUZZ_ITERS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(4_000)
}

fn random_input(rng: &mut Rng) -> String {
    match rng.below(10) {
        0 => {
            let mut text = String::new();
            for _ in 0..400 {
                text.push_str(rng.pick(CHUNKS));
            }
            text
        }
        1 => {
            let length = rng.below(240);
            let mut text = String::new();
            for _ in 0..length {
                let code = match rng.below(6) {
                    0 => rng.below(0x80) as u32,
                    1 => 0x80 + rng.below(0x800) as u32,
                    2 => 0x800 + rng.below(0xF800) as u32,
                    3 => 0x1F300 + rng.below(0x100) as u32,
                    4 => 0xE000 + rng.below(0x1000) as u32,
                    _ => 0x20 + rng.below(0x5F) as u32,
                };
                if let Some(ch) = char::from_u32(code) {
                    text.push(ch);
                }
            }
            text
        }
        _ => {
            let length = rng.below(24);
            let mut text = String::new();
            for _ in 0..length {
                text.push_str(rng.pick(CHUNKS));
            }
            text
        }
    }
}

fn assert_sanitized(label: &str, input: &str, output: &str, max_chars: usize) {
    let context = format!("{label}: input={input:?} output={output:?}");
    assert!(!output.is_empty(), "{context}");
    assert!(output.chars().count() <= max_chars, "{context}");
    assert!(!output.chars().any(char::is_control), "{context}");
    assert!(!output.contains('/'), "{context}");
    assert!(!output.contains('\\'), "{context}");
    assert!(!output.contains(".."), "{context}");
    assert_eq!(output.trim(), output, "{context}");
    assert!(!output.starts_with('.'), "{context}");
    assert!(
        !output.ends_with('.') && !output.ends_with(' '),
        "{context}"
    );
    let mut components = Path::new(output).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => {}
        other => panic!("{context}: unexpected path components {other:?}"),
    }
    let stem = output.split('.').next().unwrap_or(output);
    assert!(
        !is_reserved_windows_name(stem),
        "{context}: reserved device name"
    );
}

#[test]
fn fuzz_template_and_archive_sanitizers_hold_invariants() {
    let mut rng = Rng::new(0x5A59_4C52_4100_0001);
    let base = std::env::temp_dir();
    for _ in 0..iterations() {
        let input = random_input(&mut rng);

        if let Ok(clean) = sanitize_template(&input) {
            assert_sanitized("sanitize_template", &input, &clean, 240);
            assert!(clean.len() <= 240, "sanitize_template exceeded byte budget");
            assert_eq!(
                sanitize_template(&clean).expect("sanitized output must re-sanitize"),
                clean,
                "sanitize_template must be idempotent for {input:?}"
            );
            let path = build_output_path(&base.to_string_lossy(), &input)
                .expect("valid template must build a path");
            assert_eq!(path.parent(), Some(base.as_path()));
            assert_eq!(
                path.file_name().and_then(|name| name.to_str()),
                Some(clean.as_str())
            );
        }

        if let Ok(clean) = sanitize_archive_name(&input) {
            assert_sanitized("sanitize_archive_name", &input, &clean, 120);
            assert_eq!(
                sanitize_archive_name(&clean).expect("sanitized archive name must re-sanitize"),
                clean,
                "sanitize_archive_name must be idempotent for {input:?}"
            );
        }
    }
}

#[test]
fn fuzz_disposition_parser_never_panics_and_output_is_safe() {
    let mut rng = Rng::new(0x5A59_4C52_4100_0002);
    let prefixes = [
        "",
        "attachment; ",
        "inline; filename=",
        "attachment; filename=\"x\"; ",
        "attachment; filename*=UTF-8''",
        "attachment; FILENAME*=utf-8'en'",
    ];
    for _ in 0..iterations() {
        let value = format!(
            "{}{}",
            prefixes[rng.below(prefixes.len())],
            random_input(&mut rng)
        );
        if let Some(name) = filename_from_disposition(&value) {
            let safe = safe_filename(&name);
            assert_sanitized("filename_from_disposition", &value, &safe, 240);
            assert!(
                safe.len() <= 240,
                "filename_from_disposition exceeded byte budget: {value:?}"
            );
        }
    }
}

#[test]
fn fuzz_url_filenames_are_safe_after_safe_filename() {
    let mut rng = Rng::new(0x5A59_4C52_4100_0003);
    let prefixes = [
        "https://example.test/",
        "http://example.test/a/b/",
        "https://example.test/",
    ];
    for _ in 0..iterations() {
        let url = format!(
            "{}{}",
            prefixes[rng.below(prefixes.len())],
            random_input(&mut rng)
        );
        let raw = filename_from_url(&url);
        assert!(!raw.is_empty());
        let safe = safe_filename(&raw);
        assert_sanitized("filename_from_url", &url, &safe, 240);
        assert!(
            safe.len() <= 240,
            "filename_from_url exceeded byte budget: {url:?}"
        );
        // Arbitrary strings must not panic either.
        let _ = filename_from_url(&url.replace("://", ""));
    }
}

#[test]
fn fuzz_percent_decode_handles_arbitrary_input() {
    let mut rng = Rng::new(0x5A59_4C52_4100_0004);
    for _ in 0..iterations() {
        let input = random_input(&mut rng);
        let decoded = percent_decode(&input);
        // Three input bytes become at most one decoded byte (or one U+FFFD
        // replacement, also three bytes), so the result never grows.
        assert!(
            decoded.len() <= input.len(),
            "input={input:?} decoded={decoded:?}"
        );
    }
}

#[test]
fn fuzz_capture_filename_is_single_component_and_bounded() {
    let mut rng = Rng::new(0x5A59_4C52_4100_0005);
    for _ in 0..iterations() {
        let input = random_input(&mut rng);
        let cleaned = sanitize_capture_filename(&input);
        if cleaned.is_empty() {
            continue;
        }
        assert!(cleaned.len() <= 255, "input={input:?}");
        assert!(!cleaned.chars().any(char::is_control), "input={input:?}");
        assert!(
            !cleaned.contains('/') && !cleaned.contains('\\'),
            "input={input:?}"
        );
        assert_eq!(cleaned.trim(), cleaned, "input={input:?}");
        assert_ne!(cleaned, ".", "input={input:?}");
        assert_ne!(cleaned, "..", "input={input:?}");
        let mut components = Path::new(&cleaned).components();
        match (components.next(), components.next()) {
            (Some(Component::Normal(_)), None) => {}
            other => panic!("input={input:?} output={cleaned:?} components={other:?}"),
        }
    }
}
