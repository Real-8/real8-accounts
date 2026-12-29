// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Real8:Accounts
// SPDX-License-Identifier: Apache-2.0

//! Router drift guard.

use sentin8::shell::drift_guard::{assert_openapi_covers_router, served_routes, spec_pairs};

#[tokio::test]
async fn openapi_spec_covers_every_served_route() {
    let router: axum::Router<real8_accounts::handlers::AppState> =
        real8_accounts::server::routes(axum::Router::new());
    let served = served_routes(&router);
    let pairs = spec_pairs(
        &<real8_accounts::openapi::AccountsOpenApi as sentin8::openapi::OpenApi>::openapi(),
    );
    assert_openapi_covers_router(&served, &pairs, &[]);
}

#[test]
fn registration_declares_accounts_service() {
    let reg = real8_accounts::registration::service_info();
    assert_eq!(
        reg,
        (
            "real8:accounts",
            "real8-accounts",
            "/v1/health",
            "/openapi.json"
        )
    );
}
