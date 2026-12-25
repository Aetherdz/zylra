use super::*;

pub(super) fn has_header_control_chars(value: &str) -> bool {
    value.chars().any(char::is_control)
}

/// RAII guard for a short-lived Netscape cookie jar. The file is removed on
/// drop so captured credentials never persist on disk.
#[allow(dead_code)]
pub struct TempCookieFile {
    path: PathBuf,
}

#[allow(dead_code)]
impl TempCookieFile {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempCookieFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[allow(dead_code)]
pub(super) fn valid_cookie_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

#[allow(dead_code)]
pub(super) fn valid_cookie_value(value: &str) -> bool {
    value
        .bytes()
        .all(|byte| (0x20..=0x7e).contains(&byte) && byte != b';')
}

/// Converts a `name=value; name2=value2` Cookie header into a Netscape cookie
/// jar for one URL host, writes it 0600 and deletes it on drop.
#[allow(dead_code)]
pub fn write_temp_cookies(
    app_data_dir: &Path,
    url: &str,
    cookie_header: &str,
) -> Result<TempCookieFile, String> {
    let parsed = url::Url::parse(url.trim())
        .map_err(|_| "cannot write cookies for an invalid URL".to_string())?;
    let scheme = parsed.scheme().to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err("cookies can only be written for http or https URLs".to_string());
    }
    let host = parsed
        .host_str()
        .filter(|host| !host.is_empty())
        .ok_or_else(|| "cookie URL has no host".to_string())?;
    let is_ip = host.parse::<std::net::IpAddr>().is_ok();
    let domain = if is_ip {
        host.to_string()
    } else {
        format!(".{}", host.trim_start_matches('.'))
    };
    let subdomains = if is_ip { "FALSE" } else { "TRUE" };
    let secure = if scheme == "https" { "TRUE" } else { "FALSE" };

    let header = "# Netscape HTTP Cookie File\n";
    let mut lines = String::from(header);
    for pair in cookie_header.split(';') {
        let Some((name, value)) = pair.split_once('=') else {
            continue;
        };
        let name = name.trim_matches(' ');
        let value = value.trim_matches(' ');
        if !valid_cookie_name(name) || !valid_cookie_value(value) {
            continue;
        }
        lines.push_str(&format!(
            "{domain}\t{subdomains}\t/\t{secure}\t0\t{name}\t{value}\n"
        ));
    }
    if lines.len() == header.len() {
        return Err("cookie header contains no valid cookies".to_string());
    }

    let tmp_dir = app_data_dir.join("tmp");
    std::fs::create_dir_all(&tmp_dir)
        .map_err(|error| format!("cannot create temporary cookie folder: {error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_dir, std::fs::Permissions::from_mode(0o700));
    }

    let pid = std::process::id();
    let mut nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    loop {
        let path = tmp_dir.join(format!("cookies-{pid}-{nonce}.txt"));
        #[allow(unused_mut)]
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(mut file) => {
                use std::io::Write;
                if let Err(error) = file.write_all(lines.as_bytes()).and_then(|()| file.flush()) {
                    let _ = std::fs::remove_file(&path);
                    return Err(format!("cannot write temporary cookie file: {error}"));
                }
                return Ok(TempCookieFile { path });
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                nonce = nonce.wrapping_add(1);
                continue;
            }
            Err(error) => {
                return Err(format!("cannot create temporary cookie file: {error}"));
            }
        }
    }
}
