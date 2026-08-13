pub mod media;
pub mod posts;
pub mod profile;
pub mod session;

use once_cell::sync::Lazy;
use regex::Regex;

static HASHTAG_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"#([\p{L}0-9_]{1,64})").unwrap());

/// Extract unique, lowercased hashtags from a post body (without the `#`).
pub fn extract_hashtags(body: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for cap in HASHTAG_RE.captures_iter(body) {
        let tag = cap[1].to_lowercase();
        if seen.insert(tag.clone()) {
            out.push(tag);
        }
    }
    out
}
