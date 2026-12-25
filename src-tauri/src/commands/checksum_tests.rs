use super::*;
use crate::checksum::ChecksumAlgorithm;
use crate::db::Db;

#[test]
fn options_validate_checksums_and_store_the_digest() {
    let dir = std::env::temp_dir().join(format!("zylra-checksum-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let settings = Settings::defaults(dir.to_string_lossy().into_owned());
    let base = download_options_from_settings(&settings);
    assert!(base.expected_checksum.is_empty());
    assert_eq!(base.checksum_algorithm, "auto");

    let sha1 = "da39a3ee5e6b4b0d3255bfef95601890afd80709";
    let mut explicit = base.clone();
    explicit.expected_checksum = sha1.to_string();
    explicit.checksum_algorithm = "sha1".to_string();
    let normalized = normalize_options(explicit).unwrap();
    let expected = normalized.expected_checksum.clone().unwrap();
    assert_eq!(expected.algorithm, ChecksumAlgorithm::Sha1);
    assert_eq!(expected.digest, sha1);

    let item = build_queue_item(
        &normalized,
        "https://example.com/payload.bin".to_string(),
        "payload.bin".to_string(),
        String::new(),
        String::new(),
        "idm",
        "Programs".to_string(),
        "b1",
        "b1",
        String::new(),
        "{}",
    );
    assert_eq!(item.expected_sha256, sha1);

    let mut auto = base.clone();
    auto.expected_checksum = sha1.to_ascii_uppercase();
    let normalized = normalize_options(auto).unwrap();
    assert_eq!(normalized.expected_checksum.unwrap().digest, sha1);

    let mut wrong_algorithm = base.clone();
    wrong_algorithm.expected_checksum = sha1.to_string();
    wrong_algorithm.checksum_algorithm = "md5".to_string();
    let error = normalize_options(wrong_algorithm).unwrap_err();
    assert!(
        error.starts_with("checksum.invalid:"),
        "unexpected: {error}"
    );

    let mut bad_hex = base;
    bad_hex.expected_checksum = "zzzz".to_string();
    let error = normalize_options(bad_hex).unwrap_err();
    assert!(
        error.starts_with("checksum.invalid:"),
        "unexpected: {error}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ytdlp_checksum_verification_accepts_and_removes_mismatched_files() {
    let dir = std::env::temp_dir().join(format!("zylra-ytdlp-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = Db::open(&dir.join("test.db")).unwrap();
    db.init(&dir.to_string_lossy()).unwrap();
    let settings = Settings::defaults(dir.to_string_lossy().into_owned());
    let normalized = normalize_options(download_options_from_settings(&settings)).unwrap();
    let body = b"checksum payload";
    let digest = crate::checksum::hash_bytes(ChecksumAlgorithm::Md5, body);

    let mut item = build_queue_item(
        &normalized,
        "https://example.com/payload.bin".to_string(),
        "payload.bin".to_string(),
        String::new(),
        String::new(),
        "ytdlp",
        "Programs".to_string(),
        "b1",
        "b1",
        String::new(),
        "{}",
    );
    item.expected_sha256 = digest.clone();
    let id = db.insert_queue(&item).unwrap();
    let row = db.get_queue_row(id).unwrap().unwrap();
    assert_eq!(row.expected_sha256, digest);

    let good_file = dir.join("payload.bin");
    std::fs::write(&good_file, body).unwrap();
    let verified = verify_expected_checksum(&row, &good_file.to_string_lossy()).unwrap();
    assert_eq!(verified.as_deref(), Some(digest.as_str()));
    db.set_verified_sha256(id, &digest).unwrap();
    let listed = db.list_queue().unwrap();
    assert_eq!(listed[0].verified_checksum, digest);

    let bad_row = crate::models::QueueRow {
        expected_sha256: "0000000000000000000000000000000000000000".to_string(),
        ..row
    };
    let bad_file = dir.join("bad.bin");
    std::fs::write(&bad_file, body).unwrap();
    let error = verify_expected_checksum(&bad_row, &bad_file.to_string_lossy()).unwrap_err();
    assert!(
        error.starts_with("checksum.mismatch:"),
        "unexpected: {error}"
    );
    assert!(!bad_file.exists());

    let no_checksum = crate::models::QueueRow {
        expected_sha256: String::new(),
        ..bad_row
    };
    assert_eq!(
        verify_expected_checksum(&no_checksum, &good_file.to_string_lossy()).unwrap(),
        None
    );
    let _ = std::fs::remove_dir_all(dir);
}
