// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Real8:Accounts
// SPDX-License-Identifier: Apache-2.0

//! Real8:Accounts operator surface - SDUI page and data definitions
//! (`DESIGN.md` §4).

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use sentin8::sdui::page::{AdminPage, AdminUiPage};
use sentin8::sdui::response::AdminUiResponse;
use sentin8::sdui::widget::{
    FormFieldType, FormMethod, SduiWidget, TextAlign, WidgetCard, WidgetDataTable,
    WidgetDataTableColumn, WidgetForm, WidgetFormField, WidgetText, WidgetTextType,
};
use sqlx::Row;
use uuid::Uuid;

use crate::handlers::AppState;

/// Scopes that may open the accounts operator surface.
const READ_SCOPES: &[&str] = &[
    "real8:accounts:persons:read",
    "real8:accounts:workspace:read",
];

/// Authorize any one of the given Shield actions after identity verification.
async fn authorize_any(
    state: &AppState,
    headers: &HeaderMap,
    actions: &[&str],
) -> Result<crate::auth::AuthContext, (StatusCode, String)> {
    let a = crate::auth::verify(&state.workload_registry, &state.config, headers).await?;
    let mut last = None;
    for action in actions {
        match crate::policy::require(
            &state.policy,
            &a,
            headers,
            sentin8::shield::EvalTarget::new(*action),
        )
        .await
        {
            Ok(_) => return Ok(a),
            Err(error) => last = Some(error),
        }
    }
    Err(last.unwrap_or((
        StatusCode::FORBIDDEN,
        "missing a real8:accounts read scope".into(),
    )))
}

fn db_err() -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, "database error".into())
}

async fn set_tenant_context(
    conn: &mut sqlx::PgConnection,
    env_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT sentin8_set_tenant_context($1)")
        .bind(env_id)
        .execute(conn)
        .await
        .map(|_| ())
}

fn text_value(value: &serde_json::Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn col(key: &str, label: &str, sortable: bool) -> WidgetDataTableColumn {
    WidgetDataTableColumn {
        key: key.into(),
        label: label.into(),
        sortable,
        width: None,
        format: None,
    }
}

fn table(columns: Vec<WidgetDataTableColumn>, endpoint: &str, empty: &str) -> SduiWidget {
    SduiWidget::DataTable(WidgetDataTable {
        columns,
        data_endpoint: endpoint.into(),
        sortable: true,
        filterable: true,
        page_size: 50,
        empty_message: Some(empty.into()),
        row_link: None,
        row_actions: vec![],
    })
}

fn card(title: &str, body: &str) -> SduiWidget {
    SduiWidget::Card(WidgetCard {
        title: Some(title.into()),
        subtitle: None,
        children: vec![SduiWidget::Text(WidgetText {
            text: body.into(),
            text_type: WidgetTextType::Body,
            align: TextAlign::Left,
            max_lines: None,
        })],
        actions: vec![],
    })
}

fn form_field(
    key: &str,
    label: &str,
    field_type: FormFieldType,
    required: bool,
    placeholder: Option<&str>,
    help_text: Option<&str>,
) -> WidgetFormField {
    WidgetFormField {
        key: key.into(),
        label: label.into(),
        field_type,
        required,
        placeholder: placeholder.map(Into::into),
        default_value: None,
        options: None,
        validation: None,
        width: None,
        help_text: help_text.map(Into::into),
        visible_if: None,
    }
}

/// Resolve one admin page definition, or `None` for an unknown route.
///
/// Pure: no state, no authentication. The handler authorizes and then calls
/// this; the contract test asserts every registered page resolves.
pub fn page_definition(page: &str) -> Option<AdminUiPage> {
    match page {
        "overview" => Some(
            AdminPage::new("Accounts Overview")
                .widget(card(
                    "Person records",
                    "Real8:Accounts keeps one record per person: a display name, a contact \
                 email, a business name and the licence status of the account. A new record \
                 starts submitted; a compliance reviewer moves it forward. The personal \
                 workspace (favorites, comparables, layouts) belongs to the same person.",
                ))
                .widget(table(
                    vec![col("metric", "Metric", true), col("value", "Value", true)],
                    "/overview",
                    "No account activity yet.",
                ))
                .build(),
        ),
        "persons" => Some(
            AdminPage::new("Persons")
                .widget(card(
                    "Registered persons",
                    "A person is keyed by email per environment. A repeat with the same \
                 email updates the contact details without changing the registration status.",
                ))
                .widget(table(
                    vec![
                        col("full_name", "Name", true),
                        col("email", "Email", true),
                        col("business_name", "Business", true),
                        col("status", "Status", true),
                        col("role_keys", "Roles", false),
                    ],
                    "/persons",
                    "No persons recorded yet.",
                ))
                .build(),
        ),
        "persons/new" => Some(
            AdminPage::new("New Person")
                .widget(card(
                    "Person entry",
                    "Record a person. The email is the key: a repeat registration with the \
                 same email updates the contact details and leaves the status unchanged.",
                ))
                .widget(SduiWidget::Form(WidgetForm {
                    fields: vec![
                        form_field(
                            "full_name",
                            "Full name",
                            FormFieldType::Text,
                            true,
                            Some("Ada Example"),
                            None,
                        ),
                        form_field(
                            "email",
                            "Email",
                            FormFieldType::Email,
                            true,
                            Some("ada@example.com"),
                            None,
                        ),
                        form_field("phone", "Phone", FormFieldType::Text, false, None, None),
                        form_field(
                            "business_name",
                            "Business name",
                            FormFieldType::Text,
                            false,
                            Some("Example Realty"),
                            None,
                        ),
                        form_field("address", "Address", FormFieldType::Text, false, None, None),
                    ],
                    submit_endpoint: "/v1/admin/persons".into(),
                    submit_label: "Record person".into(),
                    cancel_label: "Cancel".into(),
                    method: FormMethod::Post,
                }))
                .build(),
        ),
        "workspace" => Some(
            AdminPage::new("Workspace")
                .widget(card(
                    "Personal workspace",
                    "Favorites, comparable groups and saved search layouts belong to a person. \
                 The workspace page reports the counts of each for this environment.",
                ))
                .widget(table(
                    vec![col("metric", "Metric", true), col("value", "Value", true)],
                    "/workspace",
                    "No workspace activity yet.",
                ))
                .build(),
        ),
        "settings" => Some(
            AdminPage::new("Accounts Settings")
                .widget(card(
                    "Account posture",
                    "The person record and the workspace are separate tables keyed by the \
                 same person id. The registration status moves from submitted to registered \
                 or suspended; a contact edit never changes it.",
                ))
                .widget(table(
                    vec![col("key", "Setting", true), col("value", "Value", false)],
                    "/settings",
                    "No settings.",
                ))
                .build(),
        ),
        _ => None,
    }
}

/// `GET /v1/admin/ui/{page}` - SDUI page definitions for the accounts surface.
///
/// # Errors
/// Returns `403` when the caller holds no accounts read scope and `404` for an
/// unknown page route.
#[utoipa::path(
    get,
    path = "/v1/admin/ui/{page}",
    params(("page" = String, Path, description = "Admin UI page route")),
    responses(
        (status = 200, description = "SDUI page definition", body = sentin8::sdui::AdminUiResponse),
        (status = 403, description = "Caller lacks a real8:accounts read scope"),
        (status = 404, description = "Unknown page")
    ),
    security(("real8:accounts:persons:read" = [])),
    tag = "admin-ui"
)]
pub async fn get_admin_ui(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(page): Path<String>,
) -> Result<Json<AdminUiResponse>, (StatusCode, String)> {
    let _ = authorize_any(&state, &headers, READ_SCOPES).await?;
    let Some(def) = page_definition(&page) else {
        return Err((
            StatusCode::NOT_FOUND,
            format!("Unknown admin UI page: {page}"),
        ));
    };
    Ok(Json(AdminUiResponse::page(def)))
}

