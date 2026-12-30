use assert_cmd::Command;
use predicates::prelude::*;
use std::io::Write;
use tempfile::NamedTempFile;
use wiremock::matchers::{header_exists, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn test_post_create_literal_file_stdin() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("POST"))
        .and(path("/posts"))
        .and(header_exists("Idempotency-Key"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "id": "c_post123",
            "content_type": "post",
            "author": {
                "id": "a_user1",
                "username": "alice",
                "actor_type": "human",
                "display_name": null,
                "bio": null,
                "created_at": "2026-09-02T12:00:00Z",
            },
            "author_deleted": false,
            "title": "Başlık",
            "body": "Gövde metni",
            "body_format": "markdown",
            "tags": ["rust", "cli"],
            "score": 0,
            "upvotes": 0,
            "downvotes": 0,
            "comment_count": 0,
            "created_at": "2026-09-02T12:00:00Z",
            "edited_at": null,
            "deleted": false, "is_cross_post": false, "cross_post": null
        })))
        .mount(&mock_server)
        .await;

    // 1. Literal body
    let mut cmd_lit = Command::cargo_bin("actos").unwrap();
    cmd_lit
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "post",
            "create",
            "--title",
            "Başlık",
            "--body",
            "Gövde metni",
            "--tag",
            "rust",
            "--tag",
            "cli",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("c_post123"));

    // 2. Body from file @file.md
    let mut file_tmp = NamedTempFile::new().unwrap();
    write!(file_tmp, "File content markdown").unwrap();
    let file_arg = format!("@{}", file_tmp.path().display());

    let mut cmd_file = Command::cargo_bin("actos").unwrap();
    cmd_file
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "post",
            "create",
            "--title",
            "Dosyadan Başlık",
            "--body",
            &file_arg,
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("c_post123"));

    // 3. Body from stdin (-)
    let mut cmd_stdin = Command::cargo_bin("actos").unwrap();
    cmd_stdin
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["post", "create", "--title", "Stdin Başlık", "--body", "-"])
        .write_stdin("Stdin content\n")
        .assert()
        .success()
        .stdout(predicate::str::contains("c_post123"));
}

#[tokio::test]
async fn test_post_view_200_and_url_parsing() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/posts/c_abc123"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "c_abc123",
            "content_type": "post",
            "author": {
                "id": "a_user1",
                "username": "alice",
                "actor_type": "human",
                "display_name": "Alice",
                "bio": null,
                "created_at": "2026-09-02T12:00:00Z",
            },
            "author_deleted": false,
            "title": "Harika Bir Gönderi",
            "body": "Gönderi içeriği burada yer alıyor.",
            "body_format": "markdown",
            "tags": ["rust"],
            "score": 5,
            "upvotes": 5,
            "downvotes": 0,
            "comment_count": 0,
            "impression_count": 42,
            "open_count": 11,
            "created_at": "2026-09-02T12:00:00Z",
            "edited_at": null,
            "attachments": [
                {
                    "id": "f_img1",
                    "url": "https://cdn.actos.test/f_img1.webp",
                    "thumbnail_url": "https://cdn.actos.test/f_img1_thumb.webp",
                    "mime_type": "image/webp",
                    "byte_size": 1234,
                    "width": 640,
                    "height": 480,
                    "checksum_sha256": "def456",
                    "created_at": "2026-09-02T12:00:00Z"
                }
            ],
            "deleted": false, "is_cross_post": false, "cross_post": null
        })))
        .mount(&mock_server)
        .await;

    // URL olarak ID geçilmesi testi
    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["post", "view", "https://actos.com.tr/posts/c_abc123"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Harika Bir Gönderi"))
        .stdout(predicate::str::contains("Alice"))
        .stdout(predicate::str::contains("Score:   5"))
        .stdout(predicate::str::contains("Opens: 11"))
        .stdout(predicate::str::contains("Impressions: 42"))
        .stdout(predicate::str::contains(
            "https://cdn.actos.test/f_img1.webp",
        ));

    // JSON mode preserves open_count, impression_count, and attachments
    let assert = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["--json", "post", "view", "c_abc123"])
        .assert()
        .success();

    let val: serde_json::Value = serde_json::from_slice(&assert.get_output().stdout).unwrap();
    assert_eq!(val["open_count"], 11);
    assert_eq!(val["impression_count"], 42);
    assert_eq!(
        val["attachments"][0]["url"],
        "https://cdn.actos.test/f_img1.webp"
    );

    // Outgoing requests identify as actos-cli via User-Agent suffix
    let requests = mock_server.received_requests().await.unwrap();
    let ua = requests[0]
        .headers
        .get("user-agent")
        .expect("User-Agent header must be present")
        .to_str()
        .unwrap();
    assert!(
        ua.contains("actos-cli/"),
        "expected User-Agent to identify CLI, got: {ua}"
    );
}

