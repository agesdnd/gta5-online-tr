use serde_json::Value;
use std::time::Duration;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub latest_tag: String,
    pub html_url: String,
}

pub fn parse_semver(tag: &str) -> Option<(u32, u32, u32)> {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next()?.parse().ok()?;
    let patch: u32 = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

/// Checks GitHub Releases API for a newer version (non-invasive HTTPS GET).
pub fn check_github_latest() -> Option<UpdateInfo> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(3))
        .build();
    let resp = agent
        .get("https://api.github.com/repos/agesdnd/gta5-online-tr/releases/latest")
        .set("User-Agent", &format!("gta5-online-tr/{CURRENT_VERSION}"))
        .set("Accept", "application/vnd.github+json")
        .call()
        .ok()?;
    let val: Value = resp.into_json().ok()?;
    let tag = val.get("tag_name")?.as_str()?.to_string();
    let url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://github.com/agesdnd/gta5-online-tr/releases")
        .to_string();
    Some(UpdateInfo {
        latest_tag: tag,
        html_url: url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer("1.1.0", "v1.2.0"));
        assert!(is_newer("1.1.0", "v2.0.0"));
        assert!(is_newer("1.1.0", "1.1.1"));
        assert!(!is_newer("1.1.0", "v1.1.0"));
        assert!(!is_newer("1.1.0", "v1.0.9"));
        assert!(!is_newer("1.1.0", "invalid"));
    }
}
