# End-user auth

How people sign in, what their role means, and how admins are managed.
Service-to-service auth is in `docs/internal-auth.md`.

Better Auth runs in SvelteKit (`src/lib/server/auth.ts`). Its tables live in
Postgres: `user`, `session`, `account`, `verification`. The Rust API never
handles passwords or sessions. It trusts the identity SvelteKit forwards.

## Sign-in methods

- **Email and password** is the live path. Password policy: at least 10
  characters, auto sign-in after sign-up.
- **Magic link** is the recovery path. The login page offers it under the
  password form, in every build. It only sends to emails already in the
  `user` table. Sending needs `RESEND_API_KEY` and `EMAIL_FROM`. Resend's
  sandbox sender `onboarding@resend.dev` only delivers to the Resend account's
  own address, so the owner can use it before a domain is verified.
- **Throttle:** a `before` hook in `auth.ts` allows 5 failed password attempts
  per email in 15 minutes. Magic links are limited to 3 per email in 15
  minutes. Both counters are in memory, so a restart clears them.

## Passwords

- Better Auth hashes passwords with scrypt. The hash sits in the
  `account` row where `providerId = 'credential'`.
- No cleartext is stored anywhere. The generated password for new client
  users is shown once in the action result, then discarded.
- Admin tools that set passwords go through Better Auth's hasher, not a
  custom one. `api seed-owner` writes the same format from Rust, and tests
  cover that.

## Roles

`user.role` is `admin` or a regular user. Regular users are the clients.
This value is the only source of access. `OWNER_EMAIL` only affects email
wording.

- The login page reads the role from `getSession()` and routes admins to
  `/admin/dashboard` and everyone else to `/client`.
- `src/routes/admin/+layout.server.ts` rejects non-admins.
- Rust checks `AuthCtx.role` on admin-only endpoints.

## Admin management

Three ways, one role change each:

- **Bootstrap** — `api seed-owner` creates the owner in `OWNER_EMAIL` on an
  empty or new database. It reads the password from stdin, so it never lives
  in an env var. It does not run at container start. An existing
  password is never changed unless `--reset-password` is passed, and only
  `scripts/up.sh` passes it, for local development.
- **Production bootstrap** — `scripts/bootstrap-owner.sh <email>` writes the
  owner straight into the production database, with no shell in the API
  container. The password is typed on your machine. Only its scrypt hash
  goes to psql, on stdin. Run it through the Railway CLI, which injects the
  Postgres service variables:

      railway run --service Postgres -- ./scripts/bootstrap-owner.sh owner@example.com

  Every run is idempotent. It sets the email and overwrites the password. To
  rename an existing owner, pass `--from <old-email>`. The script refuses if
  the old email doesn't exist or the new one already does. The SQL is in
  `scripts/bootstrap-owner.sql`.

  Use the same email for `OWNER_EMAIL` on the Rust service. The team page
  decides who is owner by comparing against it, so a mismatch locks you out
  of `/admin/team`. Once the owner can sign in, add other people from there.
- **Team page** — `/admin/team`, backed by `/api/admins`. Only the owner
  (`OWNER_EMAIL`, enforced in Rust) can add or remove admins. Adding a new
  email creates a login with a generated password, shown once. Adding an
  existing account promotes it and leaves its password alone. No email is
  sent. Other admins are operators: full access except the team page.
  - The owner can't remove themselves.
  - You can't remove the last admin.
- **Change password** — `/admin/account`. Better Auth verifies the current
  password and applies the policy, and then other sessions are revoked.

Adding a client user follows a separate path, below.

## Client onboarding

1. An admin creates the company at `/admin/companies/new`.
2. On the company page, an admin uses **Create user with password**. The
   server generates a password, creates the user with Better Auth's internal
   adapter, and assigns `company_id` through the Rust endpoint
   `/api/users/:id/assign-company`.
3. The admin copies the password out of the page and passes it on by hand.
   Refreshing the page loses it.

Resetting a client's password goes through the same company page. The lookup
is scoped to that company, so an admin viewing one company can't reach users
of another.

## Sessions

Better Auth stores sessions in the `session` table with its default
lifetime. The hook `src/hooks.server.ts` resolves the session on every
request and writes `locals.user` and `locals.session`. Every `+page.server.ts`
passes `locals.user` to `callerFromLocals()`, which builds the identity sent
to Rust.

## Where the Rust side gets identity

From the signed headers. `internalFetch` in `src/lib/server/api-client.ts`
signs `userId | role | companyId | timestamp | nonce`, and the Rust
middleware verifies it. Details in `docs/internal-auth.md`.
