// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Real8:Accounts
// SPDX-License-Identifier: Apache-2.0

//! Axum server setup for Real8:Accounts - state binding and routes (`DESIGN.md` §4).

use crate::handlers::{self, AppState};
use axum::routing::get;

/// Build the accounts service state from the shell core.
pub async fn build_state(core: sentin8::shell::ServiceCore) -> anyhow::Result<AppState> {
    let config = crate::config::AccountsConfig::from_env();
    let workload_registry = match sentin8::auth::workload_registry::WorkloadMap::boot_load(
        "real8:accounts",
    )
    .await
    {
        Ok(map) => map,
        Err(error) => {
            tracing::warn!(%error, "accounts: workload registry map unavailable at boot - certificate fallback fails closed");
            sentin8::auth::workload_registry::WorkloadMap::boot_load_empty("real8:accounts")
        }
    };
    Ok(AppState {
        config: std::sync::Arc::new(config),
        pool: core.pool.clone(),
        policy: core.admin.policy.clone(),
        workload_registry,
    })
}

/// Add accounts routes onto the shell router.
pub fn routes(router: axum::Router<AppState>) -> axum::Router<AppState> {
    router
        .route("/v1/health", get(handlers::health))
        .route(
            "/v1/persons",
            get(handlers::list_persons).post(handlers::upsert_person),
        )
        .route("/v1/persons/{id}", get(handlers::get_person))
        .route(
            "/v1/favorites",
            get(handlers::list_favorites).post(handlers::add_favorite),
        )
        .route(
            "/v1/comparables",
            get(handlers::list_comparables).post(handlers::add_comparable),
        )
        .route(
            "/v1/layouts",
            get(handlers::list_layouts).post(handlers::save_layout),
        )
        .route(
            "/v1/workspace/layouts",
            get(handlers::list_workspace_layouts).post(handlers::save_workspace_layout),
        )
        .route(
            "/v1/subscriptions",
            get(handlers::get_subscription).post(handlers::save_subscription),
        )
        // Operator surface (SDUI, DESIGN.md §4)
        .route("/v1/admin/ui/{*page}", get(crate::admin_ui::get_admin_ui))
        .route("/v1/admin/overview", get(crate::admin_ui::admin_overview))
        .route(
            "/v1/admin/persons",
            get(crate::admin_ui::admin_persons).post(crate::admin_ui::admin_create_person),
        )
        .route("/v1/admin/workspace", get(crate::admin_ui::admin_workspace))
        .route("/v1/admin/settings", get(crate::admin_ui::admin_settings))
}
