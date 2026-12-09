// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Copy)]
pub(crate) enum CatalogKind {
    Category,
    Applicability,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CreateCatalogEntry {
    pub title: String,
    pub description: String,
    pub tag: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatchCatalogEntry {
    #[serde(default, deserialize_with = "present_string")]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "present_string")]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "present_string")]
    pub tag: Option<String>,
}

fn present_string<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    String::deserialize(deserializer).map(Some)
}
