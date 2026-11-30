//! Lightweight update checking: semantic-version parsing and comparison, plus
//! an optional, non-blocking check against crates.io.
//!
//! Unlike the npm/PyPI siblings, the Rust client does **not** gate requests by
//! default (`UpdatePolicy::Off`). The pure version helpers below are the parts
//! worth sharing across SDKs and are fully unit-tested.

use crate::config;
use crate::errors::{Error, ErrorKind};

/// How the client reacts when a newer version exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdatePolicy {
    /// Refuse to run until upgraded.
    Strict,
    /// Prompt interactively (treated as warn in non-interactive contexts).
    Ask,
    /// Log a warning and continue.
    Warn,
    /// Do nothing (the default for the Rust client).
    Off,
}

impl UpdatePolicy {
    pub fn parse(value: &str) -> Option<UpdatePolicy> {
        match value.trim().to_ascii_lowercase().as_str() {
            "strict" => Some(UpdatePolicy::Strict),
            "ask" => Some(UpdatePolicy::Ask),
            "warn" => Some(UpdatePolicy::Warn),
            "off" | "none" | "disabled" => Some(UpdatePolicy::Off),
            _ => None,
        }
    }
}

/// The result of an update check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    pub installed: String,
    pub latest: Option<String>,
    pub is_outdated: bool,
    pub source: String,
}

impl UpdateInfo {
    pub fn new(
        installed: impl Into<String>,
        latest: Option<String>,
        source: impl Into<String>,
    ) -> Self {
        let installed = installed.into();
        let is_outdated = match &latest {
            Some(l) => is_outdated(&installed, l),
            None => false,
        };
        UpdateInfo {
            installed,
            latest,
            is_outdated,
            source: source.into(),
        }
    }
}

/// Parse a semantic version string into `(major, minor, patch)`.
///
/// Pre-release and build suffixes (`-rc1`, `+build`) are ignored for ordering.
pub fn parse_version(version: &str) -> Result<(u64, u64, u64), Error> {
    let core = version
        .trim()
        .trim_start_matches('v')
        .split(['-', '+'])
        .next()
        .unwrap_or("");
    let mut parts = core.split('.');
    let mut read = |label: &str| -> Result<u64, Error> {
        let raw = parts.next().unwrap_or("0");
        raw.trim().parse::<u64>().map_err(|_| {
            Error::new(
                ErrorKind::UpdateCheck,
                format!("Invalid {label} segment in version '{version}'."),
            )
        })
    };
    let major = read("major")?;
    let minor = read("minor")?;
    let patch = read("patch")?;
    Ok((major, minor, patch))
}

/// Return `-1`, `0` or `1` comparing `a` to `b` (semver order).
pub fn compare_versions(a: &str, b: &str) -> i32 {
    let pa = parse_version(a).unwrap_or((0, 0, 0));
    let pb = parse_version(b).unwrap_or((0, 0, 0));
    match pa.cmp(&pb) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

/// True when `installed` is strictly older than `latest`.
pub fn is_outdated(installed: &str, latest: &str) -> bool {
    compare_versions(installed, latest) < 0
}

/// The command a user runs to upgrade.
pub fn upgrade_command() -> String {
    format!("cargo add {}@latest", config::CRATE_NAME)
}

/// Resolve the effective policy from an explicit value and the environment.
pub fn resolve_policy(explicit: Option<UpdatePolicy>) -> UpdatePolicy {
    if config::env_bool(config::ENV_SKIP_UPDATE, false) {
        return UpdatePolicy::Off;
    }
    if let Some(policy) = explicit {
        return policy;
    }
    let raw = config::env_str(config::ENV_UPDATE_POLICY, "");
    if !raw.is_empty() {
        if let Some(policy) = UpdatePolicy::parse(&raw) {
            return policy;
        }
    }
    // The Rust client defaults to Off (non-blocking).
    UpdatePolicy::Off
}
