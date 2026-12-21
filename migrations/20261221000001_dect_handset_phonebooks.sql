-- Phone book of a DECT handset (ADR 0062). The base reads it with LDAP and a
-- separate login for each handset, so each handset can have other contacts.

-- NULL: never used. FALSE: switched off again, the base gets the reset values.
ALTER TABLE phones ADD COLUMN dect_handset_phonebooks BOOLEAN;

ALTER TABLE dect_handsets
    -- Sections besides the global contacts. NULL: the sections of the base.
    ADD COLUMN phonebook_sections UUID[],
    -- Name of the phone book on the handset; empty: the default name.
    ADD COLUMN phonebook_name TEXT NOT NULL DEFAULT ''
        CHECK (char_length(phonebook_name) <= 20);
