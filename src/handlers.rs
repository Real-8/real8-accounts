// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Real8:Accounts
// SPDX-License-Identifier: Apache-2.0

//! Real8:Accounts HTTP handlers - person records and the personal workspace
//! (`DESIGN.md` §4).

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::config::AccountsConfig;
use crate::policy::Engine;

/// Shared application state bound into the shell.
#[derive(Clone)]
pub struct AppState {
    /// Accounts configuration.
    pub config: Arc<AccountsConfig>,
    /// Capped PostgreSQL pool.
    pub pool: sqlx::PgPool,
    /// Shield policy engine - step 5 is the only gate.
    pub policy: Arc<Engine>,
    /// Certificate workload map for bearer-first fallback authentication.
    pub workload_registry: sentin8::auth::workload_registry::WorkloadMap,
}

/// Liveness payload returned by `GET /v1/health`.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct HealthBuild {
    /// `ok` while the process is live.
    pub status: String,
    /// Service short name.
    pub service: String,
    /// Build identity.
    pub version: String,
    /// Build hash.
    pub build: String,
}

/// Registration status of a person record.
pub const STATUS_SUBMITTED: &str = "submitted";
/// The person was verified and registered.
pub const STATUS_REGISTERED: &str = "registered";
/// The person is suspended.
pub const STATUS_SUSPENDED: &str = "suspended";

/// A person record as returned by the reads.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonView {
    /// Person identifier.
    pub id: Uuid,
    /// Display name.
    pub full_name: String,
    /// Contact email.
    pub email: String,
    /// Phone number, when supplied.
    pub phone: Option<String>,
    /// Business name.
    pub business_name: String,
    /// Street address, when supplied.
    pub address: Option<String>,
    /// Registration status.
    pub status: String,
    /// Licence or role keys the person holds.
    pub role_keys: Vec<String>,
}

/// A person create or update body.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonBody {
    /// Display name.
    pub full_name: String,
    /// Contact email.
    pub email: String,
    /// Phone number, when supplied.
    pub phone: Option<String>,
    /// Business name.
    pub business_name: Option<String>,
    /// Street address, when supplied.
    pub address: Option<String>,
}

/// A favorite listing body.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct FavoriteBody {
    /// Person the favorite belongs to.
    pub person_id: Uuid,
    /// Listing index saved.
    pub listing_index: String,
}

/// A comparable group body.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ComparableBody {
    /// Person the group belongs to.
    pub person_id: Uuid,
    /// Group name.
    pub name: String,
    /// Listing indices in the group.
    pub listing_indices: Vec<String>,
}

/// A saved search layout body.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LayoutBody {
    /// Person the layout belongs to.
    pub person_id: Uuid,
    /// Layout name.
    pub name: String,
    /// The saved query as JSON.
    pub query: serde_json::Value,
}

/// Workspace query filtering by person.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct WorkspaceQuery {
    /// Person whose workspace is read.
    pub person_id: Uuid,
}

/// Validate a person write.
///
/// Returns the refusal message for a malformed field. The email check is
/// deliberately conservative: one `@`, a non-empty local part and a domain
/// with a dot.
pub fn validate_person(body: &PersonBody) -> Result<(), String> {
    if body.full_name.trim().len() < 3 {
        return Err("full_name must be at least three characters".into());
    }
    let email = body.email.trim();
    let parts: Vec<&str> = email.split('@').collect();
    if parts.len() != 2 || parts[0].is_empty() || !parts[1].contains('.') || email.contains(' ') {
        return Err("email must be a valid address".into());
    }
    Ok(())
}

