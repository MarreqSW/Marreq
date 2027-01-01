// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

pub mod excel;
pub mod project_bundle;
mod spreadsheet;

pub use excel::*;

#[cfg(test)]
mod tests;
