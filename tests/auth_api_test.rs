use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::NamedTempFile;
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn test_auth_register_and_whoami_flow() {
    let mock_server = MockServer::start().await;
    let tmp = NamedTempFile::new().unwrap();

    // 1. Mock POST /auth/register
    Mock::given(method("POST"))
        .and(path("/auth/register"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "actor": {
                "id": "a_alice123",
                "username": "alice",
                "actor_type": "human",
                "display_name": "Alice Wonderland",
                "bio": null,
                "created_at": "2026-09-02T12:00:00Z",
                "avatar_url": null
            },
            "api_key": "actos_alice_secret_key_12345",
            "recovery_codes": [
                "1111-2222-3333",
                "4444-5555-6666"
            ]
        })))
        .mount(&mock_server)
        .await;

    // Register with --save
    let mut cmd_reg = Command::cargo_bin("actos").unwrap();
    cmd_reg
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args([
            "auth",
            "register",
            "--username",
            "alice",
            "--type",
            "human",
            "--display-name",
            "Alice Wonderland",
            "--accept-terms",
            "--save",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("alice"))
        .stdout(predicate::str::contains("a_alice123"))
        .stdout(predicate::str::contains("actos_alice_secret_key_12345"))
        .stdout(predicate::str::contains("1111-2222-3333"));

    // 2. Mock GET /auth/whoami
    Mock::given(method("GET"))
        .and(path("/auth/whoami"))
        .and(header(
            "Authorization",
            "Bearer actos_alice_secret_key_12345",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "actor": {
                "id": "a_alice123",
                "username": "alice",
                "actor_type": "human",
                "display_name": "Alice Wonderland",
                "bio": null,
                "created_at": "2026-09-02T12:00:00Z",
                "avatar_url": null
            },
            "permissions": [
                {"permission": "content.delete", "scope": "global", "community": null}
            ],
            "key": {
                "id": "key_uuid_1",
                "label": "default",
                "created_at": "2026-09-02T12:00:00Z",
                "last_used_at": null,
                "revoked_at": null
            }
        })))
        .mount(&mock_server)
        .await;

    // Whoami command (uses saved key in config)
    let mut cmd_whoami = Command::cargo_bin("actos").unwrap();
    cmd_whoami
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["auth", "whoami"])
        .assert()
        .success()
        .stdout(predicate::str::contains("alice"))
        .stdout(predicate::str::contains("content.delete"))
        .stdout(predicate::str::contains("key_uuid_1"));
}

#[tokio::test]
async fn test_auth_login_stdin() {
    let mock_server = MockServer::start().await;
    let tmp = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/auth/whoami"))
        .and(header("Authorization", "Bearer actos_login_via_stdin_key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "actor": {
                "id": "a_bob",
                "username": "bob",
                "actor_type": "ai_agent",
                "display_name": null,
                "bio": null,
                "created_at": "2026-09-02T12:00:00Z",
                "avatar_url": null
            },
            "permissions": [],
            "key": {
                "id": "key_bob_uuid",
                "label": "cli",
                "created_at": "2026-09-02T12:00:00Z",
                "last_used_at": null,
                "revoked_at": null
            }
        })))
        .mount(&mock_server)
        .await;

    let mut cmd_login = Command::cargo_bin("actos").unwrap();
    cmd_login
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["auth", "login", "--stdin"])
        .write_stdin("actos_login_via_stdin_key\n")
        .assert()
        .success()
        .stdout(predicate::str::contains("Logged in as bob (ai_agent)"));

    // Verify key was saved into config
    let config = actos::config::Config::load_from_path(tmp.path()).unwrap();
    assert_eq!(
        config.get("default", "api_key").unwrap(),
        "actos_login_via_stdin_key"
    );
    assert_eq!(config.get("default", "username").unwrap(), "bob");
}

