-- Set the owner login. Run through scripts/bootstrap-owner.sh, which feeds
-- these psql variables on stdin:
--   :'email'  lowercased owner email (validated by the script, no quotes)
--   :'from'   previous email to rename from, or '' for none
--   :'hash'   Better Auth scrypt hash from `api hash-password`
--
-- Idempotent. Every run sets the email and overwrites the password. The
-- script checks the rename preconditions before this file runs.

\set ON_ERROR_STOP on
BEGIN;

-- Optional rename. The script has already checked that :'from' exists and
-- :'email' does not, so this only moves the existing row.
UPDATE "user"
SET email = :'email', "updatedAt" = now()
WHERE :'from' <> '' AND email = :'from';

-- Upsert the owner as admin.
INSERT INTO "user" (id, name, email, "emailVerified", role, "createdAt", "updatedAt")
VALUES (gen_random_uuid()::text, 'Owner', :'email', true, 'admin', now(), now())
ON CONFLICT (email) DO UPDATE SET role = 'admin', "updatedAt" = now();

-- Create the credential account if missing.
INSERT INTO account (id, "accountId", "providerId", "userId", password, "createdAt", "updatedAt")
SELECT gen_random_uuid()::text, u.id, 'credential', u.id, :'hash', now(), now()
FROM "user" u
WHERE u.email = :'email'
  AND NOT EXISTS (
    SELECT 1 FROM account a WHERE a."userId" = u.id AND a."providerId" = 'credential'
  );

-- Always overwrite the password on the credential account.
UPDATE account a
SET password = :'hash', "updatedAt" = now()
FROM "user" u
WHERE a."userId" = u.id
  AND u.email = :'email'
  AND a."providerId" = 'credential';

COMMIT;
