// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Real8:Accounts
// SPDX-License-Identifier: Apache-2.0

//! Service self-registration data for Real8:Accounts (`DESIGN.md` §8).

use sentin8::registration::{
    AdminScope, AdminUi, AdminUiPage, ErrorCode, M2mGrant, PgRole, PolicySetDecl, Registration,
    SqlMigration,
};

const PG_ROLES: &[PgRole] = &[PgRole {
    scope: "real8:accounts:read,real8:accounts:write",
    role: "real8_accounts_service",
    bypass_rls: false,
    database: "real8",
    cross_schema_grants: &[],
}];

const M2M_GRANTS: &[M2mGrant] = &[
    M2mGrant {
        workload: "real8:accounts",
        scopes: &[
            "sentin8:bus:produce",
            "sentin8:bus:consume",
            "sentin8:stat:measure",
            "real8:accounts:admin",
        ],
    },
    M2mGrant {
        workload: "accounts",
        scopes: &[
            "sentin8:bus:produce",
            "sentin8:bus:consume",
            "sentin8:stat:measure",
            "real8:accounts:admin",
        ],
    },
    M2mGrant {
        workload: "accounts-audit",
        scopes: &["sentin8:sys:audit:write"],
    },
    M2mGrant {
        workload: "real8:accounts-policy",
        scopes: &["sentin8:bus:consume", "sentin8:stat:measure"],
    },
    M2mGrant {
        workload: "accounts-policy",
        scopes: &["sentin8:stat:measure"],
    },
    M2mGrant {
        workload: "real8-accounts-tls",
        scopes: &["sentin8:sys:instances:read"],
    },
];

const ADMIN_SCOPES: &[AdminScope] = &[
    AdminScope::Typed {
        role: "real8:accounts:admin",
        scope: "real8:accounts:persons:read",
    },
    AdminScope::Typed {
        role: "real8:accounts:admin",
        scope: "real8:accounts:persons:write",
    },
    AdminScope::Typed {
        role: "real8:accounts:admin",
        scope: "real8:accounts:workspace:read",
    },
    AdminScope::Typed {
        role: "real8:accounts:admin",
        scope: "real8:accounts:workspace:write",
    },
];

const SCOPE_MIRROR_POLICIES: &str = "permit(principal, action == Action::\"real8:accounts:persons:read\", resource) when { principal.scopes.contains(\"real8:accounts:persons:read\") };\n\
permit(principal, action == Action::\"real8:accounts:persons:read\", resource) when { principal.scopes.contains(\"sentin8:sys:admin\") };\n\
permit(principal, action == Action::\"real8:accounts:persons:write\", resource) when { principal.scopes.contains(\"real8:accounts:persons:write\") };\n\
permit(principal, action == Action::\"real8:accounts:persons:write\", resource) when { principal.scopes.contains(\"sentin8:sys:admin\") };\n\
permit(principal, action == Action::\"real8:accounts:workspace:read\", resource) when { principal.scopes.contains(\"real8:accounts:workspace:read\") };\n\
permit(principal, action == Action::\"real8:accounts:workspace:read\", resource) when { principal.scopes.contains(\"sentin8:sys:admin\") };\n\
permit(principal, action == Action::\"real8:accounts:workspace:write\", resource) when { principal.scopes.contains(\"real8:accounts:workspace:write\") };\n\
permit(principal, action == Action::\"real8:accounts:workspace:write\", resource) when { principal.scopes.contains(\"sentin8:sys:admin\") };\n";

const ADMIN_UI_PAGES: &[AdminUiPage] = &[
    AdminUiPage {
        route: "overview",
        label: "Overview",
        ui_endpoint: "/v1/admin/ui/overview",
        data_endpoint: "/v1/admin/overview",
        icon: "0xe1b1",
    },
    AdminUiPage {
        route: "persons",
        label: "Persons",
        ui_endpoint: "/v1/admin/ui/persons",
        data_endpoint: "/v1/admin/persons",
        icon: "0xe7fd",
    },
    AdminUiPage {
        route: "persons/new",
        label: "New Person",
        ui_endpoint: "/v1/admin/ui/persons/new",
        data_endpoint: "/v1/admin/persons",
        icon: "0xe148",
    },
    AdminUiPage {
        route: "workspace",
        label: "Workspace",
        ui_endpoint: "/v1/admin/ui/workspace",
        data_endpoint: "/v1/admin/workspace",
        icon: "0xe838",
    },
    AdminUiPage {
        route: "settings",
        label: "Settings",
        ui_endpoint: "/v1/admin/ui/settings",
        data_endpoint: "/v1/admin/settings",
        icon: "0xe8b8",
    },
];

/// The admin UI page routes this service publishes (contract-test input).
#[allow(dead_code)]
pub fn admin_ui_pages() -> Vec<&'static str> {
    ADMIN_UI_PAGES.iter().map(|page| page.route).collect()
}

const POLICIES: &[PolicySetDecl] = &[PolicySetDecl {
    policy_set_name: "scope-mirror",
    description:
        "Action-granular scope permits for real8:accounts over the live effective scope set.",
    policies: SCOPE_MIRROR_POLICIES,
    schema: None,
    mode: "enforced",
    default_enabled: true,
}];

const ERROR_CODES: &[ErrorCode] = &[
    ErrorCode {
        enum_name: "Invalid",
        error_code: "real8.accounts.invalid",
        status_code: 400,
    },
    ErrorCode {
        enum_name: "NotFound",
        error_code: "real8.accounts.not_found",
        status_code: 404,
    },
];

const SQL_1_INIT: &str = include_str!("../sql/init.sql");

/// Static service identity used by registration and drift tests.
#[allow(dead_code)]
pub fn service_info() -> (&'static str, &'static str, &'static str, &'static str) {
    (
        "real8:accounts",
        "real8-accounts",
        "/v1/health",
        "/openapi.json",
    )
}

/// Print the registration JSON for a requested section.
pub fn print(section: Option<String>) -> anyhow::Result<()> {
    #[cfg(not(test))]
    let dump: fn() -> serde_json::Value = crate::OPENAPI_DUMP;
    #[cfg(test)]
    let dump: fn() -> serde_json::Value = || serde_json::Value::Null;

    let reg = Registration {
        service_type: "real8:accounts",
        subdomain: "real8-accounts",
        exposure: "internal",
        health_path: "/v1/health",
        admin_scopes: ADMIN_SCOPES,
        error_codes: ERROR_CODES,
        consent_providers: &[],
        consent_flows: &[],
        admin_ui: Some(AdminUi {
            label: "Accounts",
            icon: "0xe1b1",
            service_flag: "real8:accounts",
            pages: ADMIN_UI_PAGES,
        }),
        sql_migrations: vec![SqlMigration {
            version: 1,
            name: "init",
            sql: SQL_1_INIT,
        }],
        pg_roles: PG_ROLES,
        policies: POLICIES,
        relations: &[],
        event_triggers: &[],
        schedules: &[],
        audit_findings: None,
        service_actions: None,
        m2m_grants: Some(M2M_GRANTS),
        openapi_url: "/openapi.json",
        openapi: dump,
    };
    sentin8::registration::print_registration(section, &reg, dump)
}