/// `GET /v1/admin/overview` - the account counters.
#[utoipa::path(
    get,
    path = "/v1/admin/overview",
    responses(
        (status = 200, description = "Overview metrics"),
        (status = 403, description = "Caller lacks a real8:accounts read scope")
    ),
    security(("real8:accounts:persons:read" = [])),
    tag = "admin-ui"
)]
pub async fn admin_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize_any(&state, &headers, READ_SCOPES).await?;
    let env_id = a.env_id();
    let mut conn = state.pool.begin().await.map_err(|_| db_err())?;
    set_tenant_context(&mut conn, env_id)
        .await
        .map_err(|_| db_err())?;
    let metrics: Vec<(&str, &str)> = vec![
        (
            "Persons",
            "SELECT count(*)::BIGINT FROM accounts.persons WHERE env_id = $1",
        ),
        (
            "Registered persons",
            "SELECT count(*)::BIGINT FROM accounts.persons WHERE env_id = $1 AND status = 'registered'",
        ),
        (
            "Submitted persons",
            "SELECT count(*)::BIGINT FROM accounts.persons WHERE env_id = $1 AND status = 'submitted'",
        ),
        (
            "Favorites",
            "SELECT count(*)::BIGINT FROM accounts.favorites WHERE env_id = $1",
        ),
    ];
    let mut rows = Vec::with_capacity(metrics.len());
    for (metric, sql) in metrics {
        let value: i64 = sqlx::query_scalar(sql)
            .bind(env_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(|_| db_err())?;
        rows.push(serde_json::json!({ "id": metric, "metric": metric, "value": value }));
    }
    conn.commit().await.map_err(|_| db_err())?;
    Ok(Json(serde_json::Value::Array(rows)))
}

