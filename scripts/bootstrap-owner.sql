-- Create or update the owner login. Run through scripts/bootstrap-owner.sh,
-- which feeds these psql variables on stdin:
--   :'email'  lowercased owner email (validated by the script, no quotes)
--   :'hash'   Better Auth scrypt hash from `api hash-password`
--   :'reset'  '1' to replace an existing credential password, else '0'
--
-- Idempotent. The user row is upserted as admin. A credential account is
-- created when missing, and its password is replaced only when reset = '1'.

\set ON_ERROR_STOP on
BEGIN;

INSERT INTO "user" (id, name, email, "emailVerified", role, "createdAt", "updatedAt")
VALUES (gen_random_uuid()::text, 'Owner', :'email', true, 'admin', now(), now())
ON CONFLICT (email) DO UPDATE SET role = 'admin', "updatedAt" = now();

INSERT INTO account (id, "accountId", "providerId", "userId", password, "createdAt", "updatedAt")
SELECT gen_random_uuid()::text, u.id, 'credential', u.id, :'hash', now(), now()
FROM "user" u
WHERE u.email = :'email'
  AND NOT EXISTS (
    SELECT 1 FROM account a WHERE a."userId" = u.id AND a."providerId" = 'credential'
  );

UPDATE account a
SET password = :'hash', "updatedAt" = now()
FROM "user" u
WHERE a."userId" = u.id
  AND u.email = :'email'
  AND a."providerId" = 'credential'
  AND :'reset' = '1';

COMMIT;
