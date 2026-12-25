// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Build metadata and frontend↔backend compatibility ranges (issue #213).

use serde::Deserialize;
use serde_json::json;

/// Resolve the build override against the deployable crate's package version.
pub fn artifact_version(release: Option<&'static str>, package: &'static str) -> &'static str {
    release
        .filter(|version| !version.is_empty())
        .map(|version| version.strip_prefix('v').unwrap_or(version))
        .unwrap_or(package)
}

pub fn backend_version() -> &'static str {
    crate::deployment::try_current().map_or("dev", |mode| mode.artifact_version())
}

pub fn backend_git_sha() -> &'static str {
    crate::deployment::try_current().map_or("unknown", |mode| mode.source_sha())
}

/// The build date baked into the deployable crate. An empty value counts as not recorded.
pub fn recorded_build_date(value: Option<&'static str>) -> Option<&'static str> {
    value.map(str::trim).filter(|date| !date.is_empty())
}

pub fn backend_build_date() -> Option<&'static str> {
    crate::deployment::try_current().and_then(|mode| mode.build_date())
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct FrontendCompatibility {
    pub min_version: String,
    pub max_version: String,
}

fn frontend_compatibility() -> FrontendCompatibility {
    serde_json::from_str(include_str!("../frontend_compatibility.json"))
        .expect("frontend_compatibility.json must be valid JSON")
}

/// JSON body for `GET /api/meta/build`.
pub fn build_info_json(deployment_mode: &str) -> serde_json::Value {
    let compat = frontend_compatibility();
    json!({
        "backend_version": backend_version(),
        "backend_git_sha": backend_git_sha(),
        "build_date": backend_build_date(),
        "deployment_mode": deployment_mode,
        "frontend_compatibility": {
            "min_version": compat.min_version,
            "max_version": compat.max_version,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatibility_json_loads() {
        let c = frontend_compatibility();
        assert_eq!(c.min_version, "0.1.0");
        assert_eq!(c.max_version, "0.2.99");
    }

    #[test]
    fn artifact_version_prefers_the_release_override() {
        assert_eq!(artifact_version(Some("v0.2.3"), "0.2.1"), "0.2.3");
        assert_eq!(artifact_version(Some(""), "0.2.1"), "0.2.1");
        assert_eq!(artifact_version(None, "0.2.3"), "0.2.3");
    }

    #[test]
    fn build_date_is_none_unless_recorded() {
        assert_eq!(
            recorded_build_date(Some("2026-12-02T23:05:36Z")),
            Some("2026-12-02T23:05:36Z")
        );
        assert_eq!(recorded_build_date(Some("")), None);
        assert_eq!(recorded_build_date(None), None);
        // The test mode records no date, so the API reports null, not a made-up value.
        let v = build_info_json("server");
        assert!(v.as_object().unwrap().contains_key("build_date"));
        assert!(v["build_date"].is_null());
    }

    #[test]
    fn build_info_preserves_legacy_fields() {
        let v = build_info_json("server");
        assert_eq!(v["backend_version"], backend_version());
        assert_eq!(v["deployment_mode"], "server");
        assert_eq!(v["frontend_compatibility"]["min_version"], "0.1.0");
        assert!(v["backend_git_sha"].as_str().is_some());
    }
}
