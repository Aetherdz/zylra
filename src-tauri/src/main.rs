#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// `WEBKIT_DMABUF_RENDERER_*`, `WEBKIT_DISABLE_DMABUF_RENDERER`,
/// `WEBKIT_FORCE_DMABUF_RENDERER` and compositing switches a user may already
/// have set. Any explicit value wins (even `0`, which WebKit reads as off).
#[cfg(target_os = "linux")]
const WEBKIT_RENDERER_OVERRIDES: [&str; 7] = [
    "WEBKIT_DISABLE_DMABUF_RENDERER",
    "WEBKIT_FORCE_DMABUF_RENDERER",
    "WEBKIT_DMABUF_RENDERER_FORCE_SHM",
    "WEBKIT_DMABUF_RENDERER_DISABLE_GBM",
    "WEBKIT_DMABUF_RENDERER_BUFFER_FORMAT",
    "WEBKIT_DISABLE_COMPOSITING_MODE",
    "WEBKIT_FORCE_COMPOSITING_MODE",
];

/// WebKitGTK's DMA-BUF renderer keeps large accelerated-surface buffers mapped
/// in both the UI process and the web process. Zylra's UI is light, so falling
/// back to software rendering cuts roughly a third off the combined memory of
/// the app and its WebKit processes in local testing (about 230 MiB RSS on
/// WebKitGTK 2.52.6). Set `ZYLRA_ENABLE_DMABUF_RENDERER=1` to keep the DMA-BUF
/// renderer; explicit WebKitGTK renderer variables are left untouched.
#[cfg(target_os = "linux")]
fn should_disable_dmabuf(env: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    let webkit_overridden = WEBKIT_RENDERER_OVERRIDES
        .iter()
        .any(|name| env(name).is_some());
    let zylra_opt_in =
        env("ZYLRA_ENABLE_DMABUF_RENDERER").is_some_and(|value| value.to_string_lossy() == "1");
    !webkit_overridden && !zylra_opt_in
}

#[cfg(target_os = "linux")]
fn configure_webkit_renderer() {
    if should_disable_dmabuf(|name| std::env::var_os(name)) {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
}

fn main() {
    zylra_lib::memory::tune_allocator();
    #[cfg(target_os = "linux")]
    configure_webkit_renderer();
    zylra_lib::run();
}

#[cfg(all(test, target_os = "linux"))]
mod webkit_renderer_tests {
    use super::{should_disable_dmabuf, WEBKIT_RENDERER_OVERRIDES};
    use std::ffi::OsString;

    fn check(vars: &[(&str, &str)]) -> bool {
        should_disable_dmabuf(|name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(*value))
        })
    }

    #[test]
    fn disables_dmabuf_when_nothing_is_set() {
        assert!(check(&[]));
    }

    #[test]
    fn explicit_webkit_values_win() {
        for name in WEBKIT_RENDERER_OVERRIDES {
            assert!(!check(&[(name, "1")]), "{name}=1 should win");
            assert!(!check(&[(name, "0")]), "{name}=0 should win");
            assert!(!check(&[(name, "")]), "{name}=empty should win");
        }
    }

    #[test]
    fn zylra_opt_in_requires_exact_one() {
        assert!(!check(&[("ZYLRA_ENABLE_DMABUF_RENDERER", "1")]));
        assert!(check(&[("ZYLRA_ENABLE_DMABUF_RENDERER", "0")]));
        assert!(check(&[("ZYLRA_ENABLE_DMABUF_RENDERER", "")]));
        assert!(check(&[("ZYLRA_ENABLE_DMABUF_RENDERER", "true")]));
    }

    #[test]
    fn explicit_webkit_value_beats_zylra_opt_in() {
        assert!(!check(&[
            ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
            ("ZYLRA_ENABLE_DMABUF_RENDERER", "1"),
        ]));
    }
}
