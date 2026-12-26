-- Slice 1 groundwork: locations, employees, assets, assignments, events.

CREATE TABLE locations (
    id         uuid PRIMARY KEY,
    parent_id  uuid NULL REFERENCES locations(id),
    type       text NOT NULL CHECK (type IN (
        'holding', 'legal_entity', 'office', 'room', 'department', 'workplace',
        'rack', 'warehouse', 'common', 'repair'
    )),
    name       text NOT NULL,
    code       text NULL,
    attrs      jsonb NOT NULL DEFAULT '{}',
    notes      text NULL,
    is_active  boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX locations_parent_id_idx ON locations(parent_id);

CREATE TABLE employees (
    id            uuid PRIMARY KEY,
    full_name     text NOT NULL,
    position      text NULL,
    department_id uuid NULL REFERENCES locations(id),
    tab_number    text NULL,
    email         text NULL,
    phone         text NULL,
    is_active     boolean NOT NULL DEFAULT true,
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX employees_department_id_idx ON employees(department_id);

CREATE TABLE assets (
    id               uuid PRIMARY KEY,
    short_code       text UNIQUE NOT NULL,
    inventory_number text UNIQUE NULL,
    serial_number    text NULL,
    name             text NOT NULL,
    type             text NOT NULL CHECK (type IN (
        'laptop', 'pc', 'monitor', 'ups', 'printer', 'mfp', 'server', 'switch', 'phone', 'tablet', 'other'
    )),
    manufacturer     text NULL,
    model            text NULL,
    status           text NOT NULL CHECK (status IN ('in_use', 'storage', 'repair', 'written_off')),
    location_id      uuid NOT NULL REFERENCES locations(id),
    employee_id      uuid NULL REFERENCES employees(id),
    department_id    uuid NULL REFERENCES locations(id),
    attrs            jsonb NOT NULL DEFAULT '{}',
    purchase_date    date NULL,
    warranty_until   date NULL,
    cost             numeric(14, 2) NULL,
    cost_currency    text NOT NULL DEFAULT 'RUB',
    notes            text NULL,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT assets_responsible_not_both CHECK (employee_id IS NULL OR department_id IS NULL)
);

CREATE INDEX assets_location_id_idx ON assets(location_id);
CREATE INDEX assets_employee_id_idx ON assets(employee_id);
CREATE INDEX assets_department_id_idx ON assets(department_id);
CREATE INDEX assets_status_idx ON assets(status);
CREATE INDEX assets_type_idx ON assets(type);

CREATE TABLE assignments (
    id            uuid PRIMARY KEY,
    asset_id      uuid NOT NULL REFERENCES assets(id),
    employee_id   uuid NULL REFERENCES employees(id),
    department_id uuid NULL REFERENCES locations(id),
    location_id   uuid NULL REFERENCES locations(id),
    assigned_at   timestamptz NOT NULL DEFAULT now(),
    returned_at   timestamptz NULL,
    reason        text NULL
);

CREATE INDEX assignments_asset_id_idx ON assignments(asset_id);

CREATE TABLE events (
    id          uuid PRIMARY KEY,
    entity_type text NOT NULL,
    entity_id   uuid NOT NULL,
    event_type  text NOT NULL,
    actor_id    uuid NULL REFERENCES users(id),
    payload     jsonb NOT NULL DEFAULT '{}',
    created_at  timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX events_entity_idx ON events(entity_type, entity_id);
