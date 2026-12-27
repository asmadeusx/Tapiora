-- Slice 12: performance indexes, licenses, inventory, attachments, API tokens.

CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE INDEX IF NOT EXISTS assets_warranty_until_idx ON assets(warranty_until);
CREATE INDEX IF NOT EXISTS assignments_asset_returned_idx ON assignments(asset_id, returned_at);
CREATE INDEX IF NOT EXISTS events_entity_created_idx ON events(entity_type, entity_id, created_at DESC);
CREATE INDEX IF NOT EXISTS assets_name_trgm_idx ON assets USING gin (name gin_trgm_ops);
CREATE INDEX IF NOT EXISTS assets_serial_trgm_idx ON assets USING gin (serial_number gin_trgm_ops);
CREATE INDEX IF NOT EXISTS assets_inventory_trgm_idx ON assets USING gin (inventory_number gin_trgm_ops);
CREATE INDEX IF NOT EXISTS assets_short_code_trgm_idx ON assets USING gin (short_code gin_trgm_ops);
CREATE INDEX IF NOT EXISTS locations_name_trgm_idx ON locations USING gin (name gin_trgm_ops);
CREATE INDEX IF NOT EXISTS employees_full_name_trgm_idx ON employees USING gin (full_name gin_trgm_ops);

CREATE TABLE licenses (
    id           uuid PRIMARY KEY,
    name         text NOT NULL,
    vendor       text NULL,
    license_key  text NULL,
    license_type text NOT NULL DEFAULT 'subscription'
                 CHECK (license_type IN ('subscription', 'perpetual', 'other')),
    seats        integer NULL CHECK (seats IS NULL OR seats >= 0),
    expires_at   date NULL,
    asset_id     uuid NULL REFERENCES assets(id),
    employee_id  uuid NULL REFERENCES employees(id),
    notes        text NULL,
    is_active    boolean NOT NULL DEFAULT true,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX licenses_expires_at_idx ON licenses(expires_at);

CREATE TABLE inventory_sessions (
    id          uuid PRIMARY KEY,
    name        text NOT NULL,
    location_id uuid NULL REFERENCES locations(id),
    status      text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'closed')),
    notes       text NULL,
    created_by  uuid NULL REFERENCES users(id),
    started_at  timestamptz NOT NULL DEFAULT now(),
    closed_at   timestamptz NULL
);

CREATE TABLE inventory_items (
    id                   uuid PRIMARY KEY,
    session_id           uuid NOT NULL REFERENCES inventory_sessions(id) ON DELETE CASCADE,
    asset_id             uuid NOT NULL REFERENCES assets(id),
    expected_location_id uuid NULL REFERENCES locations(id),
    found                boolean NOT NULL DEFAULT false,
    scanned_at           timestamptz NULL,
    UNIQUE (session_id, asset_id)
);

CREATE INDEX inventory_items_session_idx ON inventory_items(session_id);

CREATE TABLE asset_attachments (
    id           uuid PRIMARY KEY,
    asset_id     uuid NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
    filename     text NOT NULL,
    content_type text NULL,
    size_bytes   bigint NOT NULL,
    stored_name  text NOT NULL UNIQUE,
    uploaded_by  uuid NULL REFERENCES users(id),
    created_at   timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX asset_attachments_asset_idx ON asset_attachments(asset_id);

CREATE TABLE location_attachments (
    id           uuid PRIMARY KEY,
    location_id  uuid NOT NULL REFERENCES locations(id) ON DELETE CASCADE,
    filename     text NOT NULL,
    content_type text NULL,
    size_bytes   bigint NOT NULL,
    stored_name  text NOT NULL UNIQUE,
    uploaded_by  uuid NULL REFERENCES users(id),
    created_at   timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX location_attachments_location_idx ON location_attachments(location_id);

CREATE TABLE api_tokens (
    id           uuid PRIMARY KEY,
    user_id      uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name         text NOT NULL,
    token_hash   text NOT NULL UNIQUE,
    created_at   timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz NULL,
    revoked_at   timestamptz NULL
);

CREATE INDEX api_tokens_user_idx ON api_tokens(user_id);
