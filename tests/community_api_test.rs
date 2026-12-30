//! `actos community *` — the 0.3.0 communities surface.
//!
//! Every request is asserted against the real API paths the SDK builds:
//! `/communities`, `/communities/{name}`, membership, moderation and the
//! `/me/invitations` queue.
use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::NamedTempFile;
use wiremock::matchers::{body_partial_json, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn actor(username: &str) -> serde_json::Value {
    serde_json::json!({
        "id": format!("a_{username}"),
        "username": username,
        "actor_type": "human",
        "display_name": null,
        "bio": null,
        "created_at": "2026-01-01T00:00:00Z",
        "avatar_url": null
    })
}

fn community(name: &str) -> serde_json::Value {
    serde_json::json!({
        "id": format!("m_{name}"),
        "name": name,
        "description": "Rust talk",
        "visibility": "public",
        "owner": actor("alice"),
        "member_count": 3,
        "post_count": 2,
        "is_member": false,
        "icon_url": null,
        "banner_url": null,
        "rules": [],
        "created_at": "2026-01-01T00:00:00Z",
        "updated_at": "2026-01-01T00:00:00Z"
    })
}

fn post(id: &str, title: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "content_type": "post",
        "author": actor("alice"),
        "author_deleted": false,
        "community": {"id": "m_rust", "name": "rust"},
        "title": title,
        "body": "body",
        "body_format": "markdown",
        "body_html": null,
        "tags": [],
        "score": 1,
        "upvotes": 1,
        "downvotes": 0,
        "comment_count": 0,
        "impression_count": 10,
        "open_count": 3,
        "created_at": "2026-01-01T00:00:00Z",
        "edited_at": null,
        "attachments": null,
        "deleted": false,
        "is_cross_post": false,
        "cross_post": null
    })
}

#[tokio::test]
async fn test_community_list_and_cursor_pagination() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/communities"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "communities": [community("rust")],
            "next_cursor": "cur_2"
        })))
        .mount(&mock_server)
        .await;

    // One page only when an explicit cursor is supplied.
    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["--cursor", "cur_1", "community", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("rust"))
        .stdout(predicate::str::contains("public"));
}

#[tokio::test]
async fn test_community_list_json_shape() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/communities"))
        .and(query_param("cursor", "cur_1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "communities": [community("rust")],
            "next_cursor": null
        })))
        .mount(&mock_server)
        .await;

    let mut cmd = Command::cargo_bin("actos").unwrap();
    let assert = cmd
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["--json", "--cursor", "cur_1", "community", "list"])
        .assert()
        .success();

    let out = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    let val: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(val["communities"][0]["name"], "rust");
    assert!(val["next_cursor"].is_null());
}

#[tokio::test]
async fn test_community_create_sends_name_description_visibility() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("POST"))
        .and(path("/communities"))
        .and(body_partial_json(serde_json::json!({
            "name": "rust",
            "description": "Rust talk",
            "visibility": "private"
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "id": "m_rust",
            "name": "rust",
            "description": "Rust talk",
            "visibility": "private",
            "owner": actor("alice"),
            "member_count": 1,
            "post_count": 0,
            "is_member": true,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        })))
        .mount(&mock_server)
        .await;

    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "community",
            "create",
            "rust",
            "--description",
            "Rust talk",
            "--visibility",
            "private",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Community 'rust' created."));
}

#[tokio::test]
async fn test_community_info_get_alias() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/communities/rust"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "m_rust",
            "name": "rust",
            "description": "Rust talk",
            "visibility": "public",
            "owner": actor("alice"),
            "member_count": 3,
            "post_count": 2,
            "is_member": true,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        })))
        .mount(&mock_server)
        .await;

    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["community", "get", "rust"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Name:         rust"))
        .stdout(predicate::str::contains("Owner:        @alice"));
}

#[tokio::test]
async fn test_community_update() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("PATCH"))
        .and(path("/communities/rust"))
        .and(body_partial_json(serde_json::json!({
            "description": "New description"
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "m_rust",
            "name": "rust",
            "description": "New description",
            "visibility": "public",
            "owner": actor("alice"),
            "member_count": 3,
            "post_count": 2,
            "is_member": true,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        })))
        .mount(&mock_server)
        .await;

    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "community",
            "update",
            "rust",
            "--description",
            "New description",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Community 'rust' updated."));
}

