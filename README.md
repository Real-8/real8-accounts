<!--
SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
SPDX-FileCopyrightText: Copyright Contributors to the Real8:Accounts
SPDX-License-Identifier: Apache-2.0
-->

# Real8:Accounts - person records and the personal workspace

[![License: Apache 2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)

## 1. Summary

The person record and the personal workspace: one record per person with its contact details and registration status, and the favorites, comparable groups and saved search layouts that belong to that person.

## 2. Motivation

Real estate data arrives from many boards in many shapes. The Accounts service owns one piece of that data behind one schema and one PostgreSQL role, so a board is a registry row, a model is a provisioned row, and a place is a shared index rather than something every feature recomputes.

## 3. Architecture & High-Level Design

```mermaid
graph TD
    subgraph platform[\"Sentin8 platform\"]
        AUTH[\"Sentin8:Auth\"]
        SHIELD[\"Shield\"]
        BUS[\"Sentin8:Bus\"]
        SYS[\"Sentin8:Sys\"]
        BFF[\"Sentin8:BFF /proxy/real8-accounts/*\"]
    end
    subgraph real8[\"real8 vertical\"]
        SVC[\"Real8:Accounts\"]
        PEER[\"other real8 services\"]
    end
    PG[(real8 database, schema accounts)]
    BFF -->|\"user token\"| SVC
    SVC <-->|\"FORCE RLS / accounts schema\"| PG
    SVC -->|\"verify token\"| AUTH
    SVC -->|\"step-5 policy\"| SHIELD
    SVC -->|\"outbox relay / POST /v1/produce\"| BUS
    SVC -->|\"M2M / POST /v1/audit\"| SYS
    PEER -->|\"events\"| BUS
    BUS -->|\"events\"| PEER
```

The service runs as the `real8-accounts` binary on the Sentin8 shell. It exposes its public routes and its SDUI operator surface over the `accounts` schema. [DESIGN.md](DESIGN.md) documents the schema, the routes, the registration and the recovery behavior.

## 4. Key Traits and Data Structures

- `accounts.persons` - keyed by `(env_id, id)`; One record per person, unique email per environment
- `accounts.favorites` - keyed by `(env_id, person_id, listing_index)`; Saved listings
- `accounts.comparables` - keyed by `(env_id, person_id, name)`; Named comparable groups
- `accounts.search_layouts` - keyed by `(env_id, person_id, name)`; Saved queries

## 5. Rationale, Trade-offs, and Alternatives

- **One schema and one role per service.** Cross-schema writes never happen; a change is a row plus its owner API or the Bus event.
- **Operator-provisioned rows over code constants.** A board, a regression prefix or a detector is a row an operator loads; a new one is data, not a release.
- **Outbox-first events.** The event row commits in the same transaction as the domain change; a Bus outage delays delivery but never loses it.
- **Rejected:** sharing one schema across services, geocoding or recomputing on the request path, storing credentials as values, and treating a missing row as a zero or default answer.

## 6. Internal Implementation & Invariants

- A workspace layout is stored per person; saving a layout with the same name replaces it and never duplicates the row.
- A subscription row records the plan and the billing reference the platform returned; the service does not price a plan.
- Every table carries forced row-level security on `env_id`.

- A person is keyed by email per environment; a repeat with the same email updates the contact details and leaves the status unchanged.
- The email check is conservative: one `@`, a non-empty local part and a domain with a dot.
- A new record starts `submitted`; the workspace rows belong to the same person id.
- Every table carries forced row-level security on `env_id`.

## 7. Unresolved Questions / Future Designs

- See the group [DESIGN.md](../DESIGN.md) section 10 and the vertical [BUSINESS.md](../BUSINESS.md) section 10.

## Full documentation

See [architecture](README.md), [detailed design](DESIGN.md), [business requirements](BUSINESS.md), [product](PRODUCT.md) and the [security model](SECURITY.md).
