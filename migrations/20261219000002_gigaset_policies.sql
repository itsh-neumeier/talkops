-- Desired policy is sealed because vendor parameters can contain credentials.
CREATE TABLE gigaset_policies (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES tenants ON DELETE CASCADE,
    phone_id UUID REFERENCES phones ON DELETE CASCADE,
    revision BIGINT NOT NULL CHECK (revision > 0),
    policy_enc TEXT NOT NULL,
    downloaded JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE NULLS NOT DISTINCT (tenant_id, phone_id)
);
CREATE TABLE gigaset_assets (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES tenants ON DELETE CASCADE,
    phone_id UUID NOT NULL REFERENCES phones ON DELETE CASCADE,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('firmware', 'certificate', 'private_key')),
    model TEXT NOT NULL DEFAULT '',
    version TEXT NOT NULL DEFAULT '',
    size BIGINT NOT NULL CHECK (size > 0 AND size <= 67108864),
    sha256 TEXT NOT NULL,
    content_enc TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX gigaset_assets_system ON gigaset_assets(tenant_id, phone_id);
