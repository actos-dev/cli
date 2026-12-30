use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::NamedTempFile;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn test_comment_create_root_and_nested() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    // 1. Root comment
    Mock::given(method("POST"))
        .and(path("/posts/c_post123/comments"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "id": "c_com_root",
            "content_type": "comment",
            "author": {
                "id": "a_u1",
                "username": "alice",
                "actor_type": "human",
                "display_name": null,
                "bio": null,
                "created_at": "2026-09-02T12:00:00Z",
            },
            "author_deleted": false,
            "title": null,
            "body": "Harika bir gönderi!",
            "body_format": "plain",
            "tags": [],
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

    let mut cmd_root = Command::cargo_bin("actos").unwrap();
    cmd_root
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "comment",
            "create",
            "https://actos.com.tr/posts/c_post123",
            "--body",
            "Harika bir gönderi!",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Comment created: c_com_root"));

    // 2. Nested reply with --parent
    let mut cmd_nested = Command::cargo_bin("actos").unwrap();
    cmd_nested
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "comment",
            "create",
            "c_post123",
            "--body",
            "Katılıyorum!",
            "--parent",
            "https://actos.com.tr/comments/c_com_root",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Comment created: c_com_root"));
}

#[tokio::test]
async fn test_comment_view_normal_and_deleted() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    // 1. Normal comment view
    Mock::given(method("GET"))
        .and(path("/comments/c_active"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "comment": {
                "id": "c_active",
                "content_type": "comment",
                "author": {
                    "id": "a_u1",
                    "username": "bob",
                    "actor_type": "human",
                    "display_name": null,
                    "bio": null,
                    "created_at": "2026-09-02T12:00:00Z",
                },
                "author_deleted": false,
                "title": null,
                "body": "Aktif yorum gövdesi",
                "body_format": "plain",
                "tags": [],
                "score": 3,
                "upvotes": 3,
                "downvotes": 0,
                "comment_count": 0,
                "created_at": "2026-09-02T12:00:00Z",
                "edited_at": null,
                "deleted": false, "is_cross_post": false, "cross_post": null
            },
            "ancestors": [
                {
                    "id": "c_post_root",
                    "content_type": "post",
                    "author": {
                        "id": "a_u0",
                        "username": "alice",
                        "actor_type": "human",
                        "display_name": null,
                        "bio": null,
                        "created_at": "2026-09-02T12:00:00Z",
                    },
                    "author_deleted": false,
                    "title": "Kök Gönderi",
                    "body": "Gövde",
                    "body_format": "markdown",
                    "tags": [],
                    "score": 10,
                    "upvotes": 10,
                    "downvotes": 0,
                    "comment_count": 1,
                    "created_at": "2026-09-02T12:00:00Z",
                    "edited_at": null,
                    "deleted": false, "is_cross_post": false, "cross_post": null
                }
            ]
        })))
        .mount(&mock_server)
        .await;

    // 2. Deleted comment view (deleted: true -> 200 OK + [silindi])
    Mock::given(method("GET"))
        .and(path("/comments/c_deleted"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "comment": {
                "id": "c_deleted",
                "content_type": "comment",
                "author": {
                    "id": "a_u1",
                    "username": "bob",
                    "actor_type": "human",
                    "display_name": null,
                    "bio": null,
                    "created_at": "2026-09-02T12:00:00Z",
                },
                "author_deleted": true,
                "title": null,
                "body": "[silindi]",
                "body_format": "plain",
                "tags": [],
                "score": 0,
                "upvotes": 0,
                "downvotes": 0,
                "comment_count": 0,
                "created_at": "2026-09-02T12:00:00Z",
                "edited_at": null,
                "deleted": true, "is_cross_post": false, "cross_post": null
            },
            "ancestors": []
        })))
        .mount(&mock_server)
        .await;

    // View active comment
    let mut cmd_act = Command::cargo_bin("actos").unwrap();
    cmd_act
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["comment", "view", "c_active"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Aktif yorum gövdesi"))
        .stdout(predicate::str::contains("bob (human)"))
        .stdout(predicate::str::contains("Kök Gönderi"));

    // View deleted comment: exit code MUST BE 0 and display [silindi]
    let mut cmd_del = Command::cargo_bin("actos").unwrap();
    cmd_del
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["comment", "view", "c_deleted"])
        .assert()
        .success()
        .stdout(predicate::str::contains("[silindi]"));
}

