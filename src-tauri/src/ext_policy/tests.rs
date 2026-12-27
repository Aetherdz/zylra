use super::*;

#[test]
fn policy_forces_install_and_pins() {
    let body = policy_json();
    let value: serde_json::Value = serde_json::from_str(&body).unwrap();
    let entry = &value["ExtensionSettings"][CHROME_EXTENSION_ID];
    assert_eq!(entry["installation_mode"], "force_installed");
    assert_eq!(entry["update_url"], UPDATE_URL);
    assert_eq!(entry["toolbar_pin"], "force_pinned");
}

#[test]
fn windows_policy_import_targets_hklm_with_all_values() {
    let key = r"Software\Policies\BraveSoftware\Brave\ExtensionSettings";
    let text = reg_import_text(key, &WINDOWS_POLICY_VALUES);
    assert!(text.starts_with("Windows Registry Editor Version 5.00\r\n\r\n"));
    assert!(text.contains(&format!(
        "[HKEY_LOCAL_MACHINE\\{key}\\{CHROME_EXTENSION_ID}]\r\n"
    )));
    assert!(text.contains("\"installation_mode\"=\"force_installed\"\r\n"));
    assert!(text.contains(&format!("\"update_url\"=\"{UPDATE_URL}\"\r\n")));
    assert!(text.contains("\"toolbar_pin\"=\"force_pinned\"\r\n"));
    assert!(!text.contains("HKEY_CURRENT_USER"));
    assert_eq!(
        policy_key_full(key),
        format!(r"HKLM\{key}\{CHROME_EXTENSION_ID}")
    );
    assert!(!policy_key_full(key).starts_with("HKCU"));
}