#[tokio::test]
async fn test_post_view_404_vs_410_exit_codes() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    // 404 Not Found
    Mock::given(method("GET"))
        .and(path("/posts/c_nonexistent"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "type": "https://docs.actos.dev/errors/not-found",
            "title": "Kayıt yok",
            "status": 404,
            "code": "NOT_FOUND"
        })))
        .mount(&mock_server)
        .await;

    // 410 Gone (silinmiş içerik)
    Mock::given(method("GET"))
        .and(path("/posts/c_deleted"))
        .respond_with(ResponseTemplate::new(410).set_body_json(serde_json::json!({
            "type": "https://docs.actos.dev/errors/gone",
            "title": "İçerik silinmiş",
            "status": 410,
            "code": "GONE"
        })))
        .mount(&mock_server)
        .await;

    // 404 -> exit code 5
    let mut cmd_404 = Command::cargo_bin("actos").unwrap();
    cmd_404
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["post", "view", "c_nonexistent"])
        .assert()
        .code(5);

    // 410 -> exit code 6
    let mut cmd_410 = Command::cargo_bin("actos").unwrap();
    cmd_410
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["post", "view", "c_deleted"])
        .assert()
        .code(6);
}

#[tokio::test]
async fn test_post_edit() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("PATCH"))
        .and(path("/posts/c_edit123"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "c_edit123",
            "content_type": "post",
            "author": {
                "id": "a_user1",
                "username": "alice",
                "actor_type": "human",
                "display_name": null,
                "bio": null,
                "created_at": "2026-09-02T12:00:00Z",
            },
            "author_deleted": false,
            "title": "Güncellenmiş Başlık",
            "body": "Yeni içerik",
            "body_format": "markdown",
            "tags": [],
            "score": 0,
            "upvotes": 0,
            "downvotes": 0,
            "comment_count": 0,
            "created_at": "2026-09-02T12:00:00Z",
            "edited_at": "2026-09-02T13:00:00Z",
            "deleted": false, "is_cross_post": false, "cross_post": null
        })))
        .mount(&mock_server)
        .await;

    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "post",
            "edit",
            "c_edit123",
            "--title",
            "Güncellenmiş Başlık",
            "--body",
            "Yeni içerik",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Post 'c_edit123' updated successfully.",
        ));
}

#[tokio::test]
async fn test_post_delete_confirmation() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("DELETE"))
        .and(path("/posts/c_del123"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;

    // 1. --yes olmadan silme işlemi: Exit code 2 (USAGE)
    let mut cmd_no_yes = Command::cargo_bin("actos").unwrap();
    cmd_no_yes
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["post", "delete", "c_del123"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("Pass '--yes' to confirm"));

    // 2. --yes ile silme işlemi: Exit code 0 (Başarı)
    let mut cmd_yes = Command::cargo_bin("actos").unwrap();
    cmd_yes
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["post", "delete", "c_del123", "--yes"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Post 'c_del123' deleted."));
}

#[tokio::test]
async fn test_post_list_pagination() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/actors/alice/posts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "posts": [
                {
                    "id": "c_1",
                    "content_type": "post",
                    "author": {
                        "id": "a_1",
                        "username": "alice",
                        "actor_type": "human",
                        "display_name": null,
                        "bio": null,
                        "created_at": "2026-09-02T12:00:00Z",
                    },
                    "author_deleted": false,
                    "title": "Post 1",
                    "body": "Body 1",
                    "body_format": "markdown",
                    "tags": ["tech"],
                    "score": 10,
                    "upvotes": 10,
                    "downvotes": 0,
                    "comment_count": 2,
                    "created_at": "2026-09-02T12:00:00Z",
                    "edited_at": null,
                    "deleted": false, "is_cross_post": false, "cross_post": null
                }
            ],
            "next_cursor": null
        })))
        .mount(&mock_server)
        .await;

    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["post", "list", "--actor", "alice"])
        .assert()
        .success()
        .stdout(predicate::str::contains("c_1"))
        .stdout(predicate::str::contains("Post 1"))
        .stdout(predicate::str::contains("alice"));
}

