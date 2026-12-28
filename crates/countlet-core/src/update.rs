//! What GitHub says about the releases of this edition, and whether there is one newer than this.

use std::fmt;

/// The newest releases. What GitHub calls the latest is always the ordinary CountLet, without the plants.
pub const LATEST: (&str, &str) = ("api.github.com", "/repos/LaughingParrot/CountLet/releases?per_page=30");
/// How the tags of this edition end. It never becomes the ordinary one by an update.
const EDITION: &str = "-plants";
const FILE: &str = "CountLet-Setup.exe";
/// The installer has a few megabytes. Nothing larger is loaded.
const LARGEST: u64 = 100 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    /// "1.2.3", and nothing around it.
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.split('.');
        let mut next = || {
            let p = parts.next()?;
            let plain = (1..=6).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
            plain.then(|| p.parse().ok()).flatten()
        };
        let all = [next()?, next()?, next()?];
        parts.next().is_none().then_some(Version(all))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [a, b, c] = self.0;
        write!(f, "{a}.{b}.{c}")
    }
}

/// A finished release with an installer that can be checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub size: u64,
    pub sha256: [u8; 32],
}

impl Release {
    /// The newest one of this edition in the list. One where anything is missing or strange does not count.
    pub fn parse(json: &[u8]) -> Option<Release> {
        let list: Vec<serde_json::Value> = serde_json::from_slice(json).ok()?;
        list.iter().filter_map(Release::of).max_by_key(|r| r.version)
    }

    fn of(all: &serde_json::Value) -> Option<Release> {
        if all["draft"] != false || all["prerelease"] != false {
            return None;
        }
        let version = Version::parse(all["tag_name"].as_str()?.strip_prefix('v')?.strip_suffix(EDITION)?)?;
        let file = all["assets"].as_array()?.iter().find(|a| a["name"] == FILE)?;
        let size = file["size"].as_u64().filter(|n| (1..=LARGEST).contains(n))?;
        let sha256 = from_hex(file["digest"].as_str()?.strip_prefix("sha256:")?)?;
        Some(Release { version, size, sha256 })
    }

    /// The server and the path of the installer. They are put together here, not taken from the answer.
    pub fn installer(&self) -> (&'static str, String) {
        ("github.com", format!("/LaughingParrot/CountLet/releases/download/v{}{EDITION}/{FILE}", self.version))
    }

    /// Where the user can read about it.
    pub fn page(&self) -> String {
        page(self.version)
    }
}

pub fn page(v: Version) -> String {
    format!("https://github.com/LaughingParrot/CountLet/releases/tag/v{v}{EDITION}")
}

fn from_hex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut all = [0; 32];
    for (i, b) in all.iter_mut().enumerate() {
        *b = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(v("1.10.0") > v("1.9.9") && v("2.0.0") > v("1.99.99") && v("1.1.1") == v("1.1.1"));
        assert_eq!(v("1.20.3").to_string(), "1.20.3");
        for bad in ["", "1", "1.2", "1.2.3.4", "1.2.x", "1.2.-3", "+1.2.3", " 1.2.3", "1.2.3-beta", "1.2.99999999999"] {
            assert_eq!(Version::parse(bad), None, "{bad:?}");
        }
    }

    fn answer(tag: &str, name: &str, size: &str, digest: &str) -> String {
        format!(
            r#"[{{"tag_name":"{tag}","draft":false,"prerelease":false,"html_url":"https://evil.example/","assets":[
            {{"name":"CountLet.exe","size":5,"digest":"sha256:00"}},
            {{"name":"{name}","size":{size},"digest":"{digest}","browser_download_url":"https://evil.example/x.exe"}}]}}]"#
        )
    }

    #[test]
    fn a_release_is_taken_only_if_all_of_it_makes_sense() {
        let hex = "0f".repeat(32);
        let good = format!("sha256:{hex}");
        let json = answer("v1.2.0-plants", FILE, "4000000", &good);
        let r = Release::parse(json.as_bytes()).unwrap();
        assert_eq!((r.version, r.size, r.sha256), (v("1.2.0"), 4_000_000, [15; 32]));
        // The answer cannot send CountLet to another place.
        assert_eq!(r.installer(), ("github.com", "/LaughingParrot/CountLet/releases/download/v1.2.0-plants/CountLet-Setup.exe".into()));
        assert!(r.page().starts_with("https://github.com/LaughingParrot/CountLet/"));
        for bad in [
            answer("1.2.0-plants", FILE, "4000000", &good),
            answer("v1.2.0/../x-plants", FILE, "4000000", &good),
            answer("v1.2.0-plants", "Other.exe", "4000000", &good),
            answer("v1.2.0-plants", FILE, "0", &good),
            answer("v1.2.0-plants", FILE, "99999999999", &good),
            answer("v1.2.0-plants", FILE, "4000000", &hex),
            answer("v1.2.0-plants", FILE, "4000000", "sha256:0f"),
            answer("v1.2.0-plants", FILE, "4000000", &format!("sha256:{}", "é".repeat(32))),
            json.replace("\"draft\":false", "\"draft\":true"),
            json.replace("\"prerelease\":false", "\"prerelease\":true"),
            json[..json.len() / 2].into(),
            "[]".into(),
            "{}".into(),
        ] {
            assert_eq!(Release::parse(bad.as_bytes()), None, "{bad}");
        }
    }

    #[test]
    fn only_releases_of_this_edition_count_and_the_newest_of_them_wins() {
        let good = format!("sha256:{}", "0f".repeat(32));
        let one = |tag: &str| answer(tag, FILE, "4000000", &good).trim_matches(['[', ']']).to_string();
        let list = |tags: &[&str]| format!("[{}]", tags.iter().map(|t| one(t)).collect::<Vec<_>>().join(","));
        let newest = |tags: &[&str]| Release::parse(list(tags).as_bytes()).map(|r| r.version);
        assert_eq!(newest(&["v1.9.0", "v1.4.1-plants", "v1.10.0-plants", "v1.4.0-plants", "v2.0.0-other"]), Some(v("1.10.0")));
        assert_eq!(newest(&["v1.9.0", "v1.4.0"]), None, "the ordinary CountLet would take the plants away");
    }
}
