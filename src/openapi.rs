// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Real8:Accounts
// SPDX-License-Identifier: Apache-2.0

//! OpenAPI document for Real8:Accounts.

use crate::admin_ui;
use crate::handlers;
use utoipa::OpenApi;

/// The accounts service's HTTP contract.
#[derive(OpenApi)]
#[openapi(
    paths(
        handlers::health,
        handlers::upsert_person,
        handlers::list_persons,
        handlers::get_person,
        handlers::list_favorites,
        handlers::add_favorite,
        handlers::list_comparables,
        handlers::add_comparable,
        handlers::list_layouts,
        handlers::save_layout,
        handlers::list_workspace_layouts,
        handlers::save_workspace_layout,
        handlers::get_subscription,
        handlers::save_subscription,
        admin_ui::get_admin_ui,
        admin_ui::admin_overview,
        admin_ui::admin_persons,
        admin_ui::admin_create_person,
        admin_ui::admin_workspace,
        admin_ui::admin_settings,
    ),
    components(schemas(
        handlers::HealthBuild,
        handlers::PersonView,
        handlers::PersonBody,
        handlers::FavoriteBody,
        handlers::ComparableBody,
        handlers::LayoutBody,
        handlers::LayoutWriteBody,
        handlers::SubscriptionBody,
    )),
    tags(
        (name = "accounts", description = "Real8:Accounts - person records and the personal workspace"),
        (name = "meta", description = "Liveness"),
        (name = "admin-ui", description = "SDUI admin UI"),
    )
)]
pub struct AccountsOpenApi;