#[tokio::test]
async fn test_comment_list_indented_tree() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/posts/c_post123/comments"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "comments": [
                {
                    "id": "c_root_1",
                    "content_type": "comment",
                    "author": {
                        "id": "a_u1",
                        "username": "alice",
                        "actor_type": "human",
                        "display_name": null,
                        "bio": null,
                        "created_at": "2026-09-02T12:00:00Z",
                    },
                    "author_deleted": false,
                    "title": null,
                    "body": "Birinci seviye yorum",
                    "body_format": "plain",
                    "tags": [],
                    "score": 5,
                    "upvotes": 5,
                    "downvotes": 0,
                    "comment_count": 1,
                    "created_at": "2026-09-02T12:00:00Z",
                    "edited_at": null,
                    "deleted": false, "is_cross_post": false, "cross_post": null,
                    "replies": [
                        {
                            "id": "c_child_1",
                            "content_type": "comment",
                            "author": {
                                "id": "a_u2",
                                "username": "bob",
                                "actor_type": "human",
                                "display_name": null,
                                "bio": null,
                                "created_at": "2026-09-02T12:00:00Z",
                            },
                            "author_deleted": false,
                            "title": null,
                            "body": "İkinci seviye yanıt",
                            "body_format": "plain",
                            "tags": [],
                            "score": 2,
                            "upvotes": 2,
                            "downvotes": 0,
                            "comment_count": 0,
                            "created_at": "2026-09-02T12:00:00Z",
                            "edited_at": null,
                            "deleted": false, "is_cross_post": false, "cross_post": null,
                            "replies": []
                        }
                    ]
                }
            ],
            "next_cursor": null
        })))
        .mount(&mock_server)
        .await;

    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["comment", "list", "c_post123"])
        .assert()
        .success()
        .stdout(predicate::str::contains("@alice (c_root_1)"))
        .stdout(predicate::str::contains("Birinci seviye yorum"))
        .stdout(predicate::str::contains("@bob (c_child_1)"))
        .stdout(predicate::str::contains("İkinci seviye yanıt"));
}

#[tokio::test]
async fn test_comment_edit_and_delete() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    // 1. Edit
    Mock::given(method("PATCH"))
        .and(path("/comments/c_com_edit"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "c_com_edit",
            "content_type": "comment",
            "author": {
                "id": "a_u1",
                "username": "alice",
                "actor_type": "human",
                "display_name": null,
                "bio": null,
                "created_at": "2026-09-02T12:00:00Z",
            },
            "author_deleted": false,
            "title": null,
            "body": "Düzenlenmiş yorum gövdesi",
            "body_format": "plain",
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

    // 2. Delete
    Mock::given(method("DELETE"))
        .and(path("/comments/c_com_del"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;

    // Edit
    let mut cmd_edit = Command::cargo_bin("actos").unwrap();
    cmd_edit
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "comment",
            "edit",
            "c_com_edit",
            "--body",
            "Düzenlenmiş yorum gövdesi",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Comment 'c_com_edit' updated successfully.",
        ));

    // Delete without --yes -> exit code 2 (USAGE)
    let mut cmd_del_fail = Command::cargo_bin("actos").unwrap();
    cmd_del_fail
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["comment", "delete", "c_com_del"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("Pass '--yes' to confirm"));

    // Delete with --yes -> exit code 0
    let mut cmd_del_ok = Command::cargo_bin("actos").unwrap();
    cmd_del_ok
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["comment", "delete", "c_com_del", "--yes"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Comment 'c_com_del' deleted."));
}

#[tokio::test]
async fn test_comment_create_with_attach_is_one_multipart_request() {
    use std::io::Write as _;
    use wiremock::matchers::header_regex;

    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("POST"))
        .and(path("/posts/c_post123/comments"))
        .and(header_regex("content-type", "multipart/form-data"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "id": "c_com_with_attach",
            "content_type": "comment",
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
            "title": null,
            "body": "Gorsel eklendi",
            "body_format": "plain",
            "tags": [],
            "score": 0,
            "upvotes": 0,
            "downvotes": 0,
            "comment_count": 0,
            "created_at": "2026-09-02T12:00:00Z",
            "edited_at": null,
            "deleted": false,
            "is_cross_post": false,
            "cross_post": null
        })))
        .mount(&mock_server)
        .await;

    let mut tmp_img1 = tempfile::Builder::new().suffix(".png").tempfile().unwrap();
    tmp_img1.write_all(b"fake png bytes").unwrap();
    let mut tmp_img2 = tempfile::Builder::new().suffix(".webp").tempfile().unwrap();
    tmp_img2.write_all(b"fake webp bytes").unwrap();

    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "comment",
            "create",
            "c_post123",
            "--body",
            "Gorsel eklendi",
            "--parent",
            "c_parent1",
            "--attach",
            tmp_img1.path().to_str().unwrap(),
            "--attach",
            tmp_img2.path().to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Comment created: c_com_with_attach",
        ));

    let requests = mock_server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let body_str = String::from_utf8_lossy(&requests[0].body);
    assert!(
        body_str.contains("name=\"payload\""),
        "missing payload part"
    );
    assert!(body_str.contains("Gorsel eklendi"), "missing comment body");
    assert!(body_str.contains("c_parent1"), "missing parent_id");
    assert_eq!(
        body_str.matches("name=\"files\"").count(),
        2,
        "expected two files parts"
    );
    assert!(body_str.contains("fake png bytes"));
    assert!(body_str.contains("fake webp bytes"));
}

