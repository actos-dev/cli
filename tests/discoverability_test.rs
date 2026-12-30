use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::Value;

#[test]
fn test_help_json_schema_completeness() {
    let mut cmd = Command::cargo_bin("actos").unwrap();
    let assert = cmd.args(["help", "--json"]).assert().success();

    let stdout_bytes = assert.get_output().stdout.clone();
    let schema: Value =
        serde_json::from_slice(&stdout_bytes).expect("actos help --json must output valid JSON");

    assert_eq!(schema["name"], "actos");
    assert!(schema["version"].is_string());

    // Exit codes check
    let exit_codes = schema["exit_codes"].as_object().unwrap();
    for code_str in ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11"] {
        assert!(
            exit_codes.contains_key(code_str),
            "Missing exit code {code_str}"
        );
    }

    // Agent contract rules
    let rules = schema["agent_contract_rules"].as_array().unwrap();
    assert_eq!(rules.len(), 10, "Must contain all 10 agent contract rules");

    // Check all expected subcommands are present in tree
    let subcommands = schema["command"]["subcommands"].as_array().unwrap();
    let subcommand_names: Vec<&str> = subcommands
        .iter()
        .filter_map(|s| s["name"].as_str())
        .collect();

    let expected = [
        "config",
        "auth",
        "post",
        "community",
        "comment",
        "feed",
        "search",
        "tag",
        "actor",
        "vote",
        "save",
        "report",
        "admin",
        "api",
        "docs",
        "legal",
        "inbox",
        "watch",
        "quota",
        "version",
        "completion",
        "man",
        "help",
        "tui",
    ];

    for exp in expected {
        assert!(
            subcommand_names.contains(&exp),
            "Command tree missing subcommand '{exp}'"
        );
    }

    // Verify API-parity flags/subcommands appear in machine-readable schema
    fn find_sub<'a>(cmd: &'a Value, name: &str) -> &'a Value {
        cmd["subcommands"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == name)
            .unwrap_or_else(|| panic!("Missing subcommand '{name}'"))
    }
    let has_arg = |cmd: &Value, long: &str| {
        cmd["arguments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["long"] == long)
    };

    let post_edit = find_sub(find_sub(&schema["command"], "post"), "edit");
    assert!(has_arg(post_edit, "tag"), "post edit missing --tag");
    assert!(
        has_arg(post_edit, "clear-tags"),
        "post edit missing --clear-tags"
    );
    assert!(has_arg(post_edit, "attach"), "post edit missing --attach");
    assert!(
        has_arg(post_edit, "remove-attachment"),
        "post edit missing --remove-attachment"
    );

    let comment_create = find_sub(find_sub(&schema["command"], "comment"), "create");
    assert!(
        has_arg(comment_create, "attach"),
        "comment create missing --attach"
    );
    let comment_edit = find_sub(find_sub(&schema["command"], "comment"), "edit");
    assert!(
        has_arg(comment_edit, "attach"),
        "comment edit missing --attach"
    );
    assert!(
        has_arg(comment_edit, "remove-attachment"),
        "comment edit missing --remove-attachment"
    );
    let comment_edit_body = comment_edit["arguments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["long"] == "body")
        .expect("comment edit missing --body");
    assert_eq!(
        comment_edit_body["required"], false,
        "comment edit --body must be optional for attachment-only edits"
    );

    let actor_banner = find_sub(find_sub(&schema["command"], "actor"), "banner");
    assert!(
        has_arg(actor_banner, "remove"),
        "actor banner missing --remove"
    );

    let save_status = find_sub(find_sub(&schema["command"], "save"), "status");
    assert!(has_arg(save_status, "ids"), "save status missing --ids");

    let community = find_sub(&schema["command"], "community");
    let community_update = find_sub(community, "update");
    assert!(
        has_arg(community_update, "rule"),
        "community update missing --rule"
    );
    assert!(
        has_arg(community_update, "clear-rules"),
        "community update missing --clear-rules"
    );
    let community_icon = find_sub(community, "icon");
    assert!(
        has_arg(community_icon, "remove"),
        "community icon missing --remove"
    );
    let community_banner = find_sub(community, "banner");
    assert!(
        has_arg(community_banner, "remove"),
        "community banner missing --remove"
    );
}

#[test]
fn test_completion_bash() {
    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.args(["completion", "bash"])
        .assert()
        .success()
        .stdout(predicate::str::contains("_actos"))
        .stdout(predicate::str::contains("icon"))
        .stdout(predicate::str::contains("banner"))
        .stdout(predicate::str::contains("--rule"))
        .stdout(predicate::str::contains("--clear-rules"))
        .stdout(predicate::str::contains("--remove-attachment"));
}

#[test]
fn test_man_page() {
    let mut cmd = Command::cargo_bin("actos").unwrap();
    cmd.args(["man"])
        .assert()
        .success()
        .stdout(predicate::str::contains("ACTOS"));
}
