// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Marreq shared core library.
//!
//! Provides domain models, persistence, authentication primitives, and shared
//! Rocket routes/fairings consumed by both `marreq-server` and `marreq-cloud`.

#[macro_use]
extern crate rocket;
extern crate diesel;

pub mod api;
pub mod app;
pub mod auth;
pub mod authorization;
pub mod backup;
pub mod build_info;
pub mod config;
pub mod cors;
pub mod db_types;
pub mod deployment;
pub mod diff;
pub mod fairings;
pub mod generators;
pub mod helper_functions;
pub mod importers;
pub mod logger;
pub mod models;
pub mod namespaces;
pub mod permissions;
pub mod reports;
pub mod repository;
pub mod reqif;
pub mod requirement_workflow;
pub mod rich_text;
pub mod routes;
pub mod saved_view_definition;
pub mod schema;
pub mod services;
pub mod status_enums;
pub mod storage;
pub mod use_case_document;
pub mod validation;

/// Fail closed before either production backend binds a socket.
pub fn schema_preflight() {
    let pool_url = rocket::Config::figment().extract_inner::<String>("databases.my_db.url");
    if pool_url.ok().as_deref() != std::env::var("DATABASE_URL").ok().as_deref() {
        eprintln!("DATABASE_URL and Rocket databases.my_db.url must match for schema preflight");
        std::process::exit(2);
    }
    marreq_migrations::startup_or_exit();
}