/// Register or update a person record.
///
/// The record is keyed by `(env_id, id)` and unique on email per environment.
/// A new record starts `submitted`; the update never changes the status.
///
/// # Errors
/// Returns `400` for an invalid body, `403` when the caller lacks the write
/// scope.
#[utoipa::path(
    post,
    path = "/v1/persons",
    request_body = PersonBody,
    responses(
        (status = 200, description = "Stored person", body = PersonView),
        (status = 400, description = "Invalid person"),
        (status = 403, description = "Missing real8:accounts:persons:write")
    ),
    security(("real8:accounts:persons:write" = [])),
    tag = "accounts"
)]
pub async fn upsert_person(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PersonBody>,
) -> Result<Json<PersonView>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:accounts:persons:write").await?;
    validate_person(&body).map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    let id = a
        .subject_id()
        .and_then(|s| Uuid::parse_str(&s).ok())
        .unwrap_or_else(Uuid::new_v4);
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let row = sqlx::query(
        "INSERT INTO accounts.persons \
         (id, env_id, full_name, email, phone, business_name, address, status) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         ON CONFLICT (env_id, email) DO UPDATE SET \
           full_name = EXCLUDED.full_name, phone = EXCLUDED.phone, \
           business_name = EXCLUDED.business_name, address = EXCLUDED.address, \
           updated_at = now() \
         RETURNING id, full_name, email, phone, business_name, address, status, role_keys",
    )
    .bind(id)
    .bind(a.env_id())
    .bind(body.full_name.trim())
    .bind(body.email.trim())
    .bind(&body.phone)
    .bind(body.business_name.as_deref().unwrap_or("").trim())
    .bind(&body.address)
    .bind(STATUS_SUBMITTED)
    .fetch_one(&mut *conn)
    .await
    .map_err(err_db)?;

    let person_id: Uuid = row.get("id");
    let payload = serde_json::json!({
        "person_id": person_id,
        "status": STATUS_SUBMITTED,
    });
    sentin8::bus::outbox::insert_outbox_row(
        &mut *conn,
        a.env_id(),
        "accounts",
        "real8:accounts:person:registered",
        &payload,
    )
    .await
    .map_err(|_| err_db(()))?;

    let audit = sentin8::audit::AuditEvent::builder()
        .service("real8:accounts")
        .action(sentin8::audit::AuditAction::Create)
        .resource("person", person_id.to_string())
        .actor(a.subject(), "user")
        .tenant(sentin8::config::SYSTEM_ORG_ID, a.env_id())
        .correlation_id(String::new())
        .message("person recorded")
        .details(payload)
        .build();
    sentin8::audit::journal_insert(&mut *conn, &audit)
        .await
        .map_err(err_db)?;

    conn.commit().await.map_err(err_db)?;

    Ok(Json(PersonView {
        id: person_id,
        full_name: row.get("full_name"),
        email: row.get("email"),
        phone: row.get("phone"),
        business_name: row.get("business_name"),
        address: row.get("address"),
        status: row.get("status"),
        role_keys: row.get("role_keys"),
    }))
}

/// List person records, newest first.
///
/// # Errors
/// Returns `403` when the caller lacks the read scope.
#[utoipa::path(
    get,
    path = "/v1/persons",
    params(WorkspaceQuery),
    responses(
        (status = 200, description = "Persons", body = Vec<PersonView>),
        (status = 403, description = "Missing real8:accounts:persons:read")
    ),
    security(("real8:accounts:persons:read" = [])),
    tag = "accounts"
)]
pub async fn list_persons(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(_query): Query<WorkspaceQuery>,
) -> Result<Json<Vec<PersonView>>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:accounts:persons:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let rows = sqlx::query(
        "SELECT id, full_name, email, phone, business_name, address, status, role_keys \
         FROM accounts.persons WHERE env_id = $1 ORDER BY updated_at DESC LIMIT 200",
    )
    .bind(a.env_id())
    .fetch_all(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let out = rows.into_iter().map(row_to_person).collect();
    Ok(Json(out))
}

/// Read one person record by identifier.
///
/// # Errors
/// Returns `404` when the person does not exist, `403` when the caller lacks
/// the read scope.
#[utoipa::path(
    get,
    path = "/v1/persons/{id}",
    params(("id" = Uuid, Path, description = "Person identifier")),
    responses(
        (status = 200, description = "Person", body = PersonView),
        (status = 404, description = "Person not found"),
        (status = 403, description = "Missing real8:accounts:persons:read")
    ),
    security(("real8:accounts:persons:read" = [])),
    tag = "accounts"
)]
pub async fn get_person(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<PersonView>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:accounts:persons:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let row = sqlx::query(
        "SELECT id, full_name, email, phone, business_name, address, status, role_keys \
         FROM accounts.persons WHERE env_id = $1 AND id = $2",
    )
    .bind(a.env_id())
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let Some(row) = row else {
        return Err((StatusCode::NOT_FOUND, "person not found".into()));
    };
    Ok(Json(row_to_person(row)))
}

/// List a person's favorites.
///
/// # Errors
/// Returns `403` when the caller lacks the read scope.
#[utoipa::path(
    get,
    path = "/v1/favorites",
    params(WorkspaceQuery),
    responses(
        (status = 200, description = "Favorites"),
        (status = 403, description = "Missing real8:accounts:workspace:read")
    ),
    security(("real8:accounts:workspace:read" = [])),
    tag = "accounts"
)]
pub async fn list_favorites(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<WorkspaceQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:accounts:workspace:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let rows = sqlx::query(
        "SELECT listing_index FROM accounts.favorites \
         WHERE env_id = $1 AND person_id = $2 ORDER BY created_at DESC LIMIT 200",
    )
    .bind(a.env_id())
    .bind(query.person_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let out: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            let index: String = row.get("listing_index");
            serde_json::json!({ "id": index, "listing_index": index })
        })
        .collect();
    Ok(Json(serde_json::Value::Array(out)))
}

