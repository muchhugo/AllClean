//! Looks for a newer release on GitHub. It never downloads or installs anything:
//! the user gets a button that opens the release page in the browser.
//! Same rules as the Mac app's UpdateVerifier.

use std::io::Read;
use std::time::Duration;

use serde::Deserialize;

pub const CURRENT: &str = env!("ALLCLEAN_VERSION");
const OWNER: &str = "muchhugo";
const REPOSITORY: &str = "AllClean";
const FEED: &str = "https://api.github.com/repos/muchhugo/AllClean/releases/latest";
const MAX_FEED_BYTES: u64 = 2_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub page: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    UpToDate,
    Available(Release),
}

/// "v1.2.3" or "1.2.3" to [1, 2, 3]. Anything else is not a release we suggest.
pub fn version_from_tag(tag: &str) -> Option<[u32; 3]> {
    let text = tag.strip_prefix('v').unwrap_or(tag);
    let parts: Vec<&str> = text.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let mut out = [0; 3];
    for (slot, part) in out.iter_mut().zip(parts) {
        if part.is_empty() || part.len() > 6 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *slot = part.parse().ok()?;
    }
    Some(out)
}

/// Only a release page of this repository on github.com is ever opened.
pub fn is_trusted_release_page(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://github.com/") else {
        return false;
    };
    let prefix = format!("{OWNER}/{REPOSITORY}/releases/").to_lowercase();
    rest.to_lowercase().starts_with(&prefix)
        && !rest.contains("..")
        && !rest.contains('@')
        && !rest.contains('\\')
        // A browser decodes %2e%2e to "..", which would leave the releases folder.
        && !rest.contains('%')
        && rest.chars().all(|c| c.is_ascii_graphic())
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    draft: bool,
    prerelease: bool,
}

/// Turns the feed's answer into an outcome, refusing anything that doesn't look right.
pub fn evaluate(body: &str, current: &str) -> Option<Outcome> {
    let info: GitHubRelease = serde_json::from_str(body).ok()?;
    let latest = version_from_tag(&info.tag_name)?;
    if info.draft || info.prerelease || !is_trusted_release_page(&info.html_url) {
        return None;
    }
    let current = version_from_tag(current)?;
    if latest > current {
        Some(Outcome::Available(Release {
            version: format!("{}.{}.{}", latest[0], latest[1], latest[2]),
            page: info.html_url,
        }))
    } else {
        Some(Outcome::UpToDate)
    }
}

/// Blocking: run it off the UI thread.
pub fn check() -> Option<Outcome> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .https_only(true)
        .max_redirects(0)
        .build()
        .new_agent();
    let response = agent
        .get(FEED)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", &format!("AllClean/{CURRENT}"))
        .call()
        .ok()?;
    if response.status() != 200 {
        return None;
    }
    let mut body = String::new();
    response
        .into_body()
        .into_reader()
        .take(MAX_FEED_BYTES)
        .read_to_string(&mut body)
        .ok()?;
    evaluate(&body, CURRENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags() {
        assert_eq!(version_from_tag("v1.2.3"), Some([1, 2, 3]));
        assert_eq!(version_from_tag("1.2.3"), Some([1, 2, 3]));
        for bad in [
            "1.2",
            "v1.2.3-beta",
            "1..3",
            "1.2.3.4",
            "v1.2.x",
            "1.2.3456789",
        ] {
            assert_eq!(version_from_tag(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_this_repositorys_release_pages() {
        assert!(is_trusted_release_page(
            "https://github.com/muchhugo/AllClean/releases/tag/v1.0.0"
        ));
        for bad in [
            "http://github.com/muchhugo/AllClean/releases/tag/v1.0.0",
            "https://github.com.evil.example/muchhugo/AllClean/releases/",
            "https://evil@github.com/muchhugo/AllClean/releases/",
            "https://github.com/someone/AllClean/releases/tag/v1",
            "https://github.com/muchhugo/AllClean/releases/../../x",
            "https://github.com/muchhugo/AllClean/releases/%2e%2e/%2e%2e/x",
            "https://github.com/muchhugo/AllClean/issues/1",
        ] {
            assert!(!is_trusted_release_page(bad), "{bad}");
        }
    }

    #[test]
    fn newer_releases_only() {
        let feed = |tag: &str, url: &str| {
            format!(r#"{{"tag_name":"{tag}","html_url":"{url}","draft":false,"prerelease":false}}"#)
        };
        let page = "https://github.com/muchhugo/AllClean/releases/tag/v1.0.0";
        assert_eq!(
            evaluate(&feed("v1.0.0", page), "0.1.0"),
            Some(Outcome::Available(Release {
                version: "1.0.0".into(),
                page: page.into()
            }))
        );
        assert_eq!(
            evaluate(&feed("v0.1.0", page), "0.1.0"),
            Some(Outcome::UpToDate)
        );
        assert_eq!(
            evaluate(&feed("v9.0.0", "https://example.com/x"), "0.1.0"),
            None
        );
        assert_eq!(evaluate("not json", "0.1.0"), None);
    }
}
