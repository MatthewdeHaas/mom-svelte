# Internal auth: SvelteKit ↔ Rust

The Rust service is on a private network, and browsers never reach it. We
still sign every request and bind it to a timestamp. If the SvelteKit image
leaked, or an egress rule regressed, the Rust side would still refuse
unsigned traffic.

## Protocol

Six headers, all required:

| Header | Value |
|---|---|
| `X-Internal-User` | Better Auth user id (opaque string) |
| `X-Internal-Role` | `admin` or `client`, lowercase |
| `X-Internal-Company` | UUID, or an empty string when the caller is unscoped |
| `X-Internal-Timestamp` | Unix seconds, as a decimal string |
| `X-Internal-Nonce` | At least 16 random bytes, hex-encoded (32+ characters) |
| `X-Internal-Auth` | `hex(HMAC-SHA256(secret, payload))` |

The signed payload is the pipe-delimited string:

```
<user_id>|<role>|<company_id_or_empty>|<timestamp>|<nonce>
```

No trailing newline. The signer (`src/lib/server/api-client.ts`) and the
verifier (`admin-operations-rust/crates/api/src/auth.rs`) must change
together. A change to field order, delimiter or encoding breaks every request.

`X-Request-Id` is forwarded but not signed. It's a log-correlation aid, and
a proxy that rewrites it shouldn't invalidate a request.

## Verification (Rust)

1. All six headers present and ASCII.
2. `|timestamp - now| ≤ 60 s`.
3. Nonce at least 32 characters.
4. HMAC matches, compared in constant time.
5. Nonce not seen in the last 60 seconds.

Any failure returns `401` with no body. The reason is logged at `warn`.

### Why both a timestamp window and a nonce cache

The timestamp alone leaves a 60-second window in which a captured request
can be replayed. The nonce cache closes that window. The first use succeeds,
and any reuse within 60 seconds is rejected. Both TTLs are 60 seconds, so a
nonce's signature never outlives the cache entry that guards it.

The HMAC is checked before the nonce cache. If nonces were recorded first, an
attacker could fill the cache with junk and make legitimate requests fail.
Only a correctly signed request reaches the cache.

The cache is in memory and per process. See `docs/architecture.md` §11 before
running more than one Rust replica.

## Secrets

- `INTERNAL_AUTH_SECRET` is at least 32 bytes. Generate it with
  `openssl rand -hex 32`.
- Both services must hold the same value. Production values are set per
  service in Railway. Locally, both read `.env`.
- Rotate it on both services in the same rollout. Requests signed with the
  old value fail with 401 until both sides have the new one. That window is
  a few seconds, and users see an error they can retry.

## Tests

The Rust verifier's unit tests in `auth.rs` cover a valid request, a
tampered payload, an old timestamp, a replayed nonce, a malformed UUID and a
missing header. Run them with `cargo test -p api auth`.
