<!--
SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
SPDX-FileCopyrightText: Copyright Contributors to the Real8:Accounts
SPDX-License-Identifier: Apache-2.0
-->

# Real8:Accounts - Detailed Design Document

## 1. Scope & Context

The service owns the `accounts` schema of the `real8` database and the `real8:accounts` service identity. It owns no platform infrastructure and no other service's tables.

```mermaid
graph TD
    Caller -->|\"user token via BFF\"| Svc[Real8:Accounts]
    Svc -->|\"FORCE RLS / accounts schema\"| PG[(real8 database)]
    Svc -->|\"outbox / POST /v1/produce\"| Bus[Sentin8:Bus]
    Svc -->|\"POST /v1/audit\"| Sys[Sentin8:Sys]
    Svc -->|\"verify token\"| Auth[Sentin8:Auth]
    Svc -->|\"step-5 policy\"| Shield[Shield]
```

## 2. Runtime Architecture

```mermaid
graph TD
    subgraph Service
        Handle[HTTP handlers] --> State[AppState: config, pool, policy, workload map]
        Handle --> Store[(accounts schema)]
        Store --> Outbox[outbox row]
        Store --> Audit[audit journal]
        Admin[SDUI admin surface] --> Store
    end
```

The service boots on `sentin8::shell` and loads the workload registry map for the certificate-fallback identity path. The shield policy engine is the one the shell booted; every handler verifies the identity then evaluates the action.

## 3. Data Model

- `accounts.persons` - keyed by `(env_id, id)`; One record per person, unique email per environment
- `accounts.favorites` - keyed by `(env_id, person_id, listing_index)`; Saved listings
- `accounts.comparables` - keyed by `(env_id, person_id, name)`; Named comparable groups
- `accounts.search_layouts` - keyed by `(env_id, person_id, name)`; Saved queries

Every table enables and forces row-level security on `env_id`; the handler sets the tenant context on the connection before any statement. The `accounts.outbox` and `accounts.audit_journal` tables are created by the same `init.sql` and drained by the shell.

## 4. API Surface

| Route | Gate | Notes |
|---|---|---|
| `GET /v1/health` | none | Liveness |
| `POST /v1/persons` | `real8:accounts:persons:write` | Register or update a person |
| `GET /v1/persons` | `real8:accounts:persons:read` | List persons |
| `GET /v1/persons/{id}` | `real8:accounts:persons:read` | Read one person |
| `GET /v1/favorites` | `real8:accounts:workspace:read` | List favorites |
| `POST /v1/favorites` | `real8:accounts:workspace:write` | Add a favorite |
| `GET /v1/comparables` | `real8:accounts:workspace:read` | List comparable groups |
| `POST /v1/comparables` | `real8:accounts:workspace:write` | Save a comparable group |
| `GET /v1/layouts` | `real8:accounts:workspace:read` | List saved search layouts |
| `POST /v1/layouts` | `real8:accounts:workspace:write` | Save a search layout |

The operator surface (`/v1/admin/ui/{*page}` and the admin data routes) reads the same schema; the page path is a wildcard so a two-segment page (`persons/new`) resolves. Emitted events:

| Event | When |
|---|---|
| `real8:accounts:person:registered` | A person record is created or updated |

### Workspace layouts and subscriptions

`GET/POST /v1/workspace/layouts` stores the multi-panel workspace tree (split axes, weights and panel tool ids) per person. The tree is opaque to the service beyond the tenant and person keys, so a new panel type needs no schema change. `GET/POST /v1/subscriptions` records the person's plan selection and billing reference returned by the platform; the accounts service never computes a price. Both surfaces are gated by the accounts policy and audited.

## 5. Cross-Cutting Concerns

### Authentication and authorization

Every handler verifies the bearer token (or the certificate workload identity) then evaluates the Shield action. The scope names are `real8:accounts:*`.

### Tenant resolution and RLS

The handler resolves `env_id` from the verified identity, opens a transaction, and calls `sentin8_set_tenant_context` before any statement.

### Idempotency

A write is keyed by the entity's natural key; a repeated request with the same facts returns the existing row. The outbox writes in the same transaction.

### Audit journaling

A mutation writes an audit event in the same transaction. The shell pushes pending journal rows to `Sentin8:Sys` and retries on failure.

### Health and readiness

`/v1/health` returns status, service name, version and build hash.

## 6. Failure Modes & Recovery

| Situation | Behavior |
|---|---|
| Bus outage | The outbox row persists and the relay retries |
| Sys audit outage | Journal rows persist and the push loop retries |
| Database outage | The transaction rolls back; the handler returns 500 |
| Missing registry row | The handler refuses or reports the absence, never a fabricated value |

## 7. Concurrency & Performance Model

Reads are bounded by a limit on the list routes; writes are single-transaction. No handler calls another service on the request path.

## 8. Invariants, Insecure-Defaults Rejected, Unsafe Rationale

- A person is keyed by email per environment; a repeat with the same email updates the contact details and leaves the status unchanged.
- The email check is conservative: one `@`, a non-empty local part and a domain with a dot.
- A new record starts `submitted`; the workspace rows belong to the same person id.
- Every table carries forced row-level security on `env_id`.

No `unsafe` code exists; the build forbids it.

## 9. Testing Strategy

- Unit tests pin the pure validation rules.
- Contract tests pin the SDUI surface and router-spec parity.
- The end-to-end suite drives the BFF proxy only.

## 10. Open Questions

- Billing execution belongs to the platform; the accounts service stores the selection and the reference only.

- See the group [DESIGN.md](../DESIGN.md) section 10.
