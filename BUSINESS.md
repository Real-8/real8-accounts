<!--
SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
SPDX-FileCopyrightText: Copyright Contributors to the Real8:Accounts
SPDX-License-Identifier: Apache-2.0
-->

# Real8:Accounts - Business Requirements & Functionality

> Audience: product owners and business analysts. See [architecture](README.md)
> and [detailed design](DESIGN.md).

## 1. Business Purpose

The person record and the personal workspace: one record per person with its contact details and registration status, and the favorites, comparable groups and saved search layouts that belong to that person.

## 2. Business Scope (What the service Provides)

- A person is keyed by email per environment; a repeat with the same email updates the contact details and leaves the status unchanged.
- The email check is conservative: one `@`, a non-empty local part and a domain with a dot.
- A new record starts `submitted`; the workspace rows belong to the same person id.
- Every table carries forced row-level security on `env_id`.
- Saving a workspace layout with a name the person already has replaces that row and never duplicates it.
- A subscription records the plan and billing reference the platform returned; the service never computes a price.

## 3. Business Capabilities

| Capability | Business rule |
|---|---|
| A person is keyed by email per environment; a repeat with the same email updates the contact details and leaves the status unchanged | A person is keyed by email per environment; a repeat with the same email updates the contact details and leaves the status unchanged. |
| The email check is conservative: one `@` | The email check is conservative: one `@`, a non-empty local part and a domain with a dot. |
| A new record starts `submitted`; the workspace rows belong to the same person id | A new record starts `submitted`; the workspace rows belong to the same person id. |
| Every table carries forced row-level security on `env_id` | Every table carries forced row-level security on `env_id`. |
| A workspace layout save replaces the same name | Saving a workspace layout with a name the person already has replaces that row and never duplicates it. |
| The accounts service does not price a plan | A subscription records the plan and billing reference the platform returned; the service never computes a price. |

## 4. Business Events (Outbound)

| Event | Fires when |
|---|---|
| `real8:accounts:person:registered` | A person record is created or updated |

## 5. Business Rules & Invariants

- A person is keyed by email per environment; a repeat with the same email updates the contact details and leaves the status unchanged.
- The email check is conservative: one `@`, a non-empty local part and a domain with a dot.
- A new record starts `submitted`; the workspace rows belong to the same person id.
- Every table carries forced row-level security on `env_id`.

## 6. Target-User Roles & Use Cases

| Role | Use case |
|---|---|
| Real estate agent | Reads and updates the records this service owns |
| Operator | Reviews the service's operator page in the console |
| Model operator | Loads the provisioned rows this service reads |

## 7. KPIs / Success Criteria

- A write commits in one transaction with its outbox and audit rows.
- A repeated request with the same key does not create a duplicate.
- Every operator page resolves and reads a served data endpoint.

## 8. Dependencies & Reliance on Other Services

| Dependency | Purpose |
|---|---|
| Sentin8:Auth | Token verification and workload identity |
| Shield | Authorization decisions |
| Sentin8:Bus | Domain events |
| Sentin8:Sys | Audit journal ingest |
| Sentin8:BFF | Ingress for the app and console |

## 9. Acceptance Criteria

- The unit tests pass.
- The router and the OpenAPI document stay in parity.
- Every registered SDUI page resolves and its data endpoint is served.

## 10. Open Business Questions

- See the group [BUSINESS.md](../BUSINESS.md) section 10.
