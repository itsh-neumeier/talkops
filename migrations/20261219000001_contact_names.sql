-- Keep the original label in name. Automatic name detection is a heuristic;
-- operators can correct first_name and last_name in the phone book.
ALTER TABLE contacts
    ADD COLUMN first_name TEXT NOT NULL DEFAULT '',
    ADD COLUMN last_name TEXT NOT NULL DEFAULT '';

WITH normalized AS (
    SELECT id, trim(regexp_replace(name, '[[:space:]]+', ' ', 'g')) AS label
    FROM contacts
)
UPDATE contacts AS c
SET first_name = CASE
        WHEN position(',' IN n.label) > 0
            THEN trim(substring(n.label FROM position(',' IN n.label) + 1))
        WHEN position(' ' IN n.label) > 0 THEN split_part(n.label, ' ', 1)
        ELSE '' END,
    last_name = CASE
        WHEN position(',' IN n.label) > 0 THEN trim(split_part(n.label, ',', 1))
        WHEN position(' ' IN n.label) > 0
            THEN substring(n.label FROM position(' ' IN n.label) + 1)
        ELSE n.label END
FROM normalized AS n
WHERE c.id = n.id;