/// Add a favorite listing.
///
/// # Errors
/// Returns `400` for an empty listing index, `403` when the caller lacks the
/// write scope.
#[utoipa::path(
    post,
    path = "/v1/favorites",
    request_body = FavoriteBody,
    responses(
        (status = 200, description = "Favorite stored"),
        (status = 400, description = "Invalid favorite"),
        (status = 403, description = "Missing real8:accounts:workspace:write")
    ),
    security(("real8:accounts:workspace:write" = [])),
    tag = "accounts"
)]
pub async fn add_favorite(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<FavoriteBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:accounts:workspace:write").await?;
    if body.listing_index.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "listing_index is required".into()));
    }
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    sqlx::query(
        "INSERT INTO accounts.favorites (env_id, person_id, listing_index) VALUES ($1, $2, $3) \
         ON CONFLICT (env_id, person_id, listing_index) DO NOTHING",
    )
    .bind(a.env_id())
    .bind(body.person_id)
    .bind(body.listing_index.trim())
    .execute(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    Ok(Json(
        serde_json::json!({ "listing_index": body.listing_index.trim(), "stored": true }),
    ))
}

/// List a person's comparable groups.
///
/// # Errors
/// Returns `403` when the caller lacks the read scope.
#[utoipa::path(
    get,
    path = "/v1/comparables",
    params(WorkspaceQuery),
    responses(
        (status = 200, description = "Comparables"),
        (status = 403, description = "Missing real8:accounts:workspace:read")
    ),
    security(("real8:accounts:workspace:read" = [])),
    tag = "accounts"
)]
pub async fn list_comparables(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<WorkspaceQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:accounts:workspace:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let rows = sqlx::query(
        "SELECT name, listing_indices FROM accounts.comparables \
         WHERE env_id = $1 AND person_id = $2 ORDER BY name LIMIT 200",
    )
    .bind(a.env_id())
    .bind(query.person_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let out: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            let name: String = row.get("name");
            serde_json::json!({
                "id": name,
                "name": name,
                "listing_indices": row.get::<Vec<String>, _>("listing_indices"),
            })
        })
        .collect();
    Ok(Json(serde_json::Value::Array(out)))
}

/// Save a comparable group.
///
/// # Errors
/// Returns `400` for an empty name, `403` when the caller lacks the write
/// scope.
#[utoipa::path(
    post,
    path = "/v1/comparables",
    request_body = ComparableBody,
    responses(
        (status = 200, description = "Comparable stored"),
        (status = 400, description = "Invalid comparable"),
        (status = 403, description = "Missing real8:accounts:workspace:write")
    ),
    security(("real8:accounts:workspace:write" = [])),
    tag = "accounts"
)]
pub async fn add_comparable(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<ComparableBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:accounts:workspace:write").await?;
    if body.name.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "name is required".into()));
    }
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    sqlx::query(
        "INSERT INTO accounts.comparables (env_id, person_id, name, listing_indices) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (env_id, person_id, name) DO UPDATE SET \
           listing_indices = EXCLUDED.listing_indices, updated_at = now()",
    )
    .bind(a.env_id())
    .bind(body.person_id)
    .bind(body.name.trim())
    .bind(&body.listing_indices)
    .execute(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    Ok(Json(
        serde_json::json!({ "name": body.name.trim(), "stored": true }),
    ))
}

/// List a person's saved search layouts.
///
/// # Errors
/// Returns `403` when the caller lacks the read scope.
#[utoipa::path(
    get,
    path = "/v1/layouts",
    params(WorkspaceQuery),
    responses(
        (status = 200, description = "Layouts"),
        (status = 403, description = "Missing real8:accounts:workspace:read")
    ),
    security(("real8:accounts:workspace:read" = [])),
    tag = "accounts"
)]
pub async fn list_layouts(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<WorkspaceQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:accounts:workspace:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let rows = sqlx::query(
        "SELECT name, query FROM accounts.search_layouts \
         WHERE env_id = $1 AND person_id = $2 ORDER BY name LIMIT 200",
    )
    .bind(a.env_id())
    .bind(query.person_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let out: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            let name: String = row.get("name");
            serde_json::json!({
                "id": name,
                "name": name,
                "query": row.get::<serde_json::Value, _>("query"),
            })
        })
        .collect();
    Ok(Json(serde_json::Value::Array(out)))
}

