//! `api seed-admin` — create (and optionally re-password) the admin user(s).
//!
//! Replaces `scripts/seed-admin.ts`. Auth itself stays in SvelteKit (Better
//! Auth), so the hash written here must be verifiable by Better Auth's
//! `verifyPassword`. Its scheme (better-auth 1.4, `crypto/password.mjs`):
//!
//! - password is NFKC-normalized, then `scrypt(N=16384, r=16, p=1, dkLen=64)`
//! - the scrypt *salt* is the UTF-8 bytes of the salt **hex string**
//!   (Better Auth passes the string, not the raw bytes)
//! - stored as `<salt_hex>:<key_hex>`, with a 16-byte random salt
//!
//! If you change any of this, re-check with Better Auth's sign-in endpoint.

use anyhow::{bail, Context, Result};
use rand::RngCore;
use scrypt::{scrypt, Params};
use sqlx::PgPool;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

/// Better Auth's `emailAndPassword.minPasswordLength` in `src/lib/server/auth.ts`.
pub const MIN_PASSWORD_CHARS: usize = 10;

const LOG_N: u8 = 14; // N = 2^14 = 16384
const R: u32 = 16;
const P: u32 = 1;
const DK_LEN: usize = 64;

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

fn derive_key(password: &str, salt_hex: &str) -> [u8; DK_LEN] {
    let normalized: String = password.nfkc().collect();
    // Params are constant and valid, so this cannot fail at runtime.
    let params = Params::new(LOG_N, R, P, DK_LEN).expect("valid scrypt params");
    let mut out = [0u8; DK_LEN];
    scrypt(
        normalized.as_bytes(),
        salt_hex.as_bytes(),
        &params,
        &mut out,
    )
    .expect("scrypt output length is fixed");
    out
}

/// Hash in Better Auth's `<salt_hex>:<key_hex>` format.
pub fn hash_password(password: &str) -> String {
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    let salt_hex = to_hex(&salt);
    let key = derive_key(password, &salt_hex);
    format!("{salt_hex}:{}", to_hex(&key))
}

/// Mirror of Better Auth's `verifyPassword`. Used by tests; login itself is
/// done by Better Auth in Node.
pub fn verify_password(hash: &str, password: &str) -> bool {
    let Some((salt_hex, key_hex)) = hash.split_once(':') else {
        return false;
    };
    let Some(expected) = from_hex(key_hex) else {
        return false;
    };
    derive_key(password, salt_hex).as_slice() == expected.as_slice()
}

pub struct SeedOptions {
    pub emails: Vec<String>,
    /// `None` = create the user row only (no credential account).
    pub password: Option<String>,
    /// Update the password of an existing credential account. Off by
    /// default so a bootstrap run never silently changes a live password.
    pub reset_password: bool,
}

/// Parse `ADMIN_EMAILS` (or legacy `ADMIN_EMAIL`), comma-separated.
pub fn emails_from_env(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or_default()
        .split(',')
        .map(|e| e.trim().to_string())
        .filter(|e| !e.is_empty())
        .collect()
}

pub async fn run(pool: &PgPool, opts: &SeedOptions) -> Result<()> {
    if opts.emails.is_empty() {
        tracing::warn!("ADMIN_EMAILS / ADMIN_EMAIL not set; nothing to seed");
        return Ok(());
    }
    if let Some(pw) = &opts.password {
        if pw.chars().count() < MIN_PASSWORD_CHARS {
            bail!("ADMIN_INITIAL_PASSWORD must be at least {MIN_PASSWORD_CHARS} characters");
        }
    } else {
        tracing::warn!(
            "ADMIN_INITIAL_PASSWORD not set: users get no credential account and cannot log in with a password"
        );
    }

    for email in &opts.emails {
        // Runtime queries (not `query!`) so this adds nothing to the .sqlx cache.
        let user_id: String = sqlx::query_scalar(
            r#"INSERT INTO "user" (id, name, email, "emailVerified", role, "createdAt", "updatedAt")
               VALUES ($1, 'Admin', $2, true, 'admin', now(), now())
               ON CONFLICT (email) DO UPDATE SET role = 'admin', "updatedAt" = now()
               RETURNING id"#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(email)
        .fetch_one(pool)
        .await
        .with_context(|| format!("upserting admin user {email}"))?;

        if let Some(pw) = &opts.password {
            let hashed = hash_password(pw);
            let credential_id: Option<String> = sqlx::query_scalar(
                r#"SELECT id FROM "account" WHERE "userId" = $1 AND "providerId" = 'credential'"#,
            )
            .bind(&user_id)
            .fetch_optional(pool)
            .await?;

            match (credential_id, opts.reset_password) {
                (None, _) => {
                    sqlx::query(
                        r#"INSERT INTO "account" (id, "accountId", "providerId", "userId", password, "createdAt", "updatedAt")
                           VALUES ($1, $2, 'credential', $2, $3, now(), now())"#,
                    )
                    .bind(Uuid::new_v4().to_string())
                    .bind(&user_id)
                    .bind(&hashed)
                    .execute(pool)
                    .await?;
                    tracing::info!(%email, "credential account created");
                }
                (Some(id), true) => {
                    sqlx::query(
                        r#"UPDATE "account" SET password = $1, "updatedAt" = now() WHERE id = $2"#,
                    )
                    .bind(&hashed)
                    .bind(&id)
                    .execute(pool)
                    .await?;
                    tracing::info!(%email, "credential password reset");
                }
                (Some(_), false) => {
                    tracing::info!(%email, "credential account exists; password unchanged (pass --reset-password to change)");
                }
            }
        }
        tracing::info!(%email, "admin seeded");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_has_better_auth_shape() {
        let h = hash_password("correct horse battery");
        let (salt, key) = h.split_once(':').expect("salt:key");
        assert_eq!(salt.len(), 32, "16 salt bytes as hex");
        assert_eq!(key.len(), 128, "64 key bytes as hex");
        assert!(from_hex(salt).is_some() && from_hex(key).is_some());
    }

    #[test]
    fn verify_round_trip() {
        let h = hash_password("correct horse battery");
        assert!(verify_password(&h, "correct horse battery"));
        assert!(!verify_password(&h, "wrong horse battery"));
    }

    #[test]
    fn salts_differ_per_hash() {
        assert_ne!(
            hash_password("same password"),
            hash_password("same password")
        );
    }

    #[test]
    fn nfkc_normalization_matches_better_auth() {
        // U+FB01 "ﬁ" NFKC-normalizes to "fi"; Better Auth hashes the normalized form.
        let h = hash_password("\u{FB01}nely-tuned pass");
        assert!(verify_password(&h, "finely-tuned pass"));
    }

    #[test]
    fn emails_parse_and_trim() {
        assert_eq!(
            emails_from_env(Some(" a@x.com, ,b@x.com ")),
            vec!["a@x.com".to_string(), "b@x.com".to_string()]
        );
        assert!(emails_from_env(None).is_empty());
    }
}
