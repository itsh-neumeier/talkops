-- Door station calls with direct media (ADR 0053): FreeSWITCH relays only
-- the signaling; the station and the indoor stations exchange RTP directly.
ALTER TABLE door_stations ADD COLUMN direct_media BOOLEAN NOT NULL DEFAULT false;