/// Save a search layout.
///
/// # Errors
/// Returns `400` for an empty name, `403` when the caller lacks the write
/// scope.
#[utoipa::path(
    post,
    path = "/v1/layouts",
    request_body = LayoutBody,
    responses(
        (status = 200, description = "Layout stored"),
        (status = 400, description = "Invalid layout"),
        (status = 403, description = "Missing real8:accounts:workspace:write")
    ),
    security(("real8:accounts:workspace:write" = [])),
    tag = "accounts"
)]
pub async fn save_layout(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<LayoutBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:accounts:workspace:write").await?;
    if body.name.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "name is required".into()));
    }
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    sqlx::query(
        "INSERT INTO accounts.search_layouts (env_id, person_id, name, query) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (env_id, person_id, name) DO UPDATE SET \
           query = EXCLUDED.query, updated_at = now()",
    )
    .bind(a.env_id())
    .bind(body.person_id)
    .bind(body.name.trim())
    .bind(&body.query)
    .execute(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    Ok(Json(
        serde_json::json!({ "name": body.name.trim(), "stored": true }),
    ))
}

/// Map a person row into its wire view.
fn row_to_person(row: sqlx::postgres::PgRow) -> PersonView {
    PersonView {
        id: row.get("id"),
        full_name: row.get("full_name"),
        email: row.get("email"),
        phone: row.get("phone"),
        business_name: row.get("business_name"),
        address: row.get("address"),
        status: row.get("status"),
        role_keys: row.get("role_keys"),
    }
}

/// Set the transaction-local tenant context on a connection.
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

/// Map a database failure to a sanitized HTTP 500.
fn err_db<E>(_: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, "database error".into())
}

/// Authorize one accounts action after identity verification.
async fn authorize(
    state: &AppState,
    headers: &HeaderMap,
    action: &str,
) -> Result<crate::auth::AuthContext, (StatusCode, String)> {
    let a = crate::auth::verify(&state.workload_registry, &state.config, headers).await?;
    crate::policy::require(
        &state.policy,
        &a,
        headers,
        sentin8::shield::EvalTarget::new(action),
    )
    .await?;
    Ok(a)
}

/// Liveness probe for Captain.
#[utoipa::path(
    get,
    path = "/v1/health",
    responses((status = 200, description = "Liveness", body = HealthBuild)),
    tag = "meta"
)]
pub async fn health() -> Json<HealthBuild> {
    Json(HealthBuild {
        status: "ok".into(),
        service: "accounts".into(),
        version: sentin8::build_info::id(),
        build: sentin8::build_info::build_hash().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person() -> PersonBody {
        PersonBody {
            full_name: "Ada Example".into(),
            email: "ada@example.com".into(),
            phone: None,
            business_name: Some("Example Realty".into()),
            address: Some("12 King Street".into()),
        }
    }

    #[test]
    fn a_valid_person_passes_validation() {
        assert!(validate_person(&person()).is_ok());
    }

    #[test]
    fn a_short_name_is_refused() {
        let mut p = person();
        p.full_name = "Al".into();
        assert!(validate_person(&p).is_err());
    }

    #[test]
    fn an_invalid_email_is_refused() {
        for bad in [
            "ada",
            "ada@",
            "@example.com",
            "ada@example",
            "ada @example.com",
        ] {
            let mut p = person();
            p.email = bad.into();
            assert!(validate_person(&p).is_err(), "expected {bad} to be refused");
        }
    }
}

// ── Workspace layout persistence (DESIGN.md §4) ────────────────────────────

/// A saved workspace layout write body.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LayoutWriteBody {
    /// Person the layout belongs to.
    pub person_id: Uuid,
    /// Layout name.
    pub name: String,
    /// The layout split-tree JSON.
    pub layout: serde_json::Value,
}

/// List a person's saved workspace layouts.
///
/// # Errors
/// Returns `403` when the caller lacks the read scope.
#[utoipa::path(
    get,
    path = "/v1/workspace/layouts",
    params((
        "person_id" = Uuid, Query,
        description = "Person whose layouts are read"
    )),
    responses(
        (status = 200, description = "Saved layouts"),
        (status = 403, description = "Missing real8:accounts:workspace:read")
    ),
    security(("real8:accounts:workspace:read" = [])),
    tag = "accounts"
)]
pub async fn list_workspace_layouts(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<WorkspaceQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:accounts:workspace:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let rows = sqlx::query(
        "SELECT name, layout FROM accounts.workspace_layouts \
         WHERE env_id = $1 AND person_id = $2 ORDER BY name LIMIT 50",
    )
    .bind(a.env_id())
    .bind(query.person_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let out: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            let name: String = row.get("name");
            serde_json::json!({
                "id": name,
                "name": name,
                "layout": row.get::<serde_json::Value, _>("layout"),
            })
        })
        .collect();
    Ok(Json(serde_json::Value::Array(out)))
}

