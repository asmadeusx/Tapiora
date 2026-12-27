-- Slice 11: employee role for users linked to an employee record.
ALTER TABLE users DROP CONSTRAINT IF EXISTS users_role_check;
ALTER TABLE users
    ADD CONSTRAINT users_role_check CHECK (role IN ('admin', 'readonly', 'employee'));

ALTER TABLE users
    ADD COLUMN employee_id uuid NULL REFERENCES employees(id);

CREATE INDEX users_employee_id_idx ON users(employee_id);
