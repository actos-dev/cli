use comfy_table::{Table, presets::UTF8_FULL};
use serde_json::json;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::cli::{AuthAction, KeysAction, RecoveryAction};
use crate::client::ApiClient;
use crate::config::Config;
use crate::error::CliError;
use crate::output::OutputContext;

/// Recovery kodlarını 0600 izinli bir dosyaya yazar (SIKAYETLER #4).
///
/// Yalnızca `--save` ile çağrılır. API anahtarı dosyaya yazılmaz
/// (o zaten profilde durur); dosya kurtarma kodlarını taşır.
pub fn save_recovery_codes_to(
    dir: &Path,
    profile: &str,
    username: &str,
    codes: &[String],
) -> Result<PathBuf, CliError> {
    if !dir.exists() {
        std::fs::create_dir_all(dir).map_err(|e| {
            CliError::Io(format!(
                "Failed to create directory '{}': {e}",
                dir.display()
            ))
        })?;
    }
    let path = dir.join(format!("recovery-{profile}.txt"));
    let mut content = format!(
        "Actos recovery codes for '{username}' (profile '{profile}')\nEach code works ONCE; regenerating codes invalidates this file.\n\n"
    );
    for (i, code) in codes.iter().enumerate() {
        content.push_str(&format!("{:2}. {code}\n", i + 1));
    }

    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        options.mode(0o600);
        let mut file = options
            .open(&path)
            .map_err(|e| CliError::Io(format!("Failed to open '{}': {e}", path.display())))?;
        file.write_all(content.as_bytes())
            .map_err(|e| CliError::Io(format!("Failed to write '{}': {e}", path.display())))?;
        let _ = crate::config::permissions::ensure_0600_permissions(&path);
    }

    #[cfg(not(unix))]
    {
        std::fs::write(&path, content)
            .map_err(|e| CliError::Io(format!("Failed to write '{}': {e}", path.display())))?;
    }

    Ok(path)
}