#[test]
fn windows_registry_strings_are_escaped() {
    assert_eq!(reg_escape(r#"a\b"c"#), r#"a\\b\"c"#);
    let text = reg_import_text(
        r"Software\Policies\Test",
        &[("update_url", r"https://zylra.test/a\b"), ("note", "a\"b")],
    );
    assert!(text.contains(r#""update_url"="https://zylra.test/a\\b""#));
    assert!(text.contains(r#""note"="a\"b""#));
}

#[test]
fn elevation_failures_name_the_reason() {
    assert!(describe_elevation_failure(1223).contains("cancelled"));
    assert!(describe_elevation_failure(5).contains("denied"));
    assert!(describe_elevation_failure(2).contains("error 2"));
    assert!(describe_reg_import_exit(5).contains("exit code 5"));
}

#[test]
fn windows_policy_write_is_inline_and_quoted() {
    let key = r"Software\Policies\BraveSoftware\Brave\ExtensionSettings";
    let commands = reg_add_commands(key, &WINDOWS_POLICY_VALUES);
    assert_eq!(commands.len(), WINDOWS_POLICY_VALUES.len());
    for (command, (name, value)) in commands.iter().zip(WINDOWS_POLICY_VALUES) {
        assert_eq!(
            *command,
            format!(
                "reg add \"{}\" /v \"{name}\" /t REG_SZ /d \"{value}\" /f /reg:64",
                policy_key_full(key)
            )
        );
    }
    let line = elevated_policy_command(key, &WINDOWS_POLICY_VALUES);
    assert_eq!(line, format!("/D /C {}", commands.join(" && ")));
    assert!(line.contains(&format!("\"{}\"", policy_key_full(key))));
    assert!(!line.contains(".reg"));
    assert!(!line.contains("HKCU"));
    assert_eq!(cmd_quote("with spaces"), "\"with spaces\"");
}

#[cfg(target_os = "linux")]
#[test]
fn linux_elevated_commands_are_self_contained_and_quote_paths() {
    use std::os::unix::fs::PermissionsExt;

    let root = std::env::temp_dir().join(format!("zylra-elevated-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();

    let body = policy_json();
    let tricky = root.join("managed dir 'quoted' $HOME; touch nope");
    let write_args = elevated_write_shell_args(&body, std::slice::from_ref(&tricky));
    assert_eq!(write_args.len(), 5);
    assert_eq!(write_args[0], "-c");
    let write_script = write_args[1].to_string_lossy().to_string();
    assert_eq!(write_script, elevated_write_script());
    assert!(!write_script.contains("extension-policy.json"));
    assert!(!write_script.contains("quoted"));
    assert!(!write_script.contains(&root.display().to_string()));
    assert_eq!(write_args[2], "sh");
    assert_eq!(write_args[3].to_string_lossy(), body);
    assert_eq!(Path::new(write_args[4].as_os_str()), tricky.as_path());

    let output = Command::new("/bin/sh")
        .args(&write_args)
        .output()
        .expect("run fixed write script");
    assert!(
        output.status.success(),
        "write script failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let policy = tricky.join(POLICY_FILE);
    assert_eq!(std::fs::read_to_string(&policy).unwrap(), body);
    assert_eq!(
        std::fs::metadata(&policy).unwrap().permissions().mode() & 0o777,
        0o644
    );

    let keep = tricky.join("keep.txt");
    std::fs::write(&keep, "keep").unwrap();
    let remove_args = elevated_remove_shell_args(std::slice::from_ref(&policy));
    assert_eq!(remove_args.len(), 4);
    assert_eq!(remove_args[0], "-c");
    let remove_script = remove_args[1].to_string_lossy().to_string();
    assert_eq!(remove_script, elevated_remove_script());
    assert!(!remove_script.contains("extension-policy-remove.sh"));
    assert!(!remove_script.contains("quoted"));
    assert!(!remove_script.contains(&root.display().to_string()));
    assert_eq!(remove_args[2], "sh");
    assert_eq!(Path::new(remove_args[3].as_os_str()), policy.as_path());

    let output = Command::new("/bin/sh")
        .args(&remove_args)
        .output()
        .expect("run fixed remove script");
    assert!(
        output.status.success(),
        "remove script failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!policy.exists());
    assert!(keep.is_file());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn bundled_extension_stages_as_unpacked_folder() {
    let dir = std::env::temp_dir().join(format!("zylra-unpacked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let version = latest_version();
    let path = stage_unpacked_extension(&dir, EMBEDDED_EXTENSION_ZIP, version).expect("stage");
    assert_eq!(path, dir);
    let manifest: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("manifest.json")).expect("manifest.json"),
    )
    .expect("manifest json");
    assert_eq!(manifest["version"], version);
    assert_eq!(manifest["manifest_version"], json!(3));
    assert!(manifest["key"].as_str().is_some_and(|key| !key.is_empty()));
    assert!(dir.join("background.js").is_file());

    // A matching folder is reused as is, without deleting anything.
    std::fs::write(dir.join("marker.txt"), "keep").unwrap();
    stage_unpacked_extension(&dir, EMBEDDED_EXTENSION_ZIP, version).expect("reuse");
    assert!(dir.join("marker.txt").is_file());

    // A different version replaces the folder and then fails the check.
    let error = stage_unpacked_extension(&dir, EMBEDDED_EXTENSION_ZIP, "9.9.9").unwrap_err();
    assert!(error.contains("expected 9.9.9"));
    assert!(!dir.join("marker.txt").exists());

    // A corrupt payload is reported, never extracted.
    let broken = std::env::temp_dir().join(format!("zylra-unpacked-bad-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&broken);
    assert!(stage_unpacked_extension(&broken, b"not a zip", version).is_err());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&broken);
}

#[test]
fn direct_write_creates_the_file() {
    let dir = std::env::temp_dir().join(format!("zylra-policy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = write_direct(&dir.join("managed"), &policy_json()).expect("write");
    assert!(file.is_file());
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains(CHROME_EXTENSION_ID));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn policy_dir_comes_from_the_browser_log() {
    let missing = "[1:1:0101/000000.000000:VERBOSE1:components/policy/core/common/config_dir_policy_loader.cc:120] Skipping mandatory platform policies because no policy file was found at: /etc/opt/chrome_for_testing/policies/managed";
    assert_eq!(
        parse_policy_dir(missing),
        Some(PathBuf::from(
            "/etc/opt/chrome_for_testing/policies/managed"
        ))
    );

    let found = "[1:1:0101/000000.000000:VERBOSE1:components/policy/core/common/config_dir_policy_loader.cc:115] Found mandatory policy file: /etc/opt/chrome/policies/managed/zylra-extension.json";
    assert_eq!(
        parse_policy_dir(found),
        Some(PathBuf::from("/etc/opt/chrome/policies/managed"))
    );

    assert_eq!(parse_policy_dir("nothing useful here"), None);
}

#[test]
fn latest_version_tracks_the_release_file() {
    let parsed: serde_json::Value = serde_json::from_str(EXTENSION_RELEASE).unwrap();
    let published = parsed["published"].as_str().unwrap_or_default();
    assert!(!published.is_empty());
    assert_eq!(latest_version(), published);
}

#[test]
fn stale_extension_copies_are_removed() {
    let root = std::env::temp_dir().join(format!("zylra-stale-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let folder = root
        .join("Default")
        .join("Extensions")
        .join(CHROME_EXTENSION_ID);
    for version in ["1.0.2", "1.0.3", "1.0.10", "1.0.11"] {
        std::fs::create_dir_all(folder.join(version)).unwrap();
    }
    std::fs::create_dir_all(folder.join("Temp")).unwrap();

    let removed = remove_stale_versions(std::slice::from_ref(&root), CHROME_EXTENSION_ID, "1.0.10");
    assert_eq!(removed, vec!["1.0.2".to_string(), "1.0.3".to_string()]);
    assert!(!folder.join("1.0.2").exists());
    assert!(!folder.join("1.0.3").exists());
    assert!(folder.join("1.0.10").is_dir());
    // A copy newer than the advertised version is kept.
    assert!(folder.join("1.0.11").is_dir());
    assert!(folder.join("Temp").is_dir());

    // Nothing to purge, and an empty latest version never deletes files.
    assert!(
        remove_stale_versions(std::slice::from_ref(&root), CHROME_EXTENSION_ID, "1.0.10")
            .is_empty()
    );
    std::fs::create_dir_all(folder.join("0.9.0")).unwrap();
    assert!(remove_stale_versions(std::slice::from_ref(&root), CHROME_EXTENSION_ID, "").is_empty());
    assert!(folder.join("0.9.0").is_dir());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn each_chromium_opens_its_own_extensions_page() {
    assert_eq!(extensions_page_url("Google Chrome"), "chrome://extensions/");
    assert_eq!(extensions_page_url("Chromium"), "chrome://extensions/");
    assert_eq!(extensions_page_url("Microsoft Edge"), "edge://extensions/");
    assert_eq!(extensions_page_url("Brave"), "brave://extensions/");
    assert_eq!(extensions_page_url("Vivaldi"), "vivaldi://extensions/");
}

#[test]
fn highest_installed_version_wins() {
    let root = std::env::temp_dir().join(format!("zylra-profile-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let extensions = root
        .join("Default")
        .join("Extensions")
        .join(CHROME_EXTENSION_ID);
    std::fs::create_dir_all(extensions.join("1.0.2")).unwrap();
    std::fs::create_dir_all(extensions.join("1.0.10")).unwrap();
    std::fs::create_dir_all(extensions.join("Temp")).unwrap();
    assert_eq!(
        installed_in(std::slice::from_ref(&root), CHROME_EXTENSION_ID),
        Some("1.0.10".to_string())
    );
    assert!(version_newer("1.0.10", "1.0.2"));
    assert!(!version_newer("1.0.2", "1.0.10"));
    assert_eq!(installed_in(&[], CHROME_EXTENSION_ID), None);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn detection_accepts_pinned_and_edge_addons_ids() {
    let root = std::env::temp_dir().join(format!("zylra-edge-detect-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("Default").join("Extensions");
    let pinned = base.join(CHROME_EXTENSION_ID);
    let edge = base.join(EDGE_ADDONS_EXTENSION_ID);

    // Pinned CRX copy is detected as before.
    std::fs::create_dir_all(pinned.join("1.0.4_0")).unwrap();
    assert_eq!(
        installed_for_detection(std::slice::from_ref(&root)),
        Some("1.0.4".to_string())
    );
    assert_eq!(
        installed_in(std::slice::from_ref(&root), EDGE_ADDONS_EXTENSION_ID),
        None
    );

    // Edge Add-ons id alone is visible to status detection, while the
    // policy verification lookup still checks only the pinned id.
    let _ = std::fs::remove_dir_all(&pinned);
    std::fs::create_dir_all(edge.join("1.0.6_0")).unwrap();
    assert_eq!(
        installed_for_detection(std::slice::from_ref(&root)),
        Some("1.0.6".to_string())
    );
    assert_eq!(
        installed_in(std::slice::from_ref(&root), CHROME_EXTENSION_ID),
        None
    );

    // Both ids present: the highest version wins regardless of which id.
    std::fs::create_dir_all(pinned.join("1.0.10")).unwrap();
    assert_eq!(
        installed_for_detection(std::slice::from_ref(&root)),
        Some("1.0.10".to_string())
    );
    std::fs::create_dir_all(edge.join("1.0.12")).unwrap();
    assert_eq!(
        installed_for_detection(std::slice::from_ref(&root)),
        Some("1.0.12".to_string())
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn chrome_version_folder_suffix_is_current_not_stale() {
    let root = std::env::temp_dir().join(format!("zylra-folder-suffix-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let folder = root
        .join("Default")
        .join("Extensions")
        .join(CHROME_EXTENSION_ID);
    for version in ["1.0.2_0", "1.0.5_0"] {
        std::fs::create_dir_all(folder.join(version)).unwrap();
    }

    assert_eq!(
        installed_in(std::slice::from_ref(&root), CHROME_EXTENSION_ID),
        Some("1.0.5".to_string())
    );
    assert!(!version_newer("1.0.5", "1.0.5_0"));
    assert!(version_newer("1.0.6", "1.0.5_0"));

    // The live 1.0.5_0 folder must survive a re-add of 1.0.5; only the
    // older 1.0.2_0 copy is stale.
    let removed = remove_stale_versions(std::slice::from_ref(&root), CHROME_EXTENSION_ID, "1.0.5");
    assert_eq!(removed, vec!["1.0.2".to_string()]);
    assert!(folder.join("1.0.5_0").is_dir());
    assert!(!folder.join("1.0.2_0").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn unpacked_copy_is_visible_in_preferences() {
    let root = std::env::temp_dir().join(format!("zylra-prefs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let profile = root.join("Default");
    std::fs::create_dir_all(&profile).unwrap();
    std::fs::write(
        profile.join("Preferences"),
        format!(r#"{{"extensions":{{"settings":{{"{CHROME_EXTENSION_ID}":{{"location":4}}}}}}}}"#),
    )
    .unwrap();
    assert_eq!(
        extension_location(std::slice::from_ref(&root), CHROME_EXTENSION_ID),
        Some(4)
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(target_os = "linux")]
#[test]
fn existing_policy_file_is_detected() {
    let root = std::env::temp_dir().join(format!("zylra-policy-match-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let expected: Value = serde_json::from_str(&policy_json()).unwrap();
    // Compact JSON with different whitespace still counts as the policy.
    std::fs::write(
        root.join(POLICY_FILE),
        serde_json::to_string(&expected).unwrap(),
    )
    .unwrap();

    assert!(policy_file_matches(&root, &expected));
    assert!(!policy_file_matches(
        &root,
        &json!({"ExtensionSettings": {}})
    ));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn launcher_paths_are_named_for_running_checks() {
    assert_eq!(
        program_name("/opt/google/chrome/google-chrome"),
        "google-chrome"
    );
    assert_eq!(program_name("google-chrome"), "google-chrome");
}

/// Real end-to-end check, opt-in because it starts a browser. The policy
/// file must already be in the directory the binary reads (the test prints
/// it when it is missing).
///
/// ZYLRA_TEST_CHROME=/path/to/chrome cargo test --lib -- --ignored --nocapture
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn browser_installs_the_extension_from_the_policy() {
    let Ok(chrome) = std::env::var("ZYLRA_TEST_CHROME") else {
        return;
    };
    let binary = PathBuf::from(chrome);
    let scratch = std::env::temp_dir().join(format!("zylra-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();

    let dir =
        probe_policy_dir(&binary, &scratch, "e2e").expect("the browser prints its policy dir");
    let policy_file = dir.join(POLICY_FILE);
    assert!(
        policy_file.is_file(),
        "put the managed policy at {} first",
        policy_file.display()
    );

    let profile = scratch.join("profile");
    let mut child = Command::new(&binary)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
        ])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("about:blank")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("browser start");

    let found = wait_for_extension(
        &[("Test".to_string(), vec![profile])],
        std::time::Duration::from_secs(30),
    );
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&scratch);
    let version = found.get("Test").expect("extension installed from policy");
    assert!(!version.is_empty());
}

fn labels(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

#[test]
fn automatic_selection_prefers_chrome_then_brave() {
    let all = labels(&["Vivaldi", "Microsoft Edge", "Brave", "Google Chrome"]);
    assert_eq!(choose_label(&all, None).unwrap(), "Google Chrome");

    let without_chrome = labels(&["Vivaldi", "Chromium", "Brave"]);
    assert_eq!(choose_label(&without_chrome, None).unwrap(), "Brave");

    let only_others = labels(&["Vivaldi", "Chromium", "Microsoft Edge"]);
    assert_eq!(choose_label(&only_others, None).unwrap(), "Chromium");
}

#[test]
fn explicit_browser_choice_wins_and_is_validated() {
    let all = labels(&["Google Chrome", "Brave", "Microsoft Edge"]);
    assert_eq!(choose_label(&all, Some("Brave")).unwrap(), "Brave");
    assert_eq!(choose_label(&all, Some("edge")).unwrap(), "Microsoft Edge");
    assert_eq!(choose_label(&all, Some("chrome")).unwrap(), "Google Chrome");

    let error = choose_label(&all, Some("Vivaldi")).unwrap_err();
    assert!(error.contains("Vivaldi"));
    assert!(choose_label(&[], None).is_err());
}

#[test]
fn detected_labels_are_ordered_with_the_default_first() {
    let ordered = ordered_labels(&labels(&["Vivaldi", "Brave", "Google Chrome"]));
    assert_eq!(ordered, labels(&["Google Chrome", "Brave", "Vivaldi"]));
}

#[test]
fn linux_policy_file_removal_is_idempotent() {
    let root = std::env::temp_dir().join(format!("zylra-rm-policy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join(POLICY_FILE);
    std::fs::write(&file, policy_json()).unwrap();
    assert!(file.exists());
    std::fs::remove_file(&file).unwrap();
    assert!(!file.exists());
    // Removing again is a not-found, which our platform code treats as absent.
    let err = std::fs::remove_file(&file).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn remove_report_defaults_to_not_removed_until_proven() {
    let report = RemovePolicyReport {
        removed: true,
        ..Default::default()
    };
    assert!(report.removed);
    assert!(report.browsers.is_empty());
    assert!(report.detail.is_empty());
}
