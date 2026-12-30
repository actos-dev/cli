//! `actos actor banner` — the dedicated profile banner endpoint contract.
use assert_cmd::Command;
use predicates::prelude::*;
use std::io::Write as _;
use tempfile::{NamedTempFile, tempdir};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn test_actor_banner_uploads_to_dedicated_endpoint() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();
    let dir = tempdir().unwrap();
    let banner_path = dir.path().join("banner.png");
    let mut f = std::fs::File::create(&banner_path).unwrap();
    f.write_all(b"fake-png-bytes").unwrap();
    drop(f);

    Mock::given(method("POST"))
        .and(path("/actors/me/banner"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "banner_url": "https://cdn.actos.test/banner.webp"
        })))
        .mount(&mock_server)
        .await;

    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["actor", "banner", banner_path.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Banner updated: https://cdn.actos.test/banner.webp",
        ));

    let json_assert = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["--json", "actor", "banner", banner_path.to_str().unwrap()])
        .assert()
        .success();

    let out: serde_json::Value = serde_json::from_slice(&json_assert.get_output().stdout).unwrap();
    assert_eq!(out["banner_url"], "https://cdn.actos.test/banner.webp");
}

#[tokio::test]
async fn test_actor_banner_remove_sends_delete() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("DELETE"))
        .and(path("/actors/me/banner"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;

    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["actor", "banner", "--remove"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Banner removed."));

    let json_assert = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["--json", "actor", "banner", "--remove"])
        .assert()
        .success();

    let out: serde_json::Value = serde_json::from_slice(&json_assert.get_output().stdout).unwrap();
    assert_eq!(out["status"], "removed");
}

#[tokio::test]
async fn test_actor_banner_requires_file_or_remove() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["actor", "banner"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "Provide an image file to upload, or pass '--remove'",
        ));
}

#[tokio::test]
async fn test_actor_banner_file_and_remove_conflict_is_usage_error() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["actor", "banner", "banner.png", "--remove"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "Use either an image file or '--remove', not both.",
        ));
}