/// Save a workspace layout.
///
/// # Errors
/// Returns `400` for an empty name, `403` when the caller lacks the write
/// scope.
#[utoipa::path(
    post,
    path = "/v1/workspace/layouts",
    request_body = LayoutWriteBody,
    responses(
        (status = 200, description = "Layout stored"),
        (status = 400, description = "Invalid layout"),
        (status = 403, description = "Missing real8:accounts:workspace:write")
    ),
    security(("real8:accounts:workspace:write" = [])),
    tag = "accounts"
)]
pub async fn save_workspace_layout(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<LayoutWriteBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:accounts:workspace:write").await?;
    if body.name.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "name is required".into()));
    }
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    sqlx::query(
        "INSERT INTO accounts.workspace_layouts (env_id, person_id, name, layout) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (env_id, person_id, name) DO UPDATE SET \
           layout = EXCLUDED.layout, updated_at = now()",
    )
    .bind(a.env_id())
    .bind(body.person_id)
    .bind(body.name.trim())
    .bind(&body.layout)
    .execute(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    Ok(Json(
        serde_json::json!({ "name": body.name.trim(), "stored": true }),
    ))
}

// ── Subscription state (DESIGN.md §4) ──────────────────────────────────────

/// A subscription write body.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SubscriptionBody {
    /// Person the subscription belongs to.
    pub person_id: Uuid,
    /// Plan identifier.
    pub plan_id: String,
    /// Status (`active`, `past_due`, `canceled`, `trialing`).
    pub status: Option<String>,
}

/// Read a person's subscription state.
///
/// # Errors
/// Returns `404` when the person has no subscription, `403` when the caller
/// lacks the read scope.
#[utoipa::path(
    get,
    path = "/v1/subscriptions",
    params((
        "person_id" = Uuid, Query,
        description = "Person whose subscription is read"
    )),
    responses(
        (status = 200, description = "Subscription"),
        (status = 404, description = "No subscription"),
        (status = 403, description = "Missing real8:accounts:workspace:read")
    ),
    security(("real8:accounts:workspace:read" = [])),
    tag = "accounts"
)]
pub async fn get_subscription(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<WorkspaceQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:accounts:workspace:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let row = sqlx::query(
        "SELECT plan_id, status, current_period_end FROM accounts.subscriptions \
         WHERE env_id = $1 AND person_id = $2",
    )
    .bind(a.env_id())
    .bind(query.person_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let Some(row) = row else {
        return Err((StatusCode::NOT_FOUND, "no subscription".into()));
    };
    Ok(Json(serde_json::json!({
        "person_id": query.person_id,
        "plan_id": row.get::<String, _>("plan_id"),
        "status": row.get::<String, _>("status"),
    })))
}

/// Save a person's subscription state.
///
/// # Errors
/// Returns `400` for an unknown status, `403` when the caller lacks the write
/// scope.
#[utoipa::path(
    post,
    path = "/v1/subscriptions",
    request_body = SubscriptionBody,
    responses(
        (status = 200, description = "Subscription stored"),
        (status = 400, description = "Invalid subscription"),
        (status = 403, description = "Missing real8:accounts:workspace:write")
    ),
    security(("real8:accounts:workspace:write" = [])),
    tag = "accounts"
)]
pub async fn save_subscription(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SubscriptionBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:accounts:workspace:write").await?;
    if body.plan_id.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "plan_id is required".into()));
    }
    let status = body.status.unwrap_or_else(|| "active".to_string());
    if !matches!(
        status.as_str(),
        "active" | "past_due" | "canceled" | "trialing"
    ) {
        return Err((
            StatusCode::BAD_REQUEST,
            "status must be active, past_due, canceled or trialing".into(),
        ));
    }
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    sqlx::query(
        "INSERT INTO accounts.subscriptions (env_id, person_id, plan_id, status) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (env_id, person_id) DO UPDATE SET \
           plan_id = EXCLUDED.plan_id, status = EXCLUDED.status, updated_at = now()",
    )
    .bind(a.env_id())
    .bind(body.person_id)
    .bind(body.plan_id.trim())
    .bind(&status)
    .execute(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    Ok(Json(
        serde_json::json!({ "person_id": body.person_id, "stored": true }),
    ))
}
