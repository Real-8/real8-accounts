<!--
SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
SPDX-FileCopyrightText: Copyright Contributors to the Real8:Accounts
SPDX-License-Identifier: Apache-2.0
-->

# Real8:Accounts - person records and the personal workspace

The person record and the personal workspace: one record per person with its contact details and registration status, and the favorites, comparable groups and saved search layouts that belong to that person.

## Use cases

- A person is keyed by email per environment; a repeat with the same email updates the contact details and leaves the status unchanged.
- The email check is conservative: one `@`, a non-empty local part and a domain with a dot.
- A new record starts `submitted`; the workspace rows belong to the same person id.
- Every table carries forced row-level security on `env_id`.

## Full documentation

See [architecture](README.md), [detailed design](DESIGN.md), [business
requirements](BUSINESS.md) and the [security model](SECURITY.md).
