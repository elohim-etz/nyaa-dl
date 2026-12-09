//! Small cross-cutting helpers. Pure functions are unit-tested.

use std::path::{Path, PathBuf};

use crate::core::errors::{CoreError, Result};

const APP_DIR: &str = "tui-downloader";

pub fn config_path() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".config")).join(APP_DIR).join("config.toml")
}

pub fn data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".local/share")).join(APP_DIR)
}

pub fn state_path() -> PathBuf {
    data_dir().join("state.json")
}

pub fn log_path() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from(".cache"))
        .join(APP_DIR)
        .join("tui-downloader.log")
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn expand_tilde(s: &str) -> PathBuf {
    match dirs::home_dir() {
        Some(home) => expand_tilde_with(s, &home),
        None => PathBuf::from(s),
    }
}

pub fn expand_tilde_with(s: &str, home: &Path) -> PathBuf {
    if s == "~" {
        home.to_path_buf()
    } else if let Some(rest) = s.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(s)
    }
}

fn is_executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        p.is_file() && p.metadata().is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}

/// Resolve an executable by name via `$PATH`, or treat strings containing
/// `/` as (tilde-expandable) paths. Never assumes FHS locations — NixOS-safe.
pub fn which(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        let p = expand_tilde(name);
        return if is_executable(&p) { Some(p) } else { None };
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|dir| dir.join(name)).find(|p| is_executable(p))
}

/// Provider-agnostic sanity check. Scheme support is decided by providers.
pub fn validate_url(url: &str) -> Result<()> {
    let u = url.trim();
    if u.is_empty() || u.chars().any(char::is_whitespace) {
        return Err(CoreError::UnsupportedUrl("URL is empty or contains whitespace".into()));
    }
    let Some((scheme, rest)) = u.split_once("://") else {
        return Err(CoreError::UnsupportedUrl("expected scheme://… (e.g. https://…)".into()));
    };
    if scheme.is_empty() {
        return Err(CoreError::UnsupportedUrl("missing URL scheme".into()));
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() {
        return Err(CoreError::UnsupportedUrl("missing host".into()));
    }
    Ok(())
}

/// Quote-aware argument splitting for the advanced-options field.
pub fn split_args(s: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut has = false;
    for c in s.chars() {
        if escaped {
            cur.push(c);
            escaped = false;
            has = true;
            continue;
        }
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if c == '\\' && q == '"' {
                    escaped = true;
                } else {
                    cur.push(c);
                }
                has = true;
            }
            None => match c {
                '\\' => {
                    escaped = true;
                    has = true;
                }
                '\'' | '"' => {
                    quote = Some(c);
                    has = true;
                }
                c if c.is_whitespace() => {
                    if has {
                        out.push(std::mem::take(&mut cur));
                        has = false;
                    }
                }
                c => {
                    cur.push(c);
                    has = true;
                }
            },
        }
    }
    if quote.is_some() {
        return Err(CoreError::Config("unbalanced quotes in arguments".into()));
    }
    if escaped {
        cur.push('\\');
    }
    if has {
        out.push(cur);
    }
    Ok(out)
}

pub fn fmt_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[unit])
    }
}

pub fn fmt_speed(bps: f64) -> String {
    format!("{}/s", fmt_bytes(bps.max(0.0) as u64))
}

pub fn fmt_duration(secs: f64) -> String {
    fmt_eta(secs.max(0.0) as u64)
}

pub fn fmt_eta(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// UTC timestamp formatting without a chrono dependency (civil-from-days).
pub fn fmt_epoch(secs: u64) -> String {
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    let (h, min) = (rem / 3600, (rem % 3600) / 60);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if month <= 2 { y + 1 } else { y };
    format!("{y:04}-{month:02}-{d:02} {h:02}:{min:02}")
}

/// Open a directory in the user's file manager (detached).
pub async fn open_path(path: &Path) -> Result<()> {
    tokio::process::Command::new("xdg-open")
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| {
            CoreError::Unsupported(format!(
                "could not launch xdg-open ({e}); install xdg-utils or open manually: {}",
                path.display()
            ))
        })?;
    Ok(())
}

/// Available bytes on the filesystem containing `path` (unix only).
#[cfg(unix)]
pub fn free_space(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: `statvfs` only reads through the valid CString pointer and
    // writes into our zeroed, correctly-sized struct.
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c.as_ptr(), &mut s) == 0 {
            Some(s.f_bavail as u64 * s.f_frsize as u64)
        } else {
            None
        }
    }
}

#[cfg(not(unix))]
pub fn free_space(_path: &Path) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tilde_expansion() {
        let home = Path::new("/home/naveen");
        assert_eq!(expand_tilde_with("~/Downloads", home), Path::new("/home/naveen/Downloads"));
        assert_eq!(expand_tilde_with("~", home), home);
        assert_eq!(expand_tilde_with("/abs/path", home), Path::new("/abs/path"));
    }

    #[test]
    fn url_validation() {
        assert!(validate_url("https://example.com/watch?v=x").is_ok());
        assert!(validate_url("http://x.y").is_ok());
        assert!(validate_url("").is_err());
        assert!(validate_url("https://").is_err());
        assert!(validate_url("notaurl").is_err());
        assert!(validate_url("https://a b.com").is_err());
    }

    #[test]
    fn arg_splitting() {
        assert_eq!(
            split_args(r#"--foo "a b" 'c d' e\ f"#).unwrap(),
            vec!["--foo", "a b", "c d", "e f"]
        );
        assert_eq!(split_args(r#"--x """#).unwrap(), vec!["--x", ""]);
        assert!(split_args(r#"--x "unterminated"#).is_err());
        assert!(split_args("   ").unwrap().is_empty());
    }

    #[test]
    fn byte_formatting() {
        assert_eq!(fmt_bytes(999), "999 B");
        assert_eq!(fmt_bytes(1024), "1.0 KiB");
        assert_eq!(fmt_bytes(1536 * 1024), "1.5 MiB");
    }

    #[test]
    fn duration_formatting() {
        assert_eq!(fmt_eta(65), "1:05");
        assert_eq!(fmt_eta(3661), "1:01:01");
        assert_eq!(fmt_duration(754.0), "12:34");
    }

    #[test]
    fn epoch_formatting() {
        assert_eq!(fmt_epoch(0), "1970-01-01 00:00");
        assert_eq!(fmt_epoch(1_700_000_000), "2023-11-14 22:13");
    }
}
