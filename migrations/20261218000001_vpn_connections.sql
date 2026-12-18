-- WireGuard connections for SIP trunks (ADR 0056). The network service
-- (talkops-net) creates the tunnels. No trunk uses a connection yet.
CREATE TABLE vpn_connections (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id         UUID NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    name              TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 64),
    enabled           BOOLEAN NOT NULL DEFAULT true,
    -- Host and port of the customer gateway.
    endpoint          TEXT NOT NULL,
    peer_public_key   TEXT NOT NULL,
    -- Encrypted (ADR 0008).
    private_key_enc   TEXT NOT NULL,
    preshared_key_enc TEXT,
    local_address     TEXT NOT NULL,
    -- 1432 fits a customer line with PPPoE and an IPv4 outer path.
    mtu               INTEGER NOT NULL DEFAULT 1432 CHECK (mtu BETWEEN 576 AND 1500),
    keepalive         INTEGER NOT NULL DEFAULT 25 CHECK (keepalive BETWEEN 0 AND 65535),
    -- Networks that can start SIP or RTP traffic to TalkOps.
    provider_networks TEXT[] NOT NULL DEFAULT '{}',
    -- Server for the check of the Internet path; empty: no check.
    stun_server       TEXT NOT NULL DEFAULT '',
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX vpn_connections_name_idx ON vpn_connections (tenant_id, lower(name));
-- All tenants share the network of one host.
CREATE UNIQUE INDEX vpn_connections_local_address_idx ON vpn_connections (local_address);
