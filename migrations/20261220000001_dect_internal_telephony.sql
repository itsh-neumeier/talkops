-- Role "All in one + internal telephony" of a Gigaset base (ADR 0060). The
-- base then has separate SIP accounts (trunk_0000 to trunk_0007) instead of
-- one account in the data of each handset.
ALTER TABLE phones ADD COLUMN dect_internal_telephony BOOLEAN NOT NULL DEFAULT false;
