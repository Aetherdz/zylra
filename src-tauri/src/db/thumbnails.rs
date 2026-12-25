use super::*;

/// Decodes a legacy `data:image/...;base64,` thumbnail into its raw bytes.
/// Anything that is not a base64-encoded image data URL is ignored.
pub(super) fn decode_embedded_thumbnail(value: &str) -> Option<Vec<u8>> {
    use base64::Engine as _;

    let rest = value.trim().strip_prefix("data:")?;
    let (header, payload) = rest.split_once(',')?;
    let (mime, options) = header.split_once(';')?;
    let is_base64 = options
        .split(';')
        .any(|part| part.trim().eq_ignore_ascii_case("base64"));
    if !mime.trim().to_ascii_lowercase().starts_with("image/") || !is_base64 {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .ok()?;
    if bytes.is_empty() {
        return None;
    }
    Some(bytes)
}

pub(super) fn write_thumbnail_file(dir: &Path, file_name: &str, bytes: &[u8]) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let path = dir.join(file_name);
    std::fs::write(&path, bytes).ok()?;
    Some(path)
}

pub(super) fn save_thumbnail(
    thumbnails_dir: &Path,
    file_name: &str,
    thumbnail_url: &str,
) -> Option<String> {
    let bytes = decode_embedded_thumbnail(thumbnail_url)?;
    let path = write_thumbnail_file(thumbnails_dir, file_name, &bytes)?;
    Some(path.to_string_lossy().into_owned())
}

/// Path of a stored preview file inside `<data dir>/thumbnails/`. Anything
/// else (remote URLs, data URLs, user files) is never deleted by cleanup.
pub(super) fn thumbnail_file_in_data_dir(data_dir: &Path, thumbnail_url: &str) -> Option<PathBuf> {
    let trimmed = thumbnail_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = PathBuf::from(trimmed);
    let thumbnails_dir = data_dir.join("thumbnails");
    if path.parent() != Some(thumbnails_dir.as_path()) {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_prefix('q').or_else(|| name.strip_prefix('h'))?;
    let digits = stem.strip_suffix(".jpg")?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(path)
}

/// Removes a preview file once no queue row or history row points at it.
pub(super) fn cleanup_thumbnail_file(
    conn: &Connection,
    data_dir: Option<&Path>,
    thumbnail_url: &str,
) {
    let Some(data_dir) = data_dir else {
        return;
    };
    let Some(path) = thumbnail_file_in_data_dir(data_dir, thumbnail_url) else {
        return;
    };
    let still_used: i64 = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM queue WHERE thumbnail_url = ?1)
                 OR EXISTS(SELECT 1 FROM history WHERE thumbnail_url = ?1)",
            params![thumbnail_url],
            |row| row.get(0),
        )
        .unwrap_or(1);
    if still_used == 0 {
        let _ = std::fs::remove_file(path);
    }
}

/// Moves legacy base64 thumbnails out of SQLite. Older builds stored frame
/// captures as `data:image/...;base64,` strings on the queue and history rows;
/// writing them to `<data dir>/thumbnails/` and keeping only the file path
/// keeps the database small. Runs on every init, but only selects rows that
/// still hold a `data:` value, so it is idempotent. Rows that cannot be decoded
/// or written are left untouched.
pub(super) fn migrate_embedded_thumbnails(
    conn: &Connection,
    data_dir: &Path,
) -> Result<(), String> {
    let queue_rows: Vec<(i64, String)> = {
        let mut statement = conn
            .prepare(
                "SELECT id, thumbnail_url FROM queue
                 WHERE substr(thumbnail_url, 1, 5) = 'data:'
                 ORDER BY id ASC",
            )
            .map_err(|error| format!("cannot prepare thumbnail migration query: {error}"))?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|error| format!("cannot read queue thumbnails: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot read queue thumbnails: {error}"))?
    };
    let history_rows: Vec<(i64, Option<i64>, String)> = {
        let mut statement = conn
            .prepare(
                "SELECT id, queue_id, thumbnail_url FROM history
                 WHERE substr(thumbnail_url, 1, 5) = 'data:'
                 ORDER BY id ASC",
            )
            .map_err(|error| format!("cannot prepare history thumbnail query: {error}"))?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, Option<i64>>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(|error| format!("cannot read history thumbnails: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot read history thumbnails: {error}"))?
    };
    if queue_rows.is_empty() && history_rows.is_empty() {
        return Ok(());
    }
    let thumbnails_dir = data_dir.join("thumbnails");
    let mut queue_paths: HashMap<i64, String> = HashMap::new();
    for (queue_id, thumbnail_url) in queue_rows {
        let file_name = format!("q{queue_id}.jpg");
        let Some(path) = save_thumbnail(&thumbnails_dir, &file_name, &thumbnail_url) else {
            continue;
        };
        conn.execute(
            "UPDATE queue SET thumbnail_url = ?2 WHERE id = ?1",
            params![queue_id, path],
        )
        .map_err(|error| format!("cannot migrate queue thumbnail: {error}"))?;
        queue_paths.insert(queue_id, path);
    }
    for (history_id, queue_id, thumbnail_url) in history_rows {
        let mut path = queue_id.and_then(|queue_id| queue_paths.get(&queue_id).cloned());
        if path.is_none() {
            let file_name = format!("h{history_id}.jpg");
            path = save_thumbnail(&thumbnails_dir, &file_name, &thumbnail_url);
        }
        let Some(path) = path else {
            continue;
        };
        conn.execute(
            "UPDATE history SET thumbnail_url = ?2 WHERE id = ?1",
            params![history_id, path],
        )
        .map_err(|error| format!("cannot migrate history thumbnail: {error}"))?;
    }
    Ok(())
}