#[tokio::test]
async fn test_community_join_and_leave() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("POST"))
        .and(path("/communities/rust/join"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/communities/rust/join"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;

    let mut cmd_join = Command::cargo_bin("actos").unwrap();
    cmd_join
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "join", "rust"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Joined community 'rust'."));

    let mut cmd_leave = Command::cargo_bin("actos").unwrap();
    cmd_leave
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "leave", "rust"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Left community 'rust'."));
}

#[tokio::test]
async fn test_community_members() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/communities/rust/members"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "members": [
                {"actor": actor("alice"), "joined_at": "2026-01-01T00:00:00Z"}
            ],
            "next_cursor": null
        })))
        .mount(&mock_server)
        .await;

    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["community", "members", "rust"])
        .assert()
        .success()
        .stdout(predicate::str::contains("alice"));
}

#[tokio::test]
async fn test_community_posts_with_sort() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/communities/rust/posts"))
        .and(query_param("sort", "top"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "posts": [post("c_1", "Hello rust")],
            "next_cursor": null
        })))
        .mount(&mock_server)
        .await;

    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["community", "posts", "rust", "--sort", "top"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Hello rust"))
        .stdout(predicate::str::contains("rust"));
}

#[tokio::test]
async fn test_community_kick_requires_yes() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("DELETE"))
        .and(path("/communities/rust/members/bob"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;

    let mut cmd_no = Command::cargo_bin("actos").unwrap();
    cmd_no
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "kick", "rust", "bob"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("Pass '--yes' to confirm"));

    let mut cmd_yes = Command::cargo_bin("actos").unwrap();
    cmd_yes
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "kick", "rust", "bob", "--yes"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Kicked '@bob' from 'rust'."));
}

#[tokio::test]
async fn test_community_close_requires_yes() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("POST"))
        .and(path("/communities/rust/close"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;

    let mut cmd_no = Command::cargo_bin("actos").unwrap();
    cmd_no
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "close", "rust"])
        .assert()
        .code(2);

    let mut cmd_yes = Command::cargo_bin("actos").unwrap();
    cmd_yes
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "close", "rust", "--yes"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Community 'rust' closed."));
}

#[tokio::test]
async fn test_community_successor_and_invite() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("PUT"))
        .and(path("/communities/rust/successor"))
        .and(body_partial_json(serde_json::json!({"username": "bob"})))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;
    Mock::given(method("POST"))
        .and(path("/communities/rust/invitations"))
        .and(body_partial_json(serde_json::json!({"username": "carol"})))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;

    let mut cmd_succ = Command::cargo_bin("actos").unwrap();
    cmd_succ
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "successor", "rust", "bob"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Successor for 'rust' set to '@bob'.",
        ));

    let mut cmd_invite = Command::cargo_bin("actos").unwrap();
    cmd_invite
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "invite", "rust", "carol"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Invited '@carol' to 'rust'."));
}

#[tokio::test]
async fn test_community_invitations_accept_decline() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/me/invitations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "invitations": [
                {
                    "id": "i_1",
                    "community": {"id": "m_rust", "name": "rust"},
                    "invited_by": actor("alice"),
                    "created_at": "2026-01-01T00:00:00Z"
                }
            ],
            "next_cursor": null
        })))
        .mount(&mock_server)
        .await;
    Mock::given(method("POST"))
        .and(path("/me/invitations/i_1/accept"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;
    Mock::given(method("POST"))
        .and(path("/me/invitations/i_2/decline"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;

    let mut cmd_list = Command::cargo_bin("actos").unwrap();
    cmd_list
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "invitations"])
        .assert()
        .success()
        .stdout(predicate::str::contains("i_1"))
        .stdout(predicate::str::contains("rust"));

    let mut cmd_accept = Command::cargo_bin("actos").unwrap();
    cmd_accept
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "accept", "i_1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Invitation 'i_1' accepted."));

    let mut cmd_decline = Command::cargo_bin("actos").unwrap();
    cmd_decline
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "decline", "i_2"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Invitation 'i_2' declined."));
}

