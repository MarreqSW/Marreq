// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Semantic search while other requests save, against PostgreSQL: a search must
//! not hold the repository lock when it asks for it again. Set
//! `MARREQ_TEST_DATABASE_URL` to a migrated, disposable database; the test
//! truncates application data.

#![cfg(not(feature = "test-helpers"))]

use diesel::connection::SimpleConnection;
use diesel::pg::PgConnection;
use diesel::prelude::*;
use marreq_core::app::AppState;
use marreq_core::repository::{CacheRepository, DieselRepo};
use marreq_core::services::semantic_search::{
    SearchFilters, SemanticSearchConfig, SemanticSearchService,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock, mpsc};
use std::time::{Duration, Instant};

#[test]
fn searches_finish_while_others_write() {
    let Ok(database_url) = std::env::var("MARREQ_TEST_DATABASE_URL") else {
        eprintln!(
            "skipping PostgreSQL semantic search test: set MARREQ_TEST_DATABASE_URL to a disposable migrated database to run it"
        );
        return;
    };
    // SAFETY: this is the only test in its binary and it runs before any
    // database pool or other thread that reads the environment exists.
    unsafe {
        std::env::set_var("DATABASE_URL", &database_url);
    }

    let mut conn = PgConnection::establish(&database_url).expect("test PostgreSQL connection");
    conn.batch_execute(
        "TRUNCATE users, projects RESTART IDENTITY CASCADE;
         INSERT INTO users (id,username,name,email,password_hash,is_admin) VALUES (1,'rita','Rita','rita@example.test','!',false);
         INSERT INTO projects (id,name,description,status,owner_id,slug) VALUES (1,'P','','active',1,'p');
         INSERT INTO requirement_status (id,title,description,tag,project_id) VALUES (1,'Draft','','D',1);
         INSERT INTO categories (id,title,description,tag,project_id) VALUES (1,'General','','G',1);
         INSERT INTO applicability (id,title,description,tag,project_id) VALUES (1,'All','','A',1);
         INSERT INTO requirements (id,project_id,stable_code) VALUES (1,1,'REQ-1');
         INSERT INTO requirement_versions (id,requirement_id,title,description,status_id,author_id,reviewer_id,category_id,applicability_id,created_at,approval_state)
           VALUES (10,1,'Power','The battery shall supply power.',1,1,1,1,1,now(),'draft');
         UPDATE requirements SET current_version_id = 10 WHERE id = 1;",
    )
    .expect("seed");

    marreq_core::repository::diesel_repo::init_connection_pool().expect("pool");
    let state = AppState {
        repo: Arc::new(RwLock::new(CacheRepository::new(
            DieselRepo::new().expect("repo"),
            0,
        ))),
    };

    let stop = Arc::new(AtomicBool::new(false));
    for _ in 0..4 {
        let (state, stop) = (state.clone(), stop.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                drop(state.repo_write());
                std::thread::sleep(Duration::from_micros(50));
            }
        });
    }

    let (done, finished) = mpsc::channel();
    let pool = DieselRepo::new().expect("repo");
    std::thread::spawn(move || {
        let config = SemanticSearchConfig {
            embeddings_enabled: true,
            embedding_provider: "mock".into(),
            ..Default::default()
        };
        let service = SemanticSearchService::with_config(&state, config);
        let filters = SearchFilters {
            status_id: Some(1),
            ..Default::default()
        };
        let runtime = rocket::tokio::runtime::Runtime::new().expect("runtime");
        for _ in 0..200 {
            // By code, and by words with a filter: the two paths that use another service.
            for query in ["REQ-1", "battery power"] {
                let found = runtime
                    .block_on(service.search(1, query, &filters, 5))
                    .expect("search");
                assert_eq!(found.len(), 1, "{query}");
            }
        }
        // Any text is a valid search: signs of the query language are only text.
        for (query, expected) in [
            ("battery pump(valve", 1),
            ("battery & | ! <-> :*", 1),
            ("batt'ery don't back\\slash a\\'b", 0),
            ("x:*|y ((( '''' valve&!pump", 0),
            ("REQ-1\0", 1),
        ] {
            let found = runtime
                .block_on(service.search(1, query, &filters, 5))
                .unwrap_or_else(|e| panic!("{query:?}: {e:?}"));
            assert!(found.len() >= expected, "{query:?}");
        }
        done.send(()).expect("report");
    });

    // A blocked search never returns, so wait for it from outside.
    let result = finished.recv_timeout(Duration::from_secs(30));
    stop.store(true, Ordering::Relaxed);
    result.expect("the searches did not finish: blocked, or a search failed");
    wait_for_quiet_pool(&pool);
}

/// Exiting while r2d2 still opens a connection in the background can crash in
/// libpq / OpenSSL teardown, so wait until every connection is idle.
fn wait_for_quiet_pool(repo: &DieselRepo) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        let s = repo.pool_stats();
        if s.available == s.current_size && s.available >= s.min_idle {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}