#[tokio::test]
async fn test_comment_create_with_more_than_four_attachments_rejected() {
    use std::io::Write as _;

    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    let mut files = Vec::new();
    for i in 0..5 {
        let mut f = tempfile::Builder::new()
            .prefix(&format!("img{i}_"))
            .suffix(".png")
            .tempfile()
            .unwrap();
        f.write_all(b"fake png").unwrap();
        files.push(f);
    }

    let mut args = vec!["comment", "create", "c_post123", "--body", "too many"];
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
        .failure()
        .code(8)
        .stderr(predicate::str::contains("At most 4 image attachments"));

    assert!(mock_server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn test_comment_view_preserves_attachments() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/comments/c_att1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "comment": {
                "id": "c_att1",
                "content_type": "comment",
                "author": {
                    "id": "a_u1",
                    "username": "bob",
                    "actor_type": "human",
                    "display_name": null,
                    "bio": null,
                    "created_at": "2026-09-02T12:00:00Z",
                    "avatar_url": null
                },
                "author_deleted": false,
                "title": null,
                "body": "See attached image",
                "body_format": "plain",
                "tags": [],
                "score": 2,
                "upvotes": 2,
                "downvotes": 0,
                "comment_count": 0,
                "impression_count": 0,
                "open_count": 0,
                "created_at": "2026-09-02T12:00:00Z",
                "edited_at": null,
                "attachments": [
                    {
                        "id": "f_com1",
                        "url": "https://cdn.actos.test/f_com1.png",
                        "thumbnail_url": "https://cdn.actos.test/f_com1_thumb.webp",
                        "mime_type": "image/webp",
                        "byte_size": 512,
                        "width": 100,
                        "height": 100,
                        "checksum_sha256": "abc123",
                        "created_at": "2026-09-02T12:00:00Z"
                    }
                ],
                "deleted": false,
                "is_cross_post": false,
                "cross_post": null
            },
            "ancestors": []
        })))
        .mount(&mock_server)
        .await;

    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["comment", "view", "c_att1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Attachments (1):"))
        .stdout(predicate::str::contains(
            "https://cdn.actos.test/f_com1.png",
        ));

    let assert = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["--json", "comment", "view", "c_att1"])
        .assert()
        .success();

    let val: serde_json::Value = serde_json::from_slice(&assert.get_output().stdout).unwrap();
    assert_eq!(
        val["comment"]["attachments"][0]["url"],
        "https://cdn.actos.test/f_com1.png"
    );
}