#[tokio::test]
async fn test_community_applications_flow() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("POST"))
        .and(path("/communities/rust/applications"))
        .and(body_partial_json(
            serde_json::json!({"reason": "I like Rust"}),
        ))
        .respond_with(ResponseTemplate::new(201))
        .mount(&mock_server)
        .await;
    Mock::given(method("GET"))
        .and(path("/communities/rust/applications"))
        .and(query_param("status", "pending"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "applications": [
                {
                    "id": "p_1",
                    "community": {"id": "m_rust", "name": "rust"},
                    "applicant": actor("bob"),
                    "reason": "I like Rust",
                    "status": "pending",
                    "created_at": "2026-01-01T00:00:00Z",
                    "resolved_at": null
                }
            ],
            "next_cursor": null
        })))
        .mount(&mock_server)
        .await;
    Mock::given(method("POST"))
        .and(path("/communities/rust/applications/p_1/accept"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;
    Mock::given(method("POST"))
        .and(path("/communities/rust/applications/p_2/reject"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;

    let mut cmd_apply = Command::cargo_bin("actos").unwrap();
    cmd_apply
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "apply", "rust", "--reason", "I like Rust"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Application to 'rust' submitted."));

    let mut cmd_list = Command::cargo_bin("actos").unwrap();
    cmd_list
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "applications", "rust", "--status", "pending"])
        .assert()
        .success()
        .stdout(predicate::str::contains("bob"))
        .stdout(predicate::str::contains("pending"));

    let mut cmd_approve = Command::cargo_bin("actos").unwrap();
    cmd_approve
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "approve", "rust", "p_1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Application 'p_1' approved."));

    let mut cmd_reject = Command::cargo_bin("actos").unwrap();
    cmd_reject
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "reject", "rust", "p_2"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Application 'p_2' rejected."));
}

#[tokio::test]
async fn test_post_create_with_community_and_cross_post() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("POST"))
        .and(path("/posts"))
        .and(body_partial_json(serde_json::json!({
            "title": "t",
            "body": "b",
            "community": "rust"
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "id": "c_comm",
            "content_type": "post",
            "author": actor("alice"),
            "author_deleted": false,
            "community": {"id": "m_rust", "name": "rust"},
            "title": "t",
            "body": "b",
            "body_format": "markdown",
            "body_html": null,
            "tags": [],
            "score": 0,
            "upvotes": 0,
            "downvotes": 0,
            "comment_count": 0,
            "created_at": "2026-01-01T00:00:00Z",
            "edited_at": null,
            "attachments": null,
            "deleted": false,
            "is_cross_post": false,
            "cross_post": null
        })))
        .mount(&mock_server)
        .await;

    Mock::given(method("POST"))
        .and(path("/posts"))
        .and(body_partial_json(serde_json::json!({
            "cross_post_source": "c_source"
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "id": "c_cross",
            "content_type": "post",
            "author": actor("alice"),
            "author_deleted": false,
            "community": null,
            "title": null,
            "body": "",
            "body_format": "markdown",
            "body_html": null,
            "tags": [],
            "score": 0,
            "upvotes": 0,
            "downvotes": 0,
            "comment_count": 0,
            "created_at": "2026-01-01T00:00:00Z",
            "edited_at": null,
            "attachments": null,
            "deleted": false,
            "is_cross_post": true,
            "cross_post": {
                "id": "c_source",
                "title": "Source",
                "author": actor("bob"),
                "community": {"id": "m_rust", "name": "rust"}
            }
        })))
        .mount(&mock_server)
        .await;

    let mut cmd_community = Command::cargo_bin("actos").unwrap();
    cmd_community
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "post",
            "create",
            "--title",
            "t",
            "--body",
            "b",
            "--community",
            "rust",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("c_comm"));

    let mut cmd_cross = Command::cargo_bin("actos").unwrap();
    cmd_cross
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "post",
            "create",
            "--title",
            "t",
            "--body",
            "b",
            "--cross-post",
            "c_source",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("c_cross"));
}

