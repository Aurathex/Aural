//! Opt-in "a new version is out" check. At most once a day, Aural asks GitHub for the
//! latest published release (no identifiers, no cookies) and compares it with the
//! running version. It never downloads or installs anything: it only says so, and the
//! Download button opens the releases page in the browser.

use serde::{Deserialize, Serialize};

pub const LATEST_URL: &str = "https://api.github.com/repos/Aurathex/Aural/releases/latest";
pub const RELEASES_PAGE: &str = "https://github.com/Aurathex/Aural/releases/latest";
/// Once a day at most.
pub const INTERVAL_SECS: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u64, pub u64, pub u64);

impl Version {
    /// "0.3.5" or "v0.3.5"; anything with a pre-release or build suffix is refused.
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim();
        let s = s.strip_prefix('v').unwrap_or(s);
        let mut parts = s.split('.');
        let v = Version(
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
        );
        parts.next().is_none().then_some(v)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// What the About page and tray show about a newer release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Available {
    pub version: String,
    /// The release notes' first paragraph, plain text, at most 400 characters.
    pub summary: String,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
}

/// Whether a check is due: on, and never checked or the last check was a day ago.
pub fn due(enabled: bool, now_secs: u64, last_secs: Option<u64>) -> bool {
    enabled && last_secs.is_none_or(|t| now_secs.saturating_sub(t) >= INTERVAL_SECS)
}

/// The newer release in GitHub's answer, if there is one worth telling the user about.
pub fn evaluate(json: &str, current: &str, skipped: Option<&str>) -> Option<Available> {
    let r: GithubRelease = serde_json::from_str(json).ok()?;
    if r.draft || r.prerelease {
        return None;
    }
    let latest = Version::parse(&r.tag_name)?;
    if latest <= Version::parse(current)? {
        return None;
    }
    if skipped.and_then(Version::parse) == Some(latest) {
        return None;
    }
    Some(Available {
        version: latest.to_string(),
        summary: summary(r.body.as_deref().unwrap_or("")),
    })
}

/// First paragraph of Markdown release notes, without heading marks, as plain text.
fn summary(body: &str) -> String {
    let para = body
        .replace("\r\n", "\n")
        .split("\n\n")
        .map(|p| {
            p.lines()
                .map(|l| l.trim_start_matches('#').trim())
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .find(|p| !p.is_empty())
        .unwrap_or_default();
    let clean: String = para
        .chars()
        .filter(|c| !matches!(c, '*' | '`' | '_'))
        .collect();
    if clean.chars().count() > 400 {
        let cut: String = clean.chars().take(399).collect();
        format!("{}…", cut.trim_end())
    } else {
        clean
    }
}

/// Background thread: checks when due (and the user said yes), then every hour asks
/// again whether a day has passed. Errors are silent; the next try is a day later.
pub fn spawn(app: &std::sync::Arc<crate::state::App>) {
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("aural-update-check".into())
        .spawn(move || loop {
            check_now(&app, false);
            std::thread::sleep(std::time::Duration::from_secs(60 * 60));
        });
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Check if due (or `force`, when the user just turned it on).
pub fn check_now(app: &crate::state::App, force: bool) {
    let s = app.settings();
    let enabled = s.updates.notify == Some(true);
    if !enabled || !(force || due(enabled, unix_now(), s.updates.last_check)) {
        return;
    }
    let body = aural_models::get_text(LATEST_URL, std::time::Duration::from_secs(10));
    let mut s = app.settings();
    s.updates.last_check = Some(unix_now());
    let found = body
        .ok()
        .and_then(|b| evaluate(&b, env!("CARGO_PKG_VERSION"), s.updates.skipped.as_deref()));
    let _ = app.save_settings(s);
    aural_core::diag::event("update_check", &[("newer", &found.is_some())]);
    *crate::state::lock(&app.update) = found;
    crate::tray::show_update(app);
    app.broadcast();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, draft: bool, pre: bool) -> String {
        serde_json::json!({
            "tag_name": tag,
            "draft": draft,
            "prerelease": pre,
            "body": "## Aural 0.4.0\n\nFaster **dictation** and a new pill.\nMore below.\n\n- details",
            "html_url": "https://example.invalid/should-not-be-used"
        })
        .to_string()
    }

    #[test]
    fn versions_compare_numerically() {
        assert!(Version::parse("v0.10.0") > Version::parse("0.9.9"));
        assert_eq!(Version::parse("v0.3.5"), Some(Version(0, 3, 5)));
        assert_eq!(Version::parse("0.3.5-beta.1"), None);
        assert_eq!(Version::parse("0.3"), None);
    }

    #[test]
    fn a_newer_release_is_reported_with_its_summary() {
        let a = evaluate(&release("v0.4.0", false, false), "0.3.5", None).unwrap();
        assert_eq!(a.version, "0.4.0");
        assert_eq!(a.summary, "Aural 0.4.0");
        let body = serde_json::json!({"tag_name": "v0.4.0", "body": "Faster **dictation**.\nMore.\n\nRest"});
        let a = evaluate(&body.to_string(), "0.3.5", None).unwrap();
        assert_eq!(a.summary, "Faster dictation. More.");
    }

    #[test]
    fn same_older_draft_prerelease_and_skipped_versions_are_ignored() {
        assert!(evaluate(&release("v0.3.5", false, false), "0.3.5", None).is_none());
        assert!(evaluate(&release("v0.3.1", false, false), "0.3.5", None).is_none());
        assert!(evaluate(&release("v0.4.0", true, false), "0.3.5", None).is_none());
        assert!(evaluate(&release("v0.4.0", false, true), "0.3.5", None).is_none());
        assert!(evaluate(&release("v0.4.0", false, false), "0.3.5", Some("0.4.0")).is_none());
        // Skipping 0.4.0 does not hide 0.4.1.
        assert!(evaluate(&release("v0.4.1", false, false), "0.3.5", Some("0.4.0")).is_some());
    }

    #[test]
    fn garbage_from_the_network_is_ignored() {
        assert!(evaluate("<html>rate limited</html>", "0.3.5", None).is_none());
        assert!(evaluate(r#"{"message":"Not Found"}"#, "0.3.5", None).is_none());
    }

    #[test]
    fn checks_at_most_once_a_day_and_only_when_on() {
        assert!(due(true, 1_000, None));
        assert!(!due(false, 1_000, None));
        assert!(!due(true, 1_000 + INTERVAL_SECS - 1, Some(1_000)));
        assert!(due(true, 1_000 + INTERVAL_SECS, Some(1_000)));
    }

    #[test]
    fn long_notes_are_cut() {
        let body = serde_json::json!({"tag_name": "v1.0.0", "body": "x".repeat(1000)});
        let a = evaluate(&body.to_string(), "0.3.5", None).unwrap();
        assert_eq!(a.summary.chars().count(), 400);
        assert!(a.summary.ends_with('…'));
    }
}
