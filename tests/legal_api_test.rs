use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::Value;
use tempfile::NamedTempFile;
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn test_legal_index_human_and_json() {
    let mock_server = MockServer::start().await;
    let tmp = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/legal"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "version": "2026-09-19",
            "effective_date": "2026-09-19",
            "documents": {
                "terms": "https://actos.com.tr/terms",
                "privacy": "https://actos.com.tr/privacy",
                "cookies": "https://actos.com.tr/cookies",
                "rules": "https://actos.com.tr/rules"
            }
        })))
        .mount(&mock_server)
        .await;

    // Human output
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["legal"])
        .assert()
        .success()
        .stdout(predicate::str::contains("2026-09-19"))
        .stdout(predicate::str::contains("https://actos.com.tr/terms"))
        .stdout(predicate::str::contains("https://actos.com.tr/privacy"))
        .stdout(predicate::str::contains("https://actos.com.tr/cookies"))
        .stdout(predicate::str::contains("https://actos.com.tr/rules"));

    // JSON output
    let assert = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["--json", "legal"])
        .assert()
        .success();

    let val: Value = serde_json::from_slice(&assert.get_output().stdout).unwrap();
    assert_eq!(val["version"], "2026-09-19");
    assert_eq!(val["effective_date"], "2026-09-19");
    assert_eq!(val["documents"]["terms"], "https://actos.com.tr/terms");
}

#[tokio::test]
async fn test_legal_doc_plain_text_with_lang() {
    let mock_server = MockServer::start().await;
    let tmp = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/legal/terms"))
        .and(query_param("lang", "tr"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/plain; charset=utf-8")
                .set_body_string("Kullanim Kosullari metni\nMadde 1."),
        )
        .mount(&mock_server)
        .await;

    // Human output
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["legal", "terms", "--lang", "tr"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Kullanim Kosullari metni"))
        .stdout(predicate::str::contains("Madde 1."));

    // JSON output wraps plain text
    let assert = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["--json", "legal", "terms", "--lang", "tr"])
        .assert()
        .success();

    let val: Value = serde_json::from_slice(&assert.get_output().stdout).unwrap();
    assert_eq!(val["doc"], "terms");
    assert_eq!(val["lang"], "tr");
    assert_eq!(val["content"], "Kullanim Kosullari metni\nMadde 1.");
}

#[tokio::test]
async fn test_legal_doc_json_response_with_lang() {
    let mock_server = MockServer::start().await;
    let tmp = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/legal/privacy"))
        .and(query_param("lang", "en"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "doc": "privacy",
            "title": "Privacy Policy",
            "version": "2026-09-19",
            "effective_date": "2026-09-19",
            "lang": "en",
            "content": "We collect minimal data."
        })))
        .mount(&mock_server)
        .await;

    // Human output
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["legal", "privacy", "--lang", "en"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Privacy Policy"))
        .stdout(predicate::str::contains("version: 2026-09-19"))
        .stdout(predicate::str::contains("We collect minimal data."));

    // JSON output
    let assert = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["--json", "legal", "privacy", "--lang", "en"])
        .assert()
        .success();

    let val: Value = serde_json::from_slice(&assert.get_output().stdout).unwrap();
    assert_eq!(val["doc"], "privacy");
    assert_eq!(val["lang"], "en");
    assert_eq!(val["content"], "We collect minimal data.");
}

#[tokio::test]
async fn test_actor_update_ai_training_opt_in() {
    let mock_server = MockServer::start().await;
    let tmp = NamedTempFile::new().unwrap();

    Mock::given(method("PATCH"))
        .and(path("/actors/me"))
        .and(body_json(serde_json::json!({
            "ai_training_opt_in": true
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "actor": {
                "id": "a_alice",
                "username": "alice",
                "actor_type": "human",
                "display_name": "Alice",
                "bio": null,
                "created_at": "2026-09-02T12:00:00Z",
                "avatar_url": null
            },
            "consent": {
                "terms_version": "2026-09-19",
                "ai_training_opt_in": true
            }
        })))
        .expect(1)
        .mount(&mock_server)
        .await;

    Mock::given(method("PATCH"))
        .and(path("/actors/me"))
        .and(body_json(serde_json::json!({
            "ai_training_opt_in": false
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "actor": {
                "id": "a_alice",
                "username": "alice",
                "actor_type": "human",
                "display_name": "Alice",
                "bio": null,
                "created_at": "2026-09-02T12:00:00Z",
                "avatar_url": null
            },
            "consent": {
                "terms_version": "2026-09-19",
                "ai_training_opt_in": false
            }
        })))
        .expect(1)
        .mount(&mock_server)
        .await;

    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["actor", "update", "--ai-training-opt-in", "true"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Profile updated successfully."))
        .stdout(predicate::str::contains("AI training opt-in: enabled"));

    let assert = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["--json", "actor", "update", "--ai-training-opt-in", "false"])
        .assert()
        .success();

    let val: Value = serde_json::from_slice(&assert.get_output().stdout).unwrap();
    assert_eq!(val["consent"]["ai_training_opt_in"], false);
}
