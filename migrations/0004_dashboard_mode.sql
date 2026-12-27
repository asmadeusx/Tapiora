-- Dashboard mode preference per user.
ALTER TABLE users
    ADD COLUMN dashboard_mode text NOT NULL DEFAULT 'minimal'
    CHECK (dashboard_mode IN ('minimal', 'detailed'));
