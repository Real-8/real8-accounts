-- SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
-- SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
-- SPDX-FileCopyrightText: Copyright Contributors to the Real8:Accounts
-- SPDX-License-Identifier: Apache-2.0

-- Real8:Accounts - schema `accounts`: person records and the personal
-- workspace (favorites, comparables, saved search layouts).

CREATE SCHEMA IF NOT EXISTS accounts;

CREATE TABLE IF NOT EXISTS accounts.persons (
    id              UUID NOT NULL,
    env_id          UUID NOT NULL,
    full_name       TEXT NOT NULL,
    email           TEXT NOT NULL,
    phone           TEXT,
    business_name   TEXT NOT NULL DEFAULT '',
    address         TEXT,
    status          TEXT NOT NULL DEFAULT 'submitted'
                    CHECK (status IN ('submitted','updated','registered','in_progress','suspended')),
    role_keys       TEXT[] NOT NULL DEFAULT '{}',
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (env_id, id),
    UNIQUE (env_id, email)
);

CREATE TABLE IF NOT EXISTS accounts.favorites (
    env_id          UUID NOT NULL,
    person_id       UUID NOT NULL,
    listing_index   TEXT NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (env_id, person_id, listing_index)
);

CREATE TABLE IF NOT EXISTS accounts.comparables (
    env_id          UUID NOT NULL,
    person_id       UUID NOT NULL,
    name            TEXT NOT NULL,
    listing_indices TEXT[] NOT NULL DEFAULT '{}',
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (env_id, person_id, name)
);

CREATE TABLE IF NOT EXISTS accounts.search_layouts (
    env_id          UUID NOT NULL,
    person_id       UUID NOT NULL,
    name            TEXT NOT NULL,
    query           JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (env_id, person_id, name)
);

ALTER TABLE accounts.persons ENABLE ROW LEVEL SECURITY;
ALTER TABLE accounts.persons FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS accounts_persons_tenant ON accounts.persons;
CREATE POLICY accounts_persons_tenant ON accounts.persons
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
ALTER TABLE accounts.favorites ENABLE ROW LEVEL SECURITY;
ALTER TABLE accounts.favorites FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS accounts_favorites_tenant ON accounts.favorites;
CREATE POLICY accounts_favorites_tenant ON accounts.favorites
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
ALTER TABLE accounts.comparables ENABLE ROW LEVEL SECURITY;
ALTER TABLE accounts.comparables FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS accounts_comparables_tenant ON accounts.comparables;
CREATE POLICY accounts_comparables_tenant ON accounts.comparables
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
ALTER TABLE accounts.search_layouts ENABLE ROW LEVEL SECURITY;
ALTER TABLE accounts.search_layouts FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS accounts_search_layouts_tenant ON accounts.search_layouts;
CREATE POLICY accounts_search_layouts_tenant ON accounts.search_layouts
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());


-- Local outbox (DBX producer path: written in the same transaction as the
-- domain change; the shell's relay drains it to Sentin8:Bus).

-- The saved workspace layout: the split-tree JSON the workspace host paints.
CREATE TABLE IF NOT EXISTS accounts.workspace_layouts (
    env_id          UUID NOT NULL,
    person_id       UUID NOT NULL,
    name            TEXT NOT NULL,
    layout          JSONB NOT NULL,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (env_id, person_id, name)
);

-- Subscription state (no card data: the payment method stays with the rail).
CREATE TABLE IF NOT EXISTS accounts.subscriptions (
    env_id          UUID NOT NULL,
    person_id       UUID NOT NULL,
    plan_id         TEXT NOT NULL,
    status          TEXT NOT NULL DEFAULT 'active'
                    CHECK (status IN ('active','past_due','canceled','trialing')),
    current_period_end TIMESTAMPTZ,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (env_id, person_id)
);

CREATE TABLE IF NOT EXISTS accounts.outbox (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id              UUID NOT NULL,
    event_type          TEXT NOT NULL,
    stream_family       TEXT NOT NULL,
    payload             JSONB NOT NULL,
    publisher_id_token  TEXT,
    publisher_subject   TEXT,
    relayed             BOOLEAN NOT NULL DEFAULT false,
    relayed_at          TIMESTAMPTZ,
    relay_attempts      INTEGER NOT NULL DEFAULT 0,
    next_retry_at       TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_accounts_outbox_unrelayed
    ON accounts.outbox (created_at) WHERE relayed = false;
ALTER TABLE accounts.outbox ENABLE ROW LEVEL SECURITY;
ALTER TABLE accounts.outbox FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS accounts_outbox_select ON accounts.outbox;
CREATE POLICY accounts_outbox_select ON accounts.outbox FOR SELECT
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
DROP POLICY IF EXISTS accounts_outbox_insert ON accounts.outbox;
CREATE POLICY accounts_outbox_insert ON accounts.outbox FOR INSERT
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
DROP POLICY IF EXISTS accounts_outbox_update ON accounts.outbox;
CREATE POLICY accounts_outbox_update ON accounts.outbox FOR UPDATE
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

CREATE OR REPLACE FUNCTION accounts.accounts_notify_outbox() RETURNS TRIGGER
LANGUAGE plpgsql AS $fn$
BEGIN
    PERFORM pg_notify('accounts_outbox_changed', '');
    RETURN NEW;
END;
$fn$;
DROP TRIGGER IF EXISTS accounts_outbox_notify ON accounts.outbox;
CREATE TRIGGER accounts_outbox_notify AFTER INSERT ON accounts.outbox
    FOR EACH ROW EXECUTE FUNCTION accounts.accounts_notify_outbox();

-- Local audit spill journal (pushed to Sentin8:Sys by the shell).
CREATE TABLE IF NOT EXISTS accounts.audit_journal (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id          UUID NOT NULL,
    action          TEXT NOT NULL,
    target_resource_type TEXT,
    target_resource_id    TEXT,
    actor_user_id   TEXT,
    actor_subject_type TEXT,
    severity        TEXT NOT NULL DEFAULT 'info',
    correlation_id  TEXT,
    before_state    JSONB,
    after_state     JSONB,
    details         JSONB,
    pushed          BOOLEAN NOT NULL DEFAULT false,
    pushed_at       TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_accounts_audit_journal_unpushed
    ON accounts.audit_journal (created_at) WHERE pushed = false;
ALTER TABLE accounts.audit_journal ENABLE ROW LEVEL SECURITY;
ALTER TABLE accounts.audit_journal FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS accounts_audit_journal_dml ON accounts.audit_journal;
CREATE POLICY accounts_audit_journal_dml ON accounts.audit_journal
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'real8_accounts_service') THEN
        ALTER ROLE real8_accounts_service SET search_path = accounts, public;
        GRANT USAGE ON SCHEMA accounts TO real8_accounts_service;
        GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA accounts TO real8_accounts_service;
        GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA accounts TO real8_accounts_service;
    END IF;
END $$;
