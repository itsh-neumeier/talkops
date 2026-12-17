-- DECT systems with several base stations (Gigaset N670 IP PRO mini-multicell)
-- and DECT handsets that a base registers by IPUI (ADR 0054).

-- A base station (cell) of a DECT system. The system is a phone row: its MAC
-- is the MAC of the cell with the role 'manager' (the DECT manager).
CREATE TYPE dect_cell_role AS ENUM ('manager', 'base');

CREATE TABLE dect_cells (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    phone_id        UUID NOT NULL REFERENCES phones (id) ON DELETE CASCADE,
    mac             TEXT NOT NULL CHECK (mac ~ '^[0-9a-f]{12}$'),
    name            TEXT NOT NULL DEFAULT '' CHECK (char_length(name) <= 32),
    role            dect_cell_role NOT NULL,
    -- Cluster 1-10 and synchronization level 0-15 of the Gigaset base list.
    cluster         SMALLINT NOT NULL DEFAULT 1 CHECK (cluster BETWEEN 1 AND 10),
    sync_level      SMALLINT NOT NULL DEFAULT 1 CHECK (sync_level BETWEEN 0 AND 15),
    -- The cell gives the LAN synchronization clock to the other cells.
    sync_lan_master BOOLEAN NOT NULL DEFAULT false,
    active          BOOLEAN NOT NULL DEFAULT true,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
-- A base station belongs to one system only.
CREATE UNIQUE INDEX dect_cells_mac_idx ON dect_cells (mac);
-- One DECT manager per system.
CREATE UNIQUE INDEX dect_cells_manager_idx ON dect_cells (phone_id) WHERE role = 'manager';
CREATE INDEX dect_cells_phone_idx ON dect_cells (phone_id);

-- Registration data of the DECT handset that uses a device (SIP account).
CREATE TYPE dect_registration AS ENUM ('register', 'deregister');

CREATE TABLE dect_handsets (
    device_id       UUID PRIMARY KEY REFERENCES devices (id) ON DELETE CASCADE,
    tenant_id       UUID NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    -- International Portable User Identity: 10 hexadecimal digits.
    ipui            TEXT NOT NULL CHECK (ipui ~ '^[0-9a-f]{10}$'),
    -- DECT access code (registration PIN), encrypted (ADR 0008).
    access_code_enc TEXT NOT NULL,
    registration    dect_registration NOT NULL DEFAULT 'register',
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
-- A physical handset has one IPUI.
CREATE UNIQUE INDEX dect_handsets_ipui_idx ON dect_handsets (tenant_id, ipui);
