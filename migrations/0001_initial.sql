-- Slice 0: initial schema (users, settings).

CREATE TABLE users (
    id            uuid PRIMARY KEY,
    email         text NOT NULL UNIQUE,
    password_hash text NOT NULL,
    role          text NOT NULL CHECK (role IN ('admin', 'readonly')),
    theme         text NOT NULL DEFAULT 'system' CHECK (theme IN ('light', 'dark', 'system')),
    language      text NOT NULL DEFAULT 'ru' CHECK (language IN ('ru', 'en')),
    is_active     boolean NOT NULL DEFAULT true,
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE settings (
    key   text PRIMARY KEY,
    value jsonb NOT NULL
);
