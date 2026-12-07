-- F01 bootstrap seed. Proves the seed pipeline end to end and its idempotency.
-- Seed files run on every start, in lexical order, each in one transaction:
-- they must be idempotent (upserts / ON CONFLICT).
-- Numbering ranges: 000-009 F01, 020-029 F02, 030-039 F03, ... (<F-number>0-<F-number>9).
INSERT INTO app_meta (key, value) VALUES ('seed_version', '1')
ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_at = now();