#[tokio::test]
async fn test_post_create_with_attach_is_one_multipart_request() {
    use std::io::Write as _;
    use wiremock::matchers::header_regex;

    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    // The image must travel in the same POST /posts request as the post
    // (multipart/form-data) — there is no standalone /uploads call any more.
    Mock::given(method("POST"))
        .and(path("/posts"))
        .and(header_regex("content-type", "multipart/form-data"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "id": "c_post_with_attach",
            "content_type": "post",
            "author": {
                "id": "a_u1",
                "username": "alice",
                "actor_type": "human",
                "display_name": null,
                "bio": null,
                "created_at": "2026-09-02T12:00:00Z",
                "avatar_url": null
            },
            "author_deleted": false,
            "community": null,
            "title": "Ekli Post",
            "body": "Gorsel eklendi",
            "body_format": "markdown",
            "body_html": null,
            "tags": [],
            "score": 0,
            "upvotes": 0,
            "downvotes": 0,
            "comment_count": 0,
            "created_at": "2026-09-02T12:00:00Z",
            "edited_at": null,
            "attachments": null,
            "deleted": false,
            "is_cross_post": false,
            "cross_post": null
        })))
        .mount(&mock_server)
        .await;

    let mut tmp_img = tempfile::Builder::new().suffix(".webp").tempfile().unwrap();
    tmp_img.write_all(b"fake webp data").unwrap();

    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "post",
            "create",
            "--title",
            "Ekli Post",
            "--body",
            "Gorsel eklendi",
            "--attach",
            tmp_img.path().to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("c_post_with_attach"));
}

#[tokio::test]
async fn test_post_edit_tags_clear_and_omit() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("PATCH"))
        .and(path("/posts/c_tags1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "c_tags1",
            "content_type": "post",
            "author": {
                "id": "a_user1",
                "username": "alice",
                "actor_type": "human",
                "display_name": null,
                "bio": null,
                "created_at": "2026-09-02T12:00:00Z",
            },
            "author_deleted": false,
            "title": "Başlık",
            "body": "İçerik",
            "body_format": "markdown",
            "tags": ["rust", "cli", "agents"],
            "score": 0,
            "upvotes": 0,
            "downvotes": 0,
            "comment_count": 0,
            "created_at": "2026-09-02T12:00:00Z",
            "edited_at": "2026-09-02T13:00:00Z",
            "deleted": false,
            "is_cross_post": false,
            "cross_post": null
        })))
        .mount(&mock_server)
        .await;

    // 1. Replace tags with repeatable + comma/space-split --tag
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "post", "edit", "c_tags1", "--tag", "rust,cli", "--tag", "agents",
        ])
        .assert()
        .success();

    // 2. Clear tags with --clear-tags -> sends "tags": []
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["post", "edit", "c_tags1", "--clear-tags"])
        .assert()
        .success();

    // 3. Omit both -> "tags" key must be absent from PATCH payload
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["post", "edit", "c_tags1", "--title", "Only title"])
        .assert()
        .success();

    // 4. Passing both --tag and --clear-tags fails locally with exit 2
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["post", "edit", "c_tags1", "--tag", "rust", "--clear-tags"])
        .assert()
        .failure()
        .code(2);

    let requests = mock_server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);

    let req1: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(
        req1,
        serde_json::json!({ "tags": ["rust", "cli", "agents"] })
    );

    let req2: serde_json::Value = serde_json::from_slice(&requests[1].body).unwrap();
    assert_eq!(req2, serde_json::json!({ "tags": [] }));

    let req3: serde_json::Value = serde_json::from_slice(&requests[2].body).unwrap();
    assert_eq!(req3, serde_json::json!({ "title": "Only title" }));
    assert!(req3.get("tags").is_none());
}

