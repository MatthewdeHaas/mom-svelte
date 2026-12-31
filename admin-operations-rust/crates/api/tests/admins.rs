//! Integration tests for `/api/admins` (admin management).
//!
//! Each test gets a fresh database via `#[sqlx::test]`.

mod common;

use common::{signed_headers, spawn_server, TestServer, TEST_OWNER as OWNER};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use sqlx::PgPool;

async fn call(
    server: &TestServer,
    caller: &str,
    role: &str,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> reqwest::Response {
    let mut req = Client::new().request(method, format!("{}{}", server.base_url, path));
    for (k, v) in signed_headers(caller, role, "") {
        req = req.header(k, v);
    }
    if let Some(b) = body {
        req = req.json(&b);
    }
    req.send().await.expect("request")
}

async fn insert_user(pool: &PgPool, email: &str, role: &str) -> String {
    let id = format!("t-{}", uuid::Uuid::new_v4());
    sqlx::query(
        r#"INSERT INTO "user" (id, name, email, "emailVerified", role, "createdAt", "updatedAt")
           VALUES ($1, 'Test', $2, true, $3, now(), now())"#,
    )
    .bind(&id)
    .bind(email)
    .bind(role)
    .execute(pool)
    .await
    .expect("insert user");
    id
}

async fn role_of(pool: &PgPool, id: &str) -> String {
    sqlx::query_scalar(r#"SELECT role FROM "user" WHERE id = $1"#)
        .bind(id)
        .fetch_one(pool)
        .await
        .expect("role")
}

#[sqlx::test(migrations = "../../migrations")]
async fn list_is_forbidden_for_clients(pool: PgPool) {
    let me = insert_user(&pool, "client@test.local", "user").await;
    let server = spawn_server(pool).await;
    let res = call(&server, &me, "client", Method::GET, "/api/admins", None).await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = "../../migrations")]
async fn list_returns_only_admins(pool: PgPool) {
    let me = insert_user(&pool, OWNER, "admin").await;
    insert_user(&pool, "not-admin@test.local", "user").await;
    let server = spawn_server(pool).await;
    let res = call(&server, &me, "admin", Method::GET, "/api/admins", None).await;
    assert_eq!(res.status(), StatusCode::OK);
    let rows: Vec<Value> = res.json().await.unwrap();
    let emails: Vec<&str> = rows.iter().map(|r| r["email"].as_str().unwrap()).collect();
    assert_eq!(emails, vec![OWNER]);
}

#[sqlx::test(migrations = "../../migrations")]
async fn grant_creates_a_new_admin_row(pool: PgPool) {
    let me = insert_user(&pool, OWNER, "admin").await;
    let server = spawn_server(pool.clone()).await;
    let res = call(
        &server,
        &me,
        "admin",
        Method::POST,
        "/api/admins",
        Some(json!({ "email": "  NewAdmin@Test.Local " })),
    )
    .await;
    assert_eq!(res.status(), StatusCode::CREATED);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["email"], "newadmin@test.local");
    assert_eq!(body["created"], true);
    let id = body["id"].as_str().unwrap().to_string();
    assert_eq!(role_of(&pool, &id).await, "admin");
}

#[sqlx::test(migrations = "../../migrations")]
async fn grant_promotes_an_existing_user_in_place(pool: PgPool) {
    let me = insert_user(&pool, OWNER, "admin").await;
    let existing = insert_user(&pool, "promote@test.local", "user").await;
    let server = spawn_server(pool.clone()).await;
    let res = call(
        &server,
        &me,
        "admin",
        Method::POST,
        "/api/admins",
        Some(json!({ "email": "promote@test.local" })),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["created"], false);
    assert_eq!(body["id"], existing.as_str());
    assert_eq!(role_of(&pool, &existing).await, "admin");
}

#[sqlx::test(migrations = "../../migrations")]
async fn grant_rejects_a_malformed_email(pool: PgPool) {
    let me = insert_user(&pool, OWNER, "admin").await;
    let server = spawn_server(pool).await;
    for bad in ["", "no-at-sign", "@nolocal.com", "a@nodot", "a@.x.com"] {
        let res = call(
            &server,
            &me,
            "admin",
            Method::POST,
            "/api/admins",
            Some(json!({ "email": bad })),
        )
        .await;
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "email {bad:?}");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn revoke_refuses_self(pool: PgPool) {
    let me = insert_user(&pool, OWNER, "admin").await;
    insert_user(&pool, "other@test.local", "admin").await;
    let server = spawn_server(pool.clone()).await;
    let res = call(
        &server,
        &me,
        "admin",
        Method::DELETE,
        &format!("/api/admins/{me}"),
        None,
    )
    .await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(role_of(&pool, &me).await, "admin");
}

#[sqlx::test(migrations = "../../migrations")]
async fn revoke_demotes_another_admin(pool: PgPool) {
    let me = insert_user(&pool, OWNER, "admin").await;
    let other = insert_user(&pool, "other@test.local", "admin").await;
    let server = spawn_server(pool.clone()).await;
    let res = call(
        &server,
        &me,
        "admin",
        Method::DELETE,
        &format!("/api/admins/{other}"),
        None,
    )
    .await;
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(role_of(&pool, &other).await, "user");
}

#[sqlx::test(migrations = "../../migrations")]
async fn revoke_refuses_when_only_one_admin_would_remain(pool: PgPool) {
    // Only `me` is an admin, so any other id is "not an admin" (404) and
    // the last-admin guard must fire first (409).
    let me = insert_user(&pool, OWNER, "admin").await;
    let ghost = insert_user(&pool, "ghost@test.local", "user").await;
    let server = spawn_server(pool).await;
    let res = call(
        &server,
        &me,
        "admin",
        Method::DELETE,
        &format!("/api/admins/{ghost}"),
        None,
    )
    .await;
    assert_eq!(res.status(), StatusCode::CONFLICT);
}

#[sqlx::test(migrations = "../../migrations")]
async fn operator_admin_cannot_grant_or_revoke(pool: PgPool) {
    let operator = insert_user(&pool, "operator@test.local", "admin").await;
    let other = insert_user(&pool, "other@test.local", "admin").await;
    let server = spawn_server(pool.clone()).await;

    let grant = call(
        &server,
        &operator,
        "admin",
        Method::POST,
        "/api/admins",
        Some(json!({ "email": "new@test.local" })),
    )
    .await;
    assert_eq!(grant.status(), StatusCode::FORBIDDEN);

    let revoke = call(
        &server,
        &operator,
        "admin",
        Method::DELETE,
        &format!("/api/admins/{other}"),
        None,
    )
    .await;
    assert_eq!(revoke.status(), StatusCode::FORBIDDEN);
    assert_eq!(role_of(&pool, &other).await, "admin");
}

#[sqlx::test(migrations = "../../migrations")]
async fn me_reports_owner_status(pool: PgPool) {
    let owner = insert_user(&pool, OWNER, "admin").await;
    let operator = insert_user(&pool, "operator@test.local", "admin").await;
    let server = spawn_server(pool).await;

    let res = call(
        &server,
        &owner,
        "admin",
        Method::GET,
        "/api/admins/me",
        None,
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["is_owner"], true);

    let res = call(
        &server,
        &operator,
        "admin",
        Method::GET,
        "/api/admins/me",
        None,
    )
    .await;
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["is_owner"], false);
}