/// `GET /v1/admin/persons` - the person records.
#[utoipa::path(
    get,
    path = "/v1/admin/persons",
    responses(
        (status = 200, description = "Persons"),
        (status = 403, description = "Caller lacks a real8:accounts read scope")
    ),
    security(("real8:accounts:persons:read" = [])),
    tag = "admin-ui"
)]
pub async fn admin_persons(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize_any(&state, &headers, READ_SCOPES).await?;
    let env_id = a.env_id();
    let mut conn = state.pool.begin().await.map_err(|_| db_err())?;
    set_tenant_context(&mut conn, env_id)
        .await
        .map_err(|_| db_err())?;
    let rows = sqlx::query(
        "SELECT id, full_name, email, business_name, status, role_keys \
         FROM accounts.persons WHERE env_id = $1 ORDER BY updated_at DESC LIMIT 200",
    )
    .bind(env_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(|_| db_err())?;
    conn.commit().await.map_err(|_| db_err())?;
    let out: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            let id: Uuid = row.get("id");
            serde_json::json!({
                "id": id.to_string(),
                "full_name": row.get::<String, _>("full_name"),
                "email": row.get::<String, _>("email"),
                "business_name": row.get::<String, _>("business_name"),
                "status": row.get::<String, _>("status"),
                "role_keys": row.get::<Vec<String>, _>("role_keys").join(","),
            })
        })
        .collect();
    Ok(Json(serde_json::Value::Array(out)))
}

/// `POST /v1/admin/persons` - record a person from the SDUI form.
#[utoipa::path(
    post,
    path = "/v1/admin/persons",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "Redirect to persons"),
        (status = 400, description = "Invalid form input"),
        (status = 403, description = "Caller lacks real8:accounts:persons:write")
    ),
    security(("real8:accounts:persons:write" = [])),
    tag = "admin-ui"
)]
pub async fn admin_create_person(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<AdminUiResponse>, (StatusCode, String)> {
    let _ = authorize_any(&state, &headers, &["real8:accounts:persons:write"]).await?;
    let request = crate::handlers::PersonBody {
        full_name: text_value(&body["full_name"])
            .ok_or_else(|| (StatusCode::BAD_REQUEST, "full_name is required".to_string()))?,
        email: text_value(&body["email"])
            .ok_or_else(|| (StatusCode::BAD_REQUEST, "email is required".to_string()))?,
        phone: text_value(&body["phone"]),
        business_name: text_value(&body["business_name"]),
        address: text_value(&body["address"]),
    };
    let _ = crate::handlers::upsert_person(State(state), headers, Json(request)).await?;
    Ok(Json(AdminUiResponse::redirect("persons")))
}

/// `GET /v1/admin/workspace` - the workspace counters.
#[utoipa::path(
    get,
    path = "/v1/admin/workspace",
    responses(
        (status = 200, description = "Workspace metrics"),
        (status = 403, description = "Caller lacks a real8:accounts read scope")
    ),
    security(("real8:accounts:workspace:read" = [])),
    tag = "admin-ui"
)]
pub async fn admin_workspace(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize_any(&state, &headers, READ_SCOPES).await?;
    let env_id = a.env_id();
    let mut conn = state.pool.begin().await.map_err(|_| db_err())?;
    set_tenant_context(&mut conn, env_id)
        .await
        .map_err(|_| db_err())?;
    let metrics: Vec<(&str, &str)> = vec![
        (
            "Favorites",
            "SELECT count(*)::BIGINT FROM accounts.favorites WHERE env_id = $1",
        ),
        (
            "Comparables",
            "SELECT count(*)::BIGINT FROM accounts.comparables WHERE env_id = $1",
        ),
        (
            "Search layouts",
            "SELECT count(*)::BIGINT FROM accounts.search_layouts WHERE env_id = $1",
        ),
    ];
    let mut rows = Vec::with_capacity(metrics.len());
    for (metric, sql) in metrics {
        let value: i64 = sqlx::query_scalar(sql)
            .bind(env_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(|_| db_err())?;
        rows.push(serde_json::json!({ "id": metric, "metric": metric, "value": value }));
    }
    conn.commit().await.map_err(|_| db_err())?;
    Ok(Json(serde_json::Value::Array(rows)))
}

/// `GET /v1/admin/settings` - the accounts posture rows.
#[utoipa::path(
    get,
    path = "/v1/admin/settings",
    responses(
        (status = 200, description = "Settings"),
        (status = 403, description = "Caller lacks a real8:accounts read scope")
    ),
    security(("real8:accounts:persons:read" = [])),
    tag = "admin-ui"
)]
pub async fn admin_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize_any(&state, &headers, READ_SCOPES).await?;
    let rows = vec![
        serde_json::json!({
            "id": "environment",
            "key": "Environment",
            "value": a.env_id().to_string(),
        }),
        serde_json::json!({
            "id": "key",
            "key": "Person key",
            "value": "email per environment - a repeat updates the contact details",
        }),
        serde_json::json!({
            "id": "status",
            "key": "Registration status",
            "value": "submitted, updated, registered, in_progress or suspended",
        }),
    ];
    Ok(Json(serde_json::Value::Array(rows)))
}
