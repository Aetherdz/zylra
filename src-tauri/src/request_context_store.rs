//! Encrypted-at-rest storage for browser-captured request contexts.
//!
//! Cookies are secrets: they are never written to SQLite in plaintext, never
//! logged, and the key lives in a private (`0600` on Unix) file under the app
//! data folder. Rows exist only while a job can still be retried or resumed;
//! completing or removing a job deletes its row.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};

use crate::models::RequestContext;

const KEY_FILE: &str = "request-context.key";
const KEY_LEN: usize = 32;
const BLOB_VERSION: u8 = 1;

fn key_path(data_dir: &Path) -> PathBuf {
    data_dir.join(KEY_FILE)
}

fn read_key(data_dir: &Path) -> Result<Option<[u8; KEY_LEN]>, String> {
    match std::fs::read(key_path(data_dir)) {
        Ok(bytes) if bytes.len() == KEY_LEN => {
            let mut key = [0_u8; KEY_LEN];
            key.copy_from_slice(&bytes);
            Ok(Some(key))
        }
        Ok(_) => Err("stored request context key is corrupt".to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("cannot read request context key: {error}")),
    }
}

fn create_private_key_file(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn load_or_create_key(data_dir: &Path) -> Result<[u8; KEY_LEN], String> {
    if let Some(key) = read_key(data_dir)? {
        return Ok(key);
    }
    let path = key_path(data_dir);
    let mut key = [0_u8; KEY_LEN];
    getrandom::getrandom(&mut key)
        .map_err(|error| format!("cannot generate request context key: {error}"))?;
    match create_private_key_file(&path) {
        Ok(mut file) => {
            if let Err(error) = file.write_all(&key).and_then(|_| file.sync_all()) {
                let _ = std::fs::remove_file(&path);
                return Err(format!("cannot write request context key: {error}"));
            }
            Ok(key)
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            // Another thread or instance created the key first; use theirs.
            read_key(data_dir)?.ok_or_else(|| "request context key disappeared".to_string())
        }
        Err(error) => Err(format!("cannot create request context key: {error}")),
    }
}

fn encode_context(context: &RequestContext) -> Vec<u8> {
    let mut out = Vec::new();
    for field in [
        &context.referrer,
        &context.user_agent,
        &context.cookie,
        &context.captured_url,
    ] {
        out.extend_from_slice(&(field.len() as u32).to_le_bytes());
        out.extend_from_slice(field.as_bytes());
    }
    out
}

fn decode_context(bytes: &[u8]) -> Option<RequestContext> {
    let mut rest = bytes;
    let mut fields: Vec<String> = Vec::with_capacity(4);
    for _ in 0..4 {
        if rest.len() < 4 {
            return None;
        }
        let len = u32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]) as usize;
        rest = &rest[4..];
        if rest.len() < len {
            return None;
        }
        fields.push(String::from_utf8(rest[..len].to_vec()).ok()?);
        rest = &rest[len..];
    }
    if !rest.is_empty() {
        return None;
    }
    let mut fields = fields.into_iter();
    Some(RequestContext {
        referrer: fields.next()?,
        user_agent: fields.next()?,
        cookie: fields.next()?,
        captured_url: fields.next()?,
    })
}

/// Encrypts a context for the `request_contexts` table. The returned blob is
/// what the database stores; cookie bytes never appear inside it.
pub(crate) fn seal(data_dir: &Path, context: &RequestContext) -> Result<Vec<u8>, String> {
    let key = load_or_create_key(data_dir)?;
    let mut nonce_bytes = [0_u8; NONCE_LEN];
    getrandom::getrandom(&mut nonce_bytes)
        .map_err(|error| format!("cannot generate request context nonce: {error}"))?;
    let key = LessSafeKey::new(
        UnboundKey::new(&AES_256_GCM, &key)
            .map_err(|_| "invalid request context key".to_string())?,
    );
    let mut in_out = encode_context(context);
    key.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce_bytes),
        Aad::empty(),
        &mut in_out,
    )
    .map_err(|_| "cannot encrypt request context".to_string())?;
    let mut blob = Vec::with_capacity(1 + NONCE_LEN + in_out.len());
    blob.push(BLOB_VERSION);
    blob.extend_from_slice(&nonce_bytes);
    blob.extend_from_slice(&in_out);
    Ok(blob)
}

/// Decrypts a stored context. Missing keys, corruption and tampering all yield
/// `None` so callers fall back to an unauthenticated request instead of
/// trusting modified data.
pub(crate) fn open(data_dir: &Path, blob: &[u8]) -> Option<RequestContext> {
    if blob.len() < 1 + NONCE_LEN || blob[0] != BLOB_VERSION {
        return None;
    }
    let key = read_key(data_dir).ok().flatten()?;
    let mut nonce_bytes = [0_u8; NONCE_LEN];
    nonce_bytes.copy_from_slice(&blob[1..1 + NONCE_LEN]);
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &key).ok()?);
    let mut in_out = blob[1 + NONCE_LEN..].to_vec();
    let plaintext = key
        .open_in_place(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::empty(),
            &mut in_out,
        )
        .ok()?;
    decode_context(plaintext)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("zylra-context-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sealed_context_round_trips_and_hides_cookie_bytes() {
        let dir = temp_dir("roundtrip");
        let context = RequestContext {
            referrer: "https://site.example/page".to_string(),
            user_agent: "CaptureTest/1.0".to_string(),
            cookie: "session=topsecret-cookie; theme=dark".to_string(),
            captured_url: "https://site.example/file.bin".to_string(),
        };
        let blob = seal(&dir, &context).unwrap();
        assert!(
            !blob
                .windows(b"topsecret-cookie".len())
                .any(|window| window == b"topsecret-cookie"),
            "cookie bytes must not be stored in plaintext"
        );
        let opened = open(&dir, &blob).unwrap();
        assert_eq!(opened.referrer, context.referrer);
        assert_eq!(opened.user_agent, context.user_agent);
        assert_eq!(opened.cookie, context.cookie);
        assert_eq!(opened.captured_url, context.captured_url);

        // Any tampering makes the blob undecryptable instead of returning
        // attacker-controlled headers.
        let mut tampered = blob.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0x5A;
        assert!(open(&dir, &tampered).is_none());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join(KEY_FILE))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