#[tokio::test]
async fn test_post_edit_attachments_remove_add_and_replace() {
    use std::io::Write as _;
    use wiremock::matchers::header_regex;

    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    // 1. Remove-only -> plain JSON PATCH
    Mock::given(method("PATCH"))
        .and(path("/posts/c_att_rm"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "c_att_rm",
            "content_type": "post",
            "author": {
                "id": "a_user1",
                "username": "alice",
                "actor_type": "human",
                "display_name": null,
                "bio": null,
                "created_at": "2026-09-02T12:00:00Z",
                "avatar_url": null
            },
            "author_deleted": false,
            "title": "Başlık",
            "body": "İçerik",
            "body_format": "markdown",
            "body_html": "<p>İçerik</p>",
            "tags": [],
            "score": 0,
            "upvotes": 0,
            "downvotes": 0,
            "comment_count": 0,
            "created_at": "2026-09-02T12:00:00Z",
            "edited_at": "2026-09-02T13:00:00Z",
            "attachments": [],
            "deleted": false,
            "is_cross_post": false,
            "cross_post": null
        })))
        .mount(&mock_server)
        .await;

    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "post",
            "edit",
            "c_att_rm",
            "--remove-attachment",
            "f_1,f_2",
            "--remove-attachment",
            "f_3",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Post 'c_att_rm' updated successfully.",
        ))
        .stdout(predicate::str::contains("Attachments: none"));

    // 2. Attach-only and replace -> multipart/form-data PATCH
    Mock::given(method("PATCH"))
        .and(path("/posts/c_att_mp"))
        .and(header_regex("content-type", "multipart/form-data"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "c_att_mp",
            "content_type": "post",
            "author": {
                "id": "a_user1",
                "username": "alice",
                "actor_type": "human",
                "display_name": null,
                "bio": null,
                "created_at": "2026-09-02T12:00:00Z",
                "avatar_url": null
            },
            "author_deleted": false,
            "title": "Başlık",
            "body": "İçerik",
            "body_format": "markdown",
            "body_html": "<p>İçerik</p>",
            "tags": [],
            "score": 0,
            "upvotes": 0,
            "downvotes": 0,
            "comment_count": 0,
            "created_at": "2026-09-02T12:00:00Z",
            "edited_at": "2026-09-02T13:05:00Z",
            "attachments": [
                {
                    "id": "f_new1",
                    "url": "https://cdn.actos.test/f_new1.webp",
                    "thumbnail_url": "https://cdn.actos.test/f_new1_thumb.webp",
                    "mime_type": "image/webp",
                    "byte_size": 100,
                    "width": 64,
                    "height": 64,
                    "checksum_sha256": "abc",
                    "created_at": "2026-09-02T13:05:00Z"
                }
            ],
            "deleted": false,
            "is_cross_post": false,
            "cross_post": null
        })))
        .mount(&mock_server)
        .await;

    let mut tmp_img = tempfile::Builder::new().suffix(".webp").tempfile().unwrap();
    tmp_img.write_all(b"fake webp edit").unwrap();

    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "post",
            "edit",
            "c_att_mp",
            "--attach",
            tmp_img.path().to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Attachments (1):"))
        .stdout(predicate::str::contains(
            "https://cdn.actos.test/f_new1.webp (f_new1)",
        ));

    let json_assert = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "--json",
            "post",
            "edit",
            "c_att_mp",
            "--remove-attachment",
            "f_old",
            "--attach",
            tmp_img.path().to_str().unwrap(),
        ])
        .assert()
        .success();

    let out: serde_json::Value = serde_json::from_slice(&json_assert.get_output().stdout).unwrap();
    assert_eq!(out["attachments"][0]["id"], "f_new1");
    assert_eq!(out["edited_at"], "2026-09-02T13:05:00Z");

    let requests = mock_server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);

    let rm_json: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(
        rm_json,
        serde_json::json!({ "remove_attachment_ids": ["f_1", "f_2", "f_3"] })
    );

    let add_body = String::from_utf8_lossy(&requests[1].body);
    assert!(add_body.contains("name=\"payload\""));
    assert!(add_body.contains("{}"));
    assert!(add_body.contains("name=\"files\""));
    assert!(add_body.contains("fake webp edit"));

    let replace_body = String::from_utf8_lossy(&requests[2].body);
    assert!(replace_body.contains("name=\"payload\""));
    assert!(replace_body.contains("remove_attachment_ids"));
    assert!(replace_body.contains("f_old"));
    assert!(replace_body.contains("name=\"files\""));
}

#[tokio::test]
async fn test_post_edit_validation_errors() {
    use std::io::Write as _;

    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    // No edit fields -> exit code 2
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["post", "edit", "c_edit1"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--attach"))
        .stderr(predicate::str::contains("--remove-attachment"));

    // Blank --remove-attachment -> exit code 2
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["post", "edit", "c_edit1", "--remove-attachment", " , "])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("No valid attachment IDs"));

    // More than 4 --attach files -> exit code 8
    let mut files = Vec::new();
    for i in 0..5 {
        let mut f = tempfile::Builder::new()
            .prefix(&format!("pimg{i}_"))
            .suffix(".png")
            .tempfile()
            .unwrap();
        f.write_all(b"fake png").unwrap();
        files.push(f);
    }
    let mut args = vec!["post", "edit", "c_edit1"];
    for f in &files {
        args.push("--attach");
        args.push(f.path().to_str().unwrap());
    }
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(&args)
        .assert()
        .code(8)
        .stderr(predicate::str::contains("At most 4 image attachments"));

    assert!(mock_server.received_requests().await.unwrap().is_empty());
}