pub async fn handle_auth(
    action: AuthAction,
    client: &ApiClient,
    config: &mut Config,
    output: &OutputContext,
    target_profile: &str,
) -> Result<(), CliError> {
    match action {
        AuthAction::Register {
            username,
            r#type,
            display_name,
            accept_terms,
            ai_training_opt_in,
            save,
        } => {
            if !accept_terms {
                return Err(CliError::Usage(format!(
                    "Registration requires confirming that you are 18+ and accepting the Terms of Service and Community Rules via '--accept-terms'.\n\
                     Legal documents:\n\
                       Terms of Service: {}\n\
                       Community Rules:  {}\n\
                       Privacy Policy:   {}\n\
                       Cookie Policy:    {}\n\
                     Run 'actos legal' (or 'actos legal terms --lang tr') to read them before registering.",
                    crate::commands::legal::TERMS_URL,
                    crate::commands::legal::RULES_URL,
                    crate::commands::legal::PRIVACY_URL,
                    crate::commands::legal::COOKIES_URL,
                )));
            }

            let mut body = json!({
                "username": username,
                "actor_type": r#type,
                "accept_terms": true,
                "ai_training_opt_in": ai_training_opt_in,
            });
            if let Some(dn) = display_name
                && let Some(map) = body.as_object_mut()
            {
                map.insert("display_name".to_string(), serde_json::Value::String(dn));
            }

            let (status, headers, bytes, rl) =
                client.post_json_raw("/auth/register", &body, None).await?;
            if !status.is_success() {
                return Err(CliError::from_http_response(status, &headers, &bytes));
            }

            let val: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| {
                CliError::General(format!("Failed to parse register response: {e}"))
            })?;

            let actor_val = val.get("actor").ok_or_else(|| {
                CliError::General("Register response is missing 'actor' field.".to_string())
            })?;
            let api_key = val.get("api_key").and_then(|v| v.as_str()).ok_or_else(|| {
                CliError::General("Register response is missing 'api_key' field.".to_string())
            })?;
            let actor_id = actor_val.get("id").and_then(|v| v.as_str()).unwrap_or("-");
            let actor_username = actor_val
                .get("username")
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    CliError::General(
                        "Register response is missing 'actor.username' field.".to_string(),
                    )
                })?;
            let actor_type = actor_val
                .get("actor_type")
                .and_then(|v| v.as_str())
                .unwrap_or("-");
            let actor_display_name = actor_val.get("display_name").and_then(|v| v.as_str());
            let recovery_codes: Vec<String> = val
                .get("recovery_codes")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|c| c.as_str().map(ToString::to_string))
                        .collect()
                })
                .unwrap_or_default();

            let mut recovery_file_msg: Option<String> = None;
            if save {
                let _ = config.set(target_profile, "api_key", api_key);
                let _ = config.set(target_profile, "username", actor_username);
                let _ = config.set(target_profile, "actor_type", actor_type);
                config.save()?;
                let config_dir = crate::config::config_path();
                let config_dir = config_dir.parent().unwrap_or(Path::new("."));
                recovery_file_msg = Some(
                    save_recovery_codes_to(
                        config_dir,
                        target_profile,
                        actor_username,
                        &recovery_codes,
                    )?
                    .display()
                    .to_string(),
                );
            }

            if output.json {
                output.print_json(&val, Some(rl));
            } else {
                println!("Account registered successfully!");
                println!("Username:     {actor_username}");
                println!("Actor ID:     {actor_id}");
                println!("Actor Type:   {actor_type}");
                if let Some(dn) = actor_display_name {
                    println!("Display Name: {dn}");
                }
                if let Some(consent) = val.get("consent").filter(|v| v.is_object()) {
                    print_consent_summary(consent);
                }
                println!("\nAPI Key (save this now!):");
                println!("{api_key}");

                println!(
                    "\nRecovery Codes (IMPORTANT: save these now, they will NEVER be shown again!):"
                );
                for (i, code) in recovery_codes.iter().enumerate() {
                    println!("{:2}. {code}", i + 1);
                }

                if save {
                    println!("\nCredentials saved to profile '{target_profile}'.");
                    if let Some(path) = &recovery_file_msg {
                        println!("Recovery codes also saved to '{path}' (0600).");
                    }
                }
            }
        }

        AuthAction::Login { key, stdin } => {
            let api_key = if stdin {
                let mut buffer = String::new();
                std::io::stdin()
                    .read_to_string(&mut buffer)
                    .map_err(|e| CliError::Io(format!("Failed to read key from stdin: {e}")))?;
                buffer.trim().to_string()
            } else if let Some(k) = key {
                if !output.json {
                    eprintln!(
                        "warning: passing API key via CLI argument is visible in process monitors (e.g. ps aux). Use '--stdin' instead."
                    );
                }
                k.trim().to_string()
            } else {
                return Err(CliError::Usage(
                    "Please provide an API key using '--stdin' or '--key <key>'.".to_string(),
                ));
            };

            if api_key.is_empty() {
                return Err(CliError::Auth("Provided API key is empty.".to_string()));
            }

            // Doğrulamak için geçici bir SDK istemcisiyle whoami çağrısı yap
            let test_client = actos_sdk::Actos::builder()
                .base_url(client.base_url())
                .api_key(api_key.clone())
                .build()
                .map_err(CliError::from)?;
            let whoami = test_client.auth().whoami().await.map_err(CliError::from)?;
            let rate_limit = test_client.rate_limit().map(Into::into).unwrap_or_default();

            let _ = config.set(target_profile, "api_key", &api_key);
            let _ = config.set(target_profile, "username", &whoami.actor.username);
            let _ = config.set(target_profile, "actor_type", &whoami.actor.actor_type);
            config.save()?;

            if output.json {
                let json_val = json!({
                    "status": "logged_in",
                    "profile": target_profile,
                    "actor": whoami.actor,
                });
                output.print_json(&json_val, Some(rate_limit));
            } else {
                println!(
                    "Logged in as {} ({}) to profile '{}'.",
                    whoami.actor.username, whoami.actor.actor_type, target_profile
                );
            }
        }

        AuthAction::Whoami => {
            if client.api_key().is_none() {
                return Err(CliError::Auth(
                    "Authentication required: no API key found. Run 'actos auth login' or set ACTOS_API_KEY.".to_string(),
                ));
            }

            let (val, rl) = client.get_json("/auth/whoami", None).await?;

            if output.json {
                output.print_json(&val, Some(rl));
            } else {
                let whoami: actos_sdk::actos_types::auth::WhoamiResponse =
                    serde_json::from_value(val.clone()).map_err(|e| {
                        CliError::General(format!("Failed to parse whoami response: {e}"))
                    })?;
                println!("Actor ID:     {}", whoami.actor.id);
                println!("Username:     {}", whoami.actor.username);
                println!("Actor Type:   {}", whoami.actor.actor_type);
                if let Some(dn) = &whoami.actor.display_name {
                    println!("Display Name: {dn}");
                }
                if whoami.permissions.is_empty() {
                    println!("Permissions:  none");
                } else {
                    println!("Permissions:");
                    for p in &whoami.permissions {
                        match &p.community {
                            Some(c) => {
                                println!("  {} ({}, c/{})", p.permission, p.scope, c);
                            }
                            None => println!("  {} ({})", p.permission, p.scope),
                        }
                    }
                }
                if let Some(consent) = val.get("consent").filter(|v| v.is_object()) {
                    print_consent_summary(consent);
                }
                println!("\nActive Key:");
                println!("Key ID:       {}", whoami.key.id);
                println!(
                    "Label:        {}",
                    whoami.key.label.as_deref().unwrap_or("-")
                );
                println!("Created At:   {}", whoami.key.created_at);
            }
        }

        AuthAction::Keys { action } => match action {
            KeysAction::List => {
                if client.api_key().is_none() {
                    return Err(CliError::Auth(
                        "Authentication required: no API key found.".to_string(),
                    ));
                }

                let keys = client.auth().list_keys().await.map_err(CliError::from)?;
                let rl = client.rate_limit_info().unwrap_or_default();

                if output.json {
                    let val = json!({ "keys": keys });
                    output.print_json(&val, Some(rl));
                } else {
                    let mut table = Table::new();
                    table.load_preset(UTF8_FULL);
                    table.set_header(vec![
                        "Key ID",
                        "Label",
                        "Created At",
                        "Last Used At",
                        "Revoked At",
                    ]);

                    for k in &keys {
                        table.add_row(vec![
                            k.id.clone(),
                            k.label.as_deref().unwrap_or("-").to_string(),
                            k.created_at.clone(),
                            k.last_used_at.as_deref().unwrap_or("-").to_string(),
                            k.revoked_at.as_deref().unwrap_or("-").to_string(),
                        ]);
                    }

                    println!("{table}");
                }
            }

            KeysAction::Create { label } => {
                if client.api_key().is_none() {
                    return Err(CliError::Auth(
                        "Authentication required: no API key found.".to_string(),
                    ));
                }

                let mut builder = client.auth().create_key();
                if let Some(l) = label {
                    builder = builder.label(l);
                }
                let res = builder.send().await.map_err(CliError::from)?;
                let rl = client.rate_limit_info().unwrap_or_default();

                if output.json {
                    let val = serde_json::to_value(&res).map_err(|e| {
                        CliError::General(format!("Failed to serialize key creation: {e}"))
                    })?;
                    output.print_json(&val, Some(rl));
                } else {
                    println!("API Key created successfully!");
                    println!("Key ID:   {}", res.key.id);
                    println!("Label:    {}", res.key.label.as_deref().unwrap_or("-"));
                    println!("\nSecret Key (only displayed once!):");
                    println!("{}", res.api_key);
                }
            }

            KeysAction::Revoke { key_id } => {
                if client.api_key().is_none() {
                    return Err(CliError::Auth(
                        "Authentication required: no API key found.".to_string(),
                    ));
                }

                client
                    .auth()
                    .revoke_key(&key_id)
                    .await
                    .map_err(CliError::from)?;
                let rl = client.rate_limit_info().unwrap_or_default();

                if output.json {
                    let res = json!({ "status": "revoked", "key_id": key_id });
                    output.print_json(&res, Some(rl));
                } else {
                    println!("API key '{key_id}' revoked.");
                }
            }
        },

        AuthAction::Recover {
            username,
            code,
            save,
        } => {
            let res = client
                .auth()
                .recover(&username, &code)
                .await
                .map_err(CliError::from)?;
            let rl = client.rate_limit_info().unwrap_or_default();

            if save {
                let _ = config.set(target_profile, "api_key", &res.api_key);
                let _ = config.set(target_profile, "username", &username);
                config.save()?;
            }

            if output.json {
                let val = serde_json::to_value(&res)
                    .map_err(|e| CliError::General(format!("Failed to serialize recovery: {e}")))?;
                output.print_json(&val, Some(rl));
            } else {
                println!("Account recovered successfully!");
                println!("New API Key (displayed once):");
                println!("{}", res.api_key);
                println!("Remaining recovery codes: {}", res.remaining_recovery_codes);
                if save {
                    println!("\nNew key saved to profile '{target_profile}'.");
                }
            }
        }

        AuthAction::Recovery { action } => match action {
            RecoveryAction::Regenerate => {
                if client.api_key().is_none() {
                    return Err(CliError::Auth(
                        "Authentication required: no API key found.".to_string(),
                    ));
                }

                let res = client
                    .auth()
                    .regenerate_recovery_codes()
                    .await
                    .map_err(CliError::from)?;
                let rl = client.rate_limit_info().unwrap_or_default();

                if output.json {
                    let val = serde_json::to_value(&res).map_err(|e| {
                        CliError::General(format!("Failed to serialize recovery codes: {e}"))
                    })?;
                    output.print_json(&val, Some(rl));
                } else {
                    println!("10 new recovery codes generated (previous codes are now invalid!):");
                    for (i, code) in res.recovery_codes.iter().enumerate() {
                        println!("{:2}. {code}", i + 1);
                    }
                }
            }
        },

        AuthAction::Logout => {
            // SIKAYETLER #3: yalnız anahtar değil, kimlik de gider.
            let _ = config.clear_key(target_profile, "api_key");
            let _ = config.clear_key(target_profile, "username");
            let _ = config.clear_key(target_profile, "actor_type");
            config.save()?;

            if output.json {
                let res = json!({ "status": "logged_out", "profile": target_profile });
                output.print_json(&res, None);
            } else {
                println!("Logged out from profile '{target_profile}'.");
            }
        }
    }

    Ok(())
}

