use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    stage_native_host();
    stage_extension_zip();
    tauri_build::build()
}

/// Copies the published Chromium zip into OUT_DIR so `ext_policy` can embed
/// it. Chrome, Edge and Brave ignore a self-hosted force-install policy on
/// unmanaged Windows, so the Windows fallback stages this exact published zip
/// as an unpacked folder the user can load without a store.
fn stage_extension_zip() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let release_path = manifest.join("../extension/release.json");
    println!("cargo:rerun-if-changed={}", release_path.display());
    let release = fs::read_to_string(&release_path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", release_path.display()));
    let published = json_string_field(&release, "published")
        .unwrap_or_else(|| panic!("{} has no published version", release_path.display()));
    let zip_path = manifest
        .join("../docs/extension")
        .join(format!("zylra-extension-{published}-chrome.zip"));
    println!("cargo:rerun-if-changed={}", zip_path.display());
    let bytes = fs::read(&zip_path).unwrap_or_else(|error| {
        panic!(
            "cannot read {}: {error}. Keep the published extension zip in docs/extension.",
            zip_path.display()
        )
    });
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let staged = out_dir.join("bundled-extension.zip");
    if fs::read(&staged)
        .map(|existing| existing == bytes)
        .unwrap_or(false)
    {
        return;
    }
    fs::write(&staged, &bytes)
        .unwrap_or_else(|error| panic!("cannot write {}: {error}", staged.display()));
}

/// Reads a top-level string field from the flat release.json without pulling
/// a JSON parser into the build script's dependencies.
fn json_string_field(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let start = text.find(&needle)? + needle.len();
    let rest = &text[start..];
    let colon = rest.find(':')?;
    let rest = &rest[colon + 1..];
    let open = rest.find('"')?;
    let rest = &rest[open + 1..];
    let close = rest.find('"')?;
    Some(rest[..close].to_string())
}

/// Tauri copies `bundle.externalBin` next to the application binary, which is
/// where `ext_install` looks first. The file is a build artifact, so it is not
/// in git; this stages it before Tauri validates the path. Without it a plain
/// `cargo build`, `clippy` or `test` on a clean checkout fails inside
/// `tauri-build` with a message that has nothing to do with the actual cause.
fn stage_native_host() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let target = env::var("TARGET").expect("TARGET");
    let exe = if target.contains("windows") {
        ".exe"
    } else {
        ""
    };
    let staged = manifest
        .join("binaries")
        .join(format!("zylra-host-{target}{exe}"));

    println!("cargo:rerun-if-changed=../native-host/Cargo.toml");
    println!("cargo:rerun-if-changed=../native-host/src");

    if staged.is_file() {
        return;
    }

    let host_manifest = manifest.join("../native-host/Cargo.toml");
    if !host_manifest.is_file() {
        panic!(
            "zylra-host source is missing at {}. Run `node scripts/build-sidecar.mjs` from the \
             repository root so the native messaging host can be bundled.",
            host_manifest.display()
        );
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("native-host");
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());

    let status = Command::new(cargo)
        .arg("build")
        .arg("--release")
        .arg("--manifest-path")
        .arg(&host_manifest)
        .arg("--target")
        .arg(&target)
        .arg("--target-dir")
        .arg(&out_dir)
        // A nested cargo must not inherit the outer build's target directory or
        // compiler wrappers; both would deadlock or run clippy on the host.
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET")
        .env_remove("CARGO_MAKEFLAGS")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("CLIPPY_ARGS")
        .env("CARGO_TERM_COLOR", "never")
        .status()
        .unwrap_or_else(|error| {
            panic!(
                "could not run cargo to build zylra-host: {error}. Run \
                 `node scripts/build-sidecar.mjs` from the repository root instead."
            )
        });

    if !status.success() {
        panic!(
            "cargo failed to build zylra-host for {target}. Run \
             `node scripts/build-sidecar.mjs` from the repository root to see the compiler output."
        );
    }

    let built = out_dir
        .join(&target)
        .join("release")
        .join(format!("zylra-host{exe}"));

    if let Some(parent) = staged.parent() {
        fs::create_dir_all(parent).expect("cannot create src-tauri/binaries");
    }
    fs::copy(&built, &staged).unwrap_or_else(|error| {
        panic!(
            "cannot copy {} to {}: {error}",
            built.display(),
            staged.display()
        )
    });

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&staged, fs::Permissions::from_mode(0o755));
    }
}
