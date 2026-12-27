//! Rotating application logger (`logs/app.log`) with automatic secret scrubbing.
//! Keeps up to 3 rotated files (`app.log.1`, `app.log.2`, `app.log.3`), rotating at 1 MB.

use once_cell::sync::Lazy;
use regex::Regex;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_LOG_BYTES: u64 = 1024 * 1024; // 1 MB
const MAX_ROTATIONS: usize = 3;

static LOG_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
static SECRETS: Mutex<Vec<String>> = Mutex::new(Vec::new());

static RE_SK_KEY: Lazy<Regex> = Lazy::new(|| Regex::new(r"sk-[A-Za-z0-9_-]{8,}").unwrap());
static RE_BEARER: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)Bearer\s+\S+").unwrap());
static RE_DEEPL_FX: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)[0-9a-f-]{20,}:fx").unwrap());

/// Initializes the logger directory (`<base_dir>/logs`).
pub fn init(base_dir: &Path) {
    let dir = base_dir.join("logs");
    let _ = fs::create_dir_all(&dir);
    if let Ok(mut g) = LOG_DIR.lock() {
        *g = Some(dir);
    }
}

/// Registers a secret string so it is always replaced with `***` in log entries.
pub fn register_secret(secret: &str) {
    let trimmed = secret.trim();
    if trimmed.len() < 6 {
        return;
    }
    if let Ok(mut g) = SECRETS.lock() {
        if !g.iter().any(|s| s == trimmed) {
            g.push(trimmed.to_string());
        }
    }
}

/// Scrubs registered secrets and known API key / Bearer token patterns from a log message.
pub fn scrub_secrets(input: &str) -> String {
    let mut out = input.to_string();
    if let Ok(g) = SECRETS.lock() {
        for s in g.iter() {
            if !s.is_empty() {
                out = out.replace(s, "***");
            }
        }
    }
    out = RE_SK_KEY.replace_all(&out, "***").to_string();
    out = RE_BEARER.replace_all(&out, "Bearer ***").to_string();
    out = RE_DEEPL_FX.replace_all(&out, "***:fx").to_string();
    out
}

fn rotate_if_needed(log_path: &Path) {
    let too_big = fs::metadata(log_path)
        .map(|m| m.len() >= MAX_LOG_BYTES)
        .unwrap_or(false);
    if !too_big {
        return;
    }
    let Some(parent) = log_path.parent() else {
        return;
    };
    let oldest = parent.join(format!("app.log.{MAX_ROTATIONS}"));
    let _ = fs::remove_file(&oldest);
    for idx in (1..MAX_ROTATIONS).rev() {
        let src = parent.join(format!("app.log.{idx}"));
        let dst = parent.join(format!("app.log.{}", idx + 1));
        if src.exists() {
            let _ = fs::rename(&src, &dst);
        }
    }
    let _ = fs::rename(log_path, parent.join("app.log.1"));
}

fn write_entry(level: &str, msg: &str) {
    let dir = {
        let Ok(g) = LOG_DIR.lock() else {
            return;
        };
        g.clone()
    };
    let Some(dir) = dir else {
        return;
    };
    let _ = fs::create_dir_all(&dir);
    let log_path = dir.join("app.log");
    rotate_if_needed(&log_path);
    let clean = scrub_secrets(msg).replace(['\r', '\n'], " ");
    let ts = crate::tools::local_datetime_str();
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = writeln!(f, "[{ts}] {level} {clean}");
    }
}

pub fn info(msg: &str) {
    write_entry("INFO", msg);
}

pub fn warn(msg: &str) {
    write_entry("WARN", msg);
}

pub fn error(msg: &str) {
    write_entry("ERROR", msg);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_secrets_redacts_tokens_and_registered_keys() {
        register_secret("my-custom-secret-999");
        let raw = "auth failed Bearer tok_abc123 sk-proj_abcd123456 12345678-1234-1234-1234-1234567890ab:fx my-custom-secret-999";
        let s = scrub_secrets(raw);
        assert!(!s.contains("tok_abc123"));
        assert!(!s.contains("sk-proj_abcd123456"));
        assert!(!s.contains("12345678-1234-1234-1234-1234567890ab"));
        assert!(!s.contains("my-custom-secret-999"));
        assert!(s.contains("***"));
    }
}