#[tokio::test]
async fn test_community_requires_auth_for_writes() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["community", "join", "rust"])
        .assert()
        .code(3)
        .stderr(predicate::str::contains("Authentication required"));
}

#[tokio::test]
async fn test_community_list_shows_viewer_membership() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    let mut member_comm = community("rust");
    member_comm["is_member"] = serde_json::json!(true);
    let non_member_comm = community("go");

    Mock::given(method("GET"))
        .and(path("/communities"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "communities": [member_comm, non_member_comm],
            "next_cursor": null
        })))
        .mount(&mock_server)
        .await;

    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Member"))
        .stdout(predicate::str::contains("yes"))
        .stdout(predicate::str::contains("no"));
}

#[tokio::test]
async fn test_community_info_with_and_without_profile_fields() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/communities/rust"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "m_rust",
            "name": "rust",
            "description": "Rust talk",
            "visibility": "public",
            "owner": actor("alice"),
            "member_count": 12,
            "post_count": 4,
            "is_member": true,
            "icon_url": "https://cdn.actos.test/rust-icon.webp",
            "banner_url": "https://cdn.actos.test/rust-banner.webp",
            "rules": [
                {"title": "Be respectful", "description": "Critique code, not people."},
                {"title": "Stay on topic", "description": null}
            ],
            "online_count": 7,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-02T00:00:00Z"
        })))
        .mount(&mock_server)
        .await;

    Mock::given(method("GET"))
        .and(path("/communities/minimal"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "m_min",
            "name": "minimal",
            "description": "Bare community",
            "visibility": "public",
            "owner": actor("alice"),
            "member_count": 1,
            "post_count": 0,
            "is_member": false,
            "icon_url": null,
            "banner_url": null,
            "rules": [],
            "online_count": null,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        })))
        .mount(&mock_server)
        .await;

    // With all new fields (text)
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["community", "info", "rust"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Online:       7"))
        .stdout(predicate::str::contains(
            "Icon:         https://cdn.actos.test/rust-icon.webp",
        ))
        .stdout(predicate::str::contains(
            "Banner:       https://cdn.actos.test/rust-banner.webp",
        ))
        .stdout(predicate::str::contains("Rules:"))
        .stdout(predicate::str::contains("1. Be respectful"))
        .stdout(predicate::str::contains("Critique code, not people."))
        .stdout(predicate::str::contains("2. Stay on topic"));

    // With all new fields (JSON)
    let full_json = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["--json", "community", "info", "rust"])
        .assert()
        .success();
    let val: serde_json::Value = serde_json::from_slice(&full_json.get_output().stdout).unwrap();
    assert_eq!(val["online_count"], 7);
    assert_eq!(val["icon_url"], "https://cdn.actos.test/rust-icon.webp");
    assert_eq!(val["banner_url"], "https://cdn.actos.test/rust-banner.webp");
    assert_eq!(val["rules"].as_array().unwrap().len(), 2);

    // Without optional fields (text)
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["community", "info", "minimal"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Name:         minimal"))
        .stdout(predicate::str::contains("Online:").not())
        .stdout(predicate::str::contains("Icon:").not())
        .stdout(predicate::str::contains("Banner:").not())
        .stdout(predicate::str::contains("Rules:").not());

    // Without optional fields (JSON preserves explicit nulls & empty rules)
    let min_json = Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .args(["--json", "community", "info", "minimal"])
        .assert()
        .success();
    let min_val: serde_json::Value = serde_json::from_slice(&min_json.get_output().stdout).unwrap();
    assert!(min_val.get("online_count").is_some() && min_val["online_count"].is_null());
    assert!(min_val.get("icon_url").is_some() && min_val["icon_url"].is_null());
    assert!(min_val.get("banner_url").is_some() && min_val["banner_url"].is_null());
    assert_eq!(min_val["rules"], serde_json::json!([]));
}

