//! Small shared helpers. Kept dependency-free and boring on purpose.
#![allow(dead_code)]

use crate::brokers::BrokerName;

pub const REDACTED: &str = "***";

/// Return `url` with every credential removed or replaced by `***`.
///
/// Safe to store in logs, errors and test assertions. Redacts `key`,
/// `api_key`, `apikey` and `token` query parameters, plus `Bearer <token>`.
pub fn redact_url(url: Option<&str>) -> Option<String> {
    let url = url?;
    let mut out = redact_bearer(url);
    out = redact_query_secrets(&out);
    Some(out)
}

fn redact_bearer(input: &str) -> String {
    // Replace "bearer <token>" (case-insensitive) with "Bearer ***".
    let lower = input.to_ascii_lowercase();
    let needle = "bearer ";
    let mut out = String::with_capacity(input.len());
    let mut idx = 0;
    while let Some(pos) = lower[idx..].find(needle) {
        let start = idx + pos;
        out.push_str(&input[idx..start]);
        out.push_str("Bearer ");
        // Skip the token characters that follow.
        let mut end = start + needle.len();
        let bytes = input.as_bytes();
        while end < bytes.len() {
            let c = bytes[end] as char;
            if c.is_ascii_alphanumeric() || c == '_' {
                end += 1;
            } else {
                break;
            }
        }
        out.push_str(REDACTED);
        idx = end;
    }
    out.push_str(&input[idx..]);
    out
}

fn redact_query_secrets(input: &str) -> String {
    let secret_keys = ["key", "api_key", "apikey", "token"];
    // Split on the query separators but keep them.
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(sep_pos) = rest.find(['?', '&']) {
        out.push_str(&rest[..sep_pos]);
        let sep = &rest[sep_pos..sep_pos + 1];
        out.push_str(sep);
        rest = &rest[sep_pos + 1..];
        // Read the next pair up to the following separator.
        let pair_end = rest.find('&').unwrap_or(rest.len());
        let pair = &rest[..pair_end];
        if let Some(eq) = pair.find('=') {
            let name = &pair[..eq];
            if secret_keys.iter().any(|k| k.eq_ignore_ascii_case(name)) {
                out.push_str(name);
                out.push('=');
                out.push_str(REDACTED);
            } else {
                out.push_str(pair);
            }
        } else {
            out.push_str(pair);
        }
        rest = &rest[pair_end..];
    }
    out.push_str(rest);
    out
}

/// Strip whitespace for validation only; never silently upper-case.
pub fn normalize_asset(asset: &str) -> &str {
    asset.trim()
}

/// True when `asset` matches the server's documented symbol regex
/// `^[A-Za-z0-9_]{2,40}$`.
pub fn is_valid_asset(asset: &str) -> bool {
    let a = normalize_asset(asset);
    let len = a.chars().count();
    (2..=40).contains(&len) && a.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// True when `asset` matches the symbol rule of `broker`.
pub fn is_valid_asset_for(broker: BrokerName, asset: &str) -> bool {
    let a = normalize_asset(asset);
    match broker {
        BrokerName::Quotex => is_valid_asset(a),
        BrokerName::Pocket => is_valid_asset(a.strip_prefix('#').unwrap_or(a)),
        BrokerName::Binolla => !a.starts_with('.') && is_valid_asset(&a.replace('.', "_")),
    }
}

/// True for `HH:MM` / `HH:MM:SS` clock strings.
pub fn is_valid_time(value: &str) -> bool {
    let v = value.trim();
    let parts: Vec<&str> = v.split(':').collect();
    if parts.len() != 2 && parts.len() != 3 {
        return false;
    }
    let lens_ok = {
        let h = parts[0];
        let m = parts[1];
        (1..=2).contains(&h.len())
            && h.chars().all(|c| c.is_ascii_digit())
            && m.len() == 2
            && m.chars().all(|c| c.is_ascii_digit())
            && parts
                .get(2)
                .map(|s| s.len() == 2 && s.chars().all(|c| c.is_ascii_digit()))
                .unwrap_or(true)
    };
    lens_ok
}

/// True for `YYYY-MM-DD` calendar strings.
pub fn is_valid_date(value: &str) -> bool {
    let v = value.trim();
    let parts: Vec<&str> = v.split('-').collect();
    parts.len() == 3
        && parts[0].len() == 4
        && parts[1].len() == 2
        && parts[2].len() == 2
        && parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()))
}

/// Hard-truncate `text` to at most `limit` characters with a size marker.
pub fn truncate_text(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let suffix = format!("…[{} chars]", text.chars().count());
    let keep = limit.saturating_sub(suffix.chars().count());
    let head: String = text.chars().take(keep).collect();
    format!("{head}{suffix}")
}

/// Serialise booleans the way the server expects: `true`/`false`.
pub fn coerce_bool_str(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}