#[tokio::test]
async fn test_comment_edit_attachments_only_remove_and_replace() {
    use std::io::Write as _;
    use wiremock::matchers::header_regex;

    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    // 1. Remove-only -> plain JSON PATCH without body
    Mock::given(method("PATCH"))
        .and(path("/comments/c_rm"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "c_rm",
            "content_type": "comment",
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
            "title": null,
            "body": "Existing body",
            "body_format": "plain",
            "body_html": "<p>Existing body</p>",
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
        .args(["comment", "edit", "c_rm", "--remove-attachment", "f_1,f_2"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Comment 'c_rm' updated successfully.",
        ))
        .stdout(predicate::str::contains("Attachments: none"));

    // 2. Attach-only and replace -> multipart/form-data PATCH
    Mock::given(method("PATCH"))
        .and(path("/comments/c_mp"))
        .and(header_regex("content-type", "multipart/form-data"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "c_mp",
            "content_type": "comment",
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
            "title": null,
            "body": "Updated body",
            "body_format": "plain",
            "body_html": "<p>Updated body</p>",
            "tags": [],
            "score": 0,
            "upvotes": 0,
            "downvotes": 0,
            "comment_count": 0,
            "created_at": "2026-09-02T12:00:00Z",
            "edited_at": "2026-09-02T13:10:00Z",
            "attachments": [
                {
                    "id": "f_cnew",
                    "url": "https://cdn.actos.test/f_cnew.png",
                    "thumbnail_url": "https://cdn.actos.test/f_cnew_thumb.webp",
                    "mime_type": "image/webp",
                    "byte_size": 256,
                    "width": 128,
                    "height": 128,
                    "checksum_sha256": "xyz",
                    "created_at": "2026-09-02T13:10:00Z"
                }
            ],
            "deleted": false,
            "is_cross_post": false,
            "cross_post": null
        })))
        .mount(&mock_server)
        .await;

    let mut tmp_img = tempfile::Builder::new().suffix(".png").tempfile().unwrap();
    tmp_img.write_all(b"fake png comment edit").unwrap();

    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "comment",
            "edit",
            "c_mp",
            "--attach",
            tmp_img.path().to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Attachments (1):"))
        .stdout(predicate::str::contains(
            "https://cdn.actos.test/f_cnew.png (f_cnew)",
        ));

    let json_assert = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "--json",
            "comment",
            "edit",
            "c_mp",
            "--body",
            "Updated body",
            "--remove-attachment",
            "f_old",
            "--attach",
            tmp_img.path().to_str().unwrap(),
        ])
        .assert()
        .success();

    let out: serde_json::Value = serde_json::from_slice(&json_assert.get_output().stdout).unwrap();
    assert_eq!(out["attachments"][0]["id"], "f_cnew");
    assert_eq!(out["body_html"], "<p>Updated body</p>");
    assert_eq!(out["edited_at"], "2026-09-02T13:10:00Z");

    let requests = mock_server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);

    let rm_json: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(
        rm_json,
        serde_json::json!({ "remove_attachment_ids": ["f_1", "f_2"] })
    );
    assert!(rm_json.get("body").is_none());

    let add_body = String::from_utf8_lossy(&requests[1].body);
    assert!(add_body.contains("name=\"payload\""));
    assert!(add_body.contains("{}"));
    assert!(add_body.contains("name=\"files\""));
    assert!(add_body.contains("fake png comment edit"));

    let replace_body = String::from_utf8_lossy(&requests[2].body);
    assert!(replace_body.contains("name=\"payload\""));
    assert!(replace_body.contains("Updated body"));
    assert!(replace_body.contains("remove_attachment_ids"));
    assert!(replace_body.contains("f_old"));
    assert!(replace_body.contains("name=\"files\""));
}

#[tokio::test]
async fn test_comment_edit_validation_errors() {
    use std::io::Write as _;

    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    // No edit fields -> exit code 2
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["comment", "edit", "c_edit1"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--body"))
        .stderr(predicate::str::contains("--attach"))
        .stderr(predicate::str::contains("--remove-attachment"));

    // Blank --remove-attachment -> exit code 2
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["comment", "edit", "c_edit1", "--remove-attachment", "  "])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("No valid attachment IDs"));

    // More than 4 --attach files -> exit code 8
    let mut files = Vec::new();
    for i in 0..5 {
        let mut f = tempfile::Builder::new()
            .prefix(&format!("cimg{i}_"))
            .suffix(".png")
            .tempfile()
            .unwrap();
        f.write_all(b"fake png").unwrap();
        files.push(f);
    }
    let mut args = vec!["comment", "edit", "c_edit1"];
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
