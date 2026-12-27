-- Slice 12 security & operations: CSRF/session metadata, password history, error aggregation.

ALTER TABLE sessions ADD COLUMN csrf_token text;
ALTER TABLE sessions ADD COLUMN ip_address text NULL;
ALTER TABLE sessions ADD COLUMN user_agent text NULL;
UPDATE sessions
SET csrf_token = md5(random()::text || clock_timestamp()::text || id::text)
WHERE csrf_token IS NULL;
ALTER TABLE sessions ALTER COLUMN csrf_token SET NOT NULL;
ALTER TABLE sessions ALTER COLUMN csrf_token SET DEFAULT md5(random()::text || clock_timestamp()::text);

ALTER TABLE users ADD COLUMN password_changed_at timestamptz NOT NULL DEFAULT now();

CREATE TABLE password_history (
    id            uuid PRIMARY KEY,
    user_id       uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    password_hash text NOT NULL,
    created_at    timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX password_history_user_idx ON password_history(user_id, created_at DESC);

CREATE TABLE error_events (
    id         uuid PRIMARY KEY,
    request_id text NOT NULL,
    method     text NOT NULL,
    path       text NOT NULL,
    status     integer NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX error_events_created_idx ON error_events(created_at DESC);

INSERT INTO settings (key, value) VALUES
    ('password_policy_level', '"top1000"'::jsonb),
    ('password_min_length', '4'::jsonb),
    ('password_history_count', '5'::jsonb),
    ('password_expiry_days', '0'::jsonb)
ON CONFLICT (key) DO NOTHING;
