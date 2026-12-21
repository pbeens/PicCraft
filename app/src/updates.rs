//! "Check for Updates": asks GitHub for the newest PicCraft release and compares its
//! version with the running one. It runs from the Help menu, and at startup unless that is
//! turned off. It sends no
//! information about the user, their computer, or their photos, and never downloads or installs
//! anything. The result is just a version number and a link to the release page.

use std::time::Duration;

/// Public release list for the PicCraft repository (newest first, pre-releases included).
const RELEASES_URL: &str = "https://api.github.com/repos/pbeens/PicCraft/releases?per_page=10";

/// Linux has no download, so its update button opens the build-from-source steps instead.
pub const LINUX_UPDATE_URL: &str = "https://peter.beens.ca/PicCraft/install-linux.html#update";

/// What the newest published release looks like.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// Release tag such as `v0.1.0-beta.3`.
    pub tag: String,
    /// Web page for the release (downloads and notes live there).
    pub url: String,
}

/// Outcome of one update check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    /// A check is running in the background.
    Checking,
    /// The running version is the newest published release (or newer).
    UpToDate { latest_tag: String },
    /// A newer release exists.
    Available(ReleaseInfo),
    /// The check could not be completed (offline, rate limited, unexpected reply).
    Failed(String),
}

/// Contacts GitHub (blocking; call from a worker thread) and compares with `current_version`.
pub fn check_for_updates(current_version: &str) -> UpdateStatus {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(10))
        .user_agent(&format!("PicCraft/{current_version} update-check"))
        .build();
    let body = match agent
        .get(RELEASES_URL)
        .set("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(resp) => match resp.into_string() {
            Ok(text) => text,
            Err(e) => return UpdateStatus::Failed(format!("Could not read the reply: {e}")),
        },
        Err(ureq::Error::Status(code, _)) => {
            return UpdateStatus::Failed(format!("GitHub answered with status {code}."))
        }
        Err(e) => return UpdateStatus::Failed(format!("Could not reach GitHub: {e}")),
    };
    evaluate_release_list(&body, current_version)
}

/// Pure decision step (no network): picks the newest published release from GitHub's JSON and
/// compares it with the running version.
pub fn evaluate_release_list(json: &str, current_version: &str) -> UpdateStatus {
    let Some(newest) = newest_release(json) else {
        return UpdateStatus::Failed("No published releases were found.".into());
    };
    if is_newer(&newest.tag, current_version) {
        UpdateStatus::Available(newest)
    } else {
        UpdateStatus::UpToDate {
            latest_tag: newest.tag,
        }
    }
}

/// Newest non-draft release from a GitHub `releases` list. Releases are compared by version, so
/// the answer does not depend on how GitHub orders the list or whether a beta is marked as a
/// pre-release.
fn newest_release(json: &str) -> Option<ReleaseInfo> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let list = value.as_array()?;
    let mut best: Option<ReleaseInfo> = None;
    for item in list {
        if item.get("draft").and_then(|v| v.as_bool()).unwrap_or(false) {
            continue;
        }
        let Some(tag) = item.get("tag_name").and_then(|v| v.as_str()) else {
            continue;
        };
        let url = item
            .get("html_url")
            .and_then(|v| v.as_str())
            .unwrap_or("https://github.com/pbeens/PicCraft/releases")
            .to_string();
        let candidate = ReleaseInfo {
            tag: tag.to_string(),
            url,
        };
        best = match best {
            Some(cur) if !is_newer(&candidate.tag, &cur.tag) => Some(cur),
            _ => Some(candidate),
        };
    }
    best
}

/// A parsed version such as `0.1.0-beta.3` (a leading `v` is ignored).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Version {
    core: [u64; 3],
    /// Dot-separated pre-release parts (`beta`, `3`); empty for a final release.
    pre: Vec<String>,
}

fn parse_version(text: &str) -> Option<Version> {
    let trimmed = text.trim().trim_start_matches(['v', 'V']);
    let (core_text, pre_text) = match trimmed.split_once('-') {
        Some((c, p)) => (c, p),
        None => (trimmed, ""),
    };
    let mut core = [0u64; 3];
    let mut count = 0;
    for (i, part) in core_text.split('.').enumerate() {
        if i >= 3 {
            return None;
        }
        core[i] = part.parse().ok()?;
        count += 1;
    }
    if count == 0 {
        return None;
    }
    let pre = if pre_text.is_empty() {
        Vec::new()
    } else {
        pre_text.split('.').map(|s| s.to_string()).collect()
    };
    Some(Version { core, pre })
}