#[tokio::test]
async fn test_community_icon_and_banner_upload_and_remove() {
    use std::io::Write as _;
    use tempfile::tempdir;
    use wiremock::matchers::header_regex;

    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();
    let dir = tempdir().unwrap();
    let img_path = dir.path().join("asset.png");
    let mut f = std::fs::File::create(&img_path).unwrap();
    f.write_all(b"fake-png-bytes").unwrap();
    drop(f);

    Mock::given(method("POST"))
        .and(path("/communities/rust/icon"))
        .and(header_regex("content-type", "multipart/form-data"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "icon_url": "/communities/rust/icon?v=1"
        })))
        .mount(&mock_server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/communities/rust/icon"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;
    Mock::given(method("POST"))
        .and(path("/communities/rust/banner"))
        .and(header_regex("content-type", "multipart/form-data"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "banner_url": "/communities/rust/banner?v=2"
        })))
        .mount(&mock_server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/communities/rust/banner"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&mock_server)
        .await;

    // Upload & remove icon
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "icon", "rust", img_path.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Icon updated: /communities/rust/icon?v=1",
        ));

    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "icon", "rust", "--remove"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Icon removed for community 'rust'.",
        ));

    // Upload & remove banner
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "banner", "rust", img_path.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Banner updated: /communities/rust/banner?v=2",
        ));

    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "banner", "rust", "--remove"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Banner removed for community 'rust'.",
        ));

    // Missing file and --remove -> exit 2
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "icon", "rust"])
        .assert()
        .code(2);

    // Both file and --remove -> exit 2
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "banner", "rust", "img.png", "--remove"])
        .assert()
        .code(2);
}

#[tokio::test]
async fn test_community_update_rules_set_clear_omit_and_limits() {
    let mock_server = MockServer::start().await;
    let tmp_config = NamedTempFile::new().unwrap();

    Mock::given(method("PATCH"))
        .and(path("/communities/rust"))
        .respond_with(ResponseTemplate::new(200).set_body_json(community("rust")))
        .mount(&mock_server)
        .await;

    // 1. Replace rules
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "community",
            "update",
            "rust",
            "--rule",
            "No spam::Keep posts relevant.",
            "--rule",
            "Be kind",
        ])
        .assert()
        .success();

    // 2. Clear rules
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "update", "rust", "--clear-rules"])
        .assert()
        .success();

    // 3. Omit rules
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "update", "rust", "--description", "Updated"])
        .assert()
        .success();

    // 4. Conflict --rule + --clear-rules -> exit 2
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args([
            "community",
            "update",
            "rust",
            "--rule",
            "One",
            "--clear-rules",
        ])
        .assert()
        .code(2);

    // 5. Validation: >10 rules -> exit 8
    let mut too_many = vec![
        "community".to_string(),
        "update".to_string(),
        "rust".to_string(),
    ];
    for i in 1..=11 {
        too_many.push("--rule".to_string());
        too_many.push(format!("Rule {i}"));
    }
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(&too_many)
        .assert()
        .code(8)
        .stderr(predicate::str::contains("At most 10 community rules"));

    // 6. Validation: title >100 chars -> exit 8
    let long_title = "t".repeat(101);
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "update", "rust", "--rule", &long_title])
        .assert()
        .code(8)
        .stderr(predicate::str::contains("1-100 characters"));

    // 7. Validation: description >500 chars -> exit 8
    let long_desc = format!("Title::{}", "d".repeat(501));
    Command::cargo_bin("actos")
        .unwrap()
        .env("ACTOS_CONFIG", tmp_config.path())
        .env("ACTOS_API_URL", mock_server.uri())
        .env("ACTOS_API_KEY", "actos_test_key")
        .args(["community", "update", "rust", "--rule", &long_desc])
        .assert()
        .code(8)
        .stderr(predicate::str::contains("at most 500 characters"));

    let requests = mock_server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);

    let req1: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(
        req1,
        serde_json::json!({
            "rules": [
                {"title": "No spam", "description": "Keep posts relevant."},
                {"title": "Be kind", "description": null}
            ]
        })
    );

    let req2: serde_json::Value = serde_json::from_slice(&requests[1].body).unwrap();
    assert_eq!(req2, serde_json::json!({ "rules": [] }));

    let req3: serde_json::Value = serde_json::from_slice(&requests[2].body).unwrap();
    assert_eq!(req3, serde_json::json!({ "description": "Updated" }));
    assert!(req3.get("rules").is_none());
}