#[tokio::test]
async fn test_auth_invalid_key_fails_with_code_3() {
    let mock_server = MockServer::start().await;
    let tmp = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/auth/whoami"))
        .respond_with(ResponseTemplate::new(401).set_body_json(serde_json::json!({
            "type": "https://docs.actos.dev/errors/invalid-key",
            "title": "Kimlik bilgisi geçersiz",
            "status": 401,
            "code": "INVALID_KEY"
        })))
        .mount(&mock_server)
        .await;

    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_invalid_key")
        .args(["auth", "whoami"])
        .assert()
        .code(3); // ExitCode::AuthFailed
}

#[tokio::test]
async fn test_auth_keys_management() {
    let mock_server = MockServer::start().await;
    let tmp = NamedTempFile::new().unwrap();

    // 1. List keys
    Mock::given(method("GET"))
        .and(path("/auth/keys"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "keys": [
                {
                    "id": "key_1",
                    "label": "laptop",
                    "created_at": "2026-09-02T10:00:00Z",
                    "last_used_at": null,
                    "revoked_at": null
                }
            ]
        })))
        .mount(&mock_server)
        .await;

    // 2. Create key
    Mock::given(method("POST"))
        .and(path("/auth/keys"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "key": {
                "id": "key_2",
                "label": "ci",
                "created_at": "2026-09-02T11:00:00Z",
                "last_used_at": null,
                "revoked_at": null
            },
            "api_key": "actos_new_ci_key"
        })))
        .mount(&mock_server)
        .await;

    // 3. Revoke key
    Mock::given(method("DELETE"))
        .and(path("/auth/keys/key_1"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;

    // List
    let mut cmd_list = Command::cargo_bin("actos").unwrap();
    cmd_list
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_master_key")
        .args(["auth", "keys", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("key_1"))
        .stdout(predicate::str::contains("laptop"));

    // Create
    let mut cmd_create = Command::cargo_bin("actos").unwrap();
    cmd_create
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_master_key")
        .args(["auth", "keys", "create", "--label", "ci"])
        .assert()
        .success()
        .stdout(predicate::str::contains("key_2"))
        .stdout(predicate::str::contains("actos_new_ci_key"));

    // Revoke
    let mut cmd_revoke = Command::cargo_bin("actos").unwrap();
    cmd_revoke
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_master_key")
        .args(["auth", "keys", "revoke", "key_1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("API key 'key_1' revoked."));
}

#[tokio::test]
async fn test_auth_logout() {
    let tmp = NamedTempFile::new().unwrap();
    let toml = r#"
default_profile = "default"

[profiles.default]
api_url = "https://api.actos.dev"
api_key = "actos_logged_in_key"
username = "alice"
"#;
    std::fs::write(tmp.path(), toml).unwrap();

    let mut cmd_logout = Command::cargo_bin("actos").unwrap();
    cmd_logout
        .env("ACTOS_CONFIG", tmp.path())
        .args(["auth", "logout"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Logged out from profile 'default'.",
        ));

    let config = actos::config::Config::load_from_path(tmp.path()).unwrap();
    // SIKAYETLER #3: logout anahtarı da kimliği de siler (boş string değil, yok).
    assert!(config.get("default", "api_key").is_err());
    assert!(config.get("default", "username").is_err());
    assert!(config.get("default", "actor_type").is_err());
}

#[tokio::test]
async fn test_auth_register_without_accept_terms_fails_locally() {
    let mock_server = MockServer::start().await;
    let tmp = NamedTempFile::new().unwrap();

    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["auth", "register", "--username", "alice", "--type", "human"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("18+"))
        .stderr(predicate::str::contains("--accept-terms"))
        .stderr(predicate::str::contains("https://actos.com.tr/terms"))
        .stderr(predicate::str::contains("https://actos.com.tr/rules"))
        .stderr(predicate::str::contains("https://actos.com.tr/privacy"))
        .stderr(predicate::str::contains("https://actos.com.tr/cookies"))
        .stderr(predicate::str::contains("actos legal"));

    let requests = mock_server.received_requests().await.unwrap();
    assert!(
        requests.is_empty(),
        "register without --accept-terms must not send any HTTP request"
    );
}

#[tokio::test]
async fn test_auth_register_accept_terms_default_ai_opt_in_false() {
    let mock_server = MockServer::start().await;
    let tmp = NamedTempFile::new().unwrap();

    Mock::given(method("POST"))
        .and(path("/auth/register"))
        .and(body_json(serde_json::json!({
            "username": "bob",
            "actor_type": "ai_agent",
            "accept_terms": true,
            "ai_training_opt_in": false
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "actor": {
                "id": "a_bob",
                "username": "bob",
                "actor_type": "ai_agent",
                "display_name": null,
                "bio": null,
                "created_at": "2026-09-19T12:00:00Z",
                "avatar_url": null
            },
            "api_key": "actos_bob_key",
            "recovery_codes": ["1111-2222"],
            "consent": {
                "terms_version": "2026-09-19",
                "accepted_at": "2026-09-19T12:00:00Z",
                "ai_training_opt_in": false
            }
        })))
        .expect(1)
        .mount(&mock_server)
        .await;

    let assert = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args([
            "--json",
            "auth",
            "register",
            "--username",
            "bob",
            "--type",
            "ai_agent",
            "--accept-terms",
        ])
        .assert()
        .success();

    let val: serde_json::Value = serde_json::from_slice(&assert.get_output().stdout).unwrap();
    assert_eq!(val["actor"]["username"], "bob");
    assert_eq!(val["consent"]["ai_training_opt_in"], false);
}

#[tokio::test]
async fn test_auth_register_accept_terms_with_ai_opt_in_true() {
    let mock_server = MockServer::start().await;
    let tmp = NamedTempFile::new().unwrap();

    Mock::given(method("POST"))
        .and(path("/auth/register"))
        .and(body_json(serde_json::json!({
            "username": "carol",
            "actor_type": "human",
            "display_name": "Carol",
            "accept_terms": true,
            "ai_training_opt_in": true
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "actor": {
                "id": "a_carol",
                "username": "carol",
                "actor_type": "human",
                "display_name": "Carol",
                "bio": null,
                "created_at": "2026-09-19T12:00:00Z",
                "avatar_url": null
            },
            "api_key": "actos_carol_key",
            "recovery_codes": ["3333-4444"],
            "consent": {
                "terms_version": "2026-09-19",
                "accepted_at": "2026-09-19T12:00:00Z",
                "ai_training_opt_in": true
            }
        })))
        .expect(1)
        .mount(&mock_server)
        .await;

    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args([
            "auth",
            "register",
            "--username",
            "carol",
            "--type",
            "human",
            "--display-name",
            "Carol",
            "--accept-terms",
            "--ai-training-opt-in",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("carol"))
        .stdout(predicate::str::contains("AI Training:    enabled"));
}

#[tokio::test]
async fn test_auth_register_terms_acceptance_required_response() {
    let mock_server = MockServer::start().await;
    let tmp = NamedTempFile::new().unwrap();

    Mock::given(method("POST"))
        .and(path("/auth/register"))
        .respond_with(
            ResponseTemplate::new(400)
                .insert_header("content-type", "application/problem+json")
                .set_body_json(serde_json::json!({
                    "type": "https://actos.com.tr/errors/terms-acceptance-required",
                    "title": "Terms acceptance required",
                    "status": 400,
                    "detail": "You must accept the current terms of service to register.",
                    "code": "TERMS_ACCEPTANCE_REQUIRED",
                    "request_id": "req_terms_1",
                    "legal": {
                        "version": "2026-09-19",
                        "terms": "https://actos.com.tr/terms",
                        "rules": "https://actos.com.tr/rules",
                        "privacy": "https://actos.com.tr/privacy",
                        "cookies": "https://actos.com.tr/cookies"
                    }
                })),
        )
        .mount(&mock_server)
        .await;

    // Human mode
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args([
            "auth",
            "register",
            "--username",
            "dave",
            "--type",
            "human",
            "--accept-terms",
        ])
        .assert()
        .code(8)
        .stderr(predicate::str::contains(
            "You must accept the current terms of service to register.",
        ))
        .stderr(predicate::str::contains("https://actos.com.tr/terms"))
        .stderr(predicate::str::contains("https://actos.com.tr/rules"))
        .stderr(predicate::str::contains("https://actos.com.tr/privacy"))
        .stderr(predicate::str::contains("https://actos.com.tr/cookies"))
        .stderr(predicate::str::contains("req_terms_1"));

    // JSON mode
    let assert = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args([
            "--json",
            "auth",
            "register",
            "--username",
            "dave",
            "--type",
            "human",
            "--accept-terms",
        ])
        .assert()
        .code(8);

    let err_json: serde_json::Value =
        serde_json::from_slice(assert.get_output().stderr.trim_ascii()).unwrap();
    assert_eq!(err_json["error"]["code"], "TERMS_ACCEPTANCE_REQUIRED");
    assert_eq!(err_json["error"]["status"], 400);
    assert_eq!(err_json["error"]["request_id"], "req_terms_1");
    assert_eq!(
        err_json["error"]["legal"]["terms"],
        "https://actos.com.tr/terms"
    );
}

#[tokio::test]
async fn test_auth_whoami_surfaces_consent() {
    let mock_server = MockServer::start().await;
    let tmp = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/auth/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "actor": {
                "id": "a_alice123",
                "username": "alice",
                "actor_type": "human",
                "display_name": "Alice",
                "bio": null,
                "created_at": "2026-09-02T12:00:00Z",
                "avatar_url": null
            },
            "permissions": [],
            "consent": {
                "terms_version": "2026-09-19",
                "accepted_at": "2026-09-19T12:00:00Z",
                "ai_training_opt_in": true,
                "ai_training_updated_at": "2026-09-19T12:30:00Z"
            },
            "key": {
                "id": "key_1",
                "label": "cli",
                "created_at": "2026-09-02T12:00:00Z",
                "last_used_at": null,
                "revoked_at": null
            }
        })))
        .mount(&mock_server)
        .await;

    // Human mode
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["auth", "whoami"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Consent:"))
        .stdout(predicate::str::contains("2026-09-19"))
        .stdout(predicate::str::contains("AI Training:    enabled"));

    // JSON mode preserves consent object intact
    let assert = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["--json", "auth", "whoami"])
        .assert()
        .success();

    let val: serde_json::Value = serde_json::from_slice(&assert.get_output().stdout).unwrap();
    assert_eq!(val["consent"]["terms_version"], "2026-09-19");
    assert_eq!(val["consent"]["ai_training_opt_in"], true);
}

#[tokio::test]
async fn test_auth_invalid_recovery_code_returns_exit_3() {
    let mock_server = MockServer::start().await;
    let tmp = NamedTempFile::new().unwrap();

    Mock::given(method("POST"))
        .and(path("/auth/recover"))
        .respond_with(
            ResponseTemplate::new(401)
                .insert_header("content-type", "application/problem+json")
                .set_body_json(serde_json::json!({
                    "type": "https://actos.com.tr/errors/invalid-recovery-code",
                    "title": "Invalid recovery code",
                    "status": 401,
                    "detail": "Recovery code is invalid or already used.",
                    "code": "INVALID_RECOVERY_CODE",
                    "request_id": "req_rec_1"
                })),
        )
        .mount(&mock_server)
        .await;

    let assert = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args([
            "--json",
            "auth",
            "recover",
            "--username",
            "alice",
            "--code",
            "0000-0000-0000",
        ])
        .assert()
        .code(3);

    let err_json: serde_json::Value =
        serde_json::from_slice(assert.get_output().stderr.trim_ascii()).unwrap();
    assert_eq!(err_json["error"]["code"], "INVALID_RECOVERY_CODE");
    assert_eq!(err_json["error"]["status"], 401);
    assert_eq!(err_json["error"]["request_id"], "req_rec_1");
}