/// Semantic-version style ordering: a final release beats any pre-release of the same number, and
/// pre-release parts compare numerically when both are numbers (so `beta.10` > `beta.9`).
fn compare_versions(a: &Version, b: &Version) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match a.core.cmp(&b.core) {
        Ordering::Equal => {}
        other => return other,
    }
    match (a.pre.is_empty(), b.pre.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    for (x, y) in a.pre.iter().zip(b.pre.iter()) {
        let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(nx), Ok(ny)) => nx.cmp(&ny),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => x.cmp(y),
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    a.pre.len().cmp(&b.pre.len())
}

/// True when `candidate` is a strictly newer version than `current`. Unparseable text is never
/// treated as newer, so a strange tag cannot trigger a false "update available".
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(c), Some(cur)) => compare_versions(&c, &cur) == std::cmp::Ordering::Greater,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beta_numbers_and_final_releases_order_correctly() {
        assert!(is_newer("v0.1.0-beta.3", "0.1.0-beta.2"));
        assert!(is_newer("v0.1.0-beta.10", "0.1.0-beta.9"));
        assert!(!is_newer("v0.1.0-beta.2", "0.1.0-beta.2"));
        assert!(!is_newer("v0.1.0-beta.1", "0.1.0-beta.2"));
        assert!(is_newer("v0.1.0", "0.1.0-beta.9"), "a final release beats its betas");
        assert!(!is_newer("v0.1.0-rc.1", "0.1.0"));
        assert!(is_newer("v0.2.0-beta.1", "0.1.9"));
        // From beta 10 on, the middle number is the beta number (0.10.0, then 0.11.0).
        assert!(is_newer("v0.10.0", "0.1.0-beta.9"), "beta 10 replaces the old numbering");
        assert!(is_newer("v0.10.1", "0.10.0"));
        assert!(is_newer("v0.11.0", "0.10.1"));
        assert!(!is_newer("v0.1.0-beta.9", "0.10.0"));
        assert!(is_newer("1.0.0", "v0.9.9"));
    }

    #[test]
    fn unparseable_versions_never_look_newer() {
        assert!(!is_newer("nightly", "0.1.0-beta.2"));
        assert!(!is_newer("v0.1.0-beta.3", "dev"));
        assert!(!is_newer("", ""));
    }

    #[test]
    fn newest_release_is_chosen_by_version_and_drafts_are_ignored() {
        let json = r#"[
            {"tag_name":"v0.1.0-beta.1","html_url":"https://example.test/1","draft":false,"prerelease":false},
            {"tag_name":"v0.1.0-beta.3","html_url":"https://example.test/3","draft":true,"prerelease":false},
            {"tag_name":"v0.1.0-beta.2","html_url":"https://example.test/2","draft":false,"prerelease":true}
        ]"#;
        let newest = newest_release(json).unwrap();
        assert_eq!(newest.tag, "v0.1.0-beta.2");
        assert_eq!(newest.url, "https://example.test/2");
    }

    #[test]
    fn evaluation_reports_available_up_to_date_and_failures() {
        let json = r#"[{"tag_name":"v0.1.0-beta.3","html_url":"https://example.test/3"}]"#;
        assert_eq!(
            evaluate_release_list(json, "0.1.0-beta.2"),
            UpdateStatus::Available(ReleaseInfo {
                tag: "v0.1.0-beta.3".into(),
                url: "https://example.test/3".into()
            })
        );
        assert!(matches!(
            evaluate_release_list(json, "0.1.0-beta.3"),
            UpdateStatus::UpToDate { .. }
        ));
        assert!(matches!(evaluate_release_list("[]", "0.1.0-beta.3"), UpdateStatus::Failed(_)));
        assert!(matches!(evaluate_release_list("not json", "0.1.0"), UpdateStatus::Failed(_)));
    }

    /// Manual live check (needs internet): `cargo test live_check -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_check_reads_the_real_release_list() {
        let older = check_for_updates("0.0.1");
        println!("older -> {older:?}");
        assert!(matches!(older, UpdateStatus::Available(_)));
        let newer = check_for_updates("99.0.0");
        println!("newer -> {newer:?}");
        assert!(matches!(newer, UpdateStatus::UpToDate { .. }));
    }
}