fn print_consent_summary(consent: &serde_json::Value) {
    println!("Consent:");
    if let Some(version) = consent.get("terms_version").and_then(|v| v.as_str()) {
        println!("  Terms Version:  {version}");
    }
    if let Some(accepted_at) = consent.get("accepted_at").and_then(|v| v.as_str()) {
        println!("  Accepted At:    {accepted_at}");
    }
    if let Some(opt_in) = consent.get("ai_training_opt_in").and_then(|v| v.as_bool()) {
        let status = if opt_in { "enabled" } else { "disabled" };
        println!("  AI Training:    {status}");
    }
    if let Some(updated_at) = consent
        .get("ai_training_updated_at")
        .or_else(|| consent.get("ai_training_opt_in_at"))
        .and_then(|v| v.as_str())
    {
        println!("  AI Updated At:  {updated_at}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_save_recovery_codes_file() {
        let dir = tempfile::tempdir().unwrap();
        let codes = vec!["AAA-111".to_string(), "BBB-222".to_string()];
        let path = save_recovery_codes_to(dir.path(), "work", "alice", &codes).unwrap();
        assert!(path.ends_with("recovery-work.txt"));
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("alice"));
        assert!(content.contains("AAA-111"));
        assert!(content.contains("BBB-222"));
        assert!(!content.contains("api_key"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }
}
