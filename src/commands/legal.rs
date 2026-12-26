use reqwest::Method;
use serde_json::{Value, json};

use crate::cli::LegalArgs;
use crate::client::ApiClient;
use crate::error::{CliError, extract_legal_links};
use crate::output::OutputContext;

pub const TERMS_URL: &str = "https://actos.com.tr/terms";
pub const RULES_URL: &str = "https://actos.com.tr/rules";
pub const PRIVACY_URL: &str = "https://actos.com.tr/privacy";
pub const COOKIES_URL: &str = "https://actos.com.tr/cookies";

pub async fn handle_legal(
    args: LegalArgs,
    client: &ApiClient,
    output: &OutputContext,
) -> Result<(), CliError> {
    let query_owned: Vec<(&str, &str)> = match args.lang.as_deref() {
        Some(lang) => vec![("lang", lang)],
        None => Vec::new(),
    };
    let query = (!query_owned.is_empty()).then_some(query_owned.as_slice());

    match args.doc {
        None => {
            let (val, rate_limit) = client.get_json("/legal", query).await?;
            if output.json {
                output.print_json(&val, Some(rate_limit));
            } else {
                println!("Actos Legal Documents");
                if let Some(version) = val.get("version").and_then(|v| v.as_str()) {
                    println!("Version:        {version}");
                }
                if let Some(effective) = val.get("effective_date").and_then(|v| v.as_str()) {
                    println!("Effective Date: {effective}");
                }
                let links = extract_legal_links(&val);
                if !links.is_empty() {
                    println!("\nDocuments:");
                    for (name, url) in links {
                        println!("  {name:<10} {url}");
                    }
                }
                println!(
                    "\nRun 'actos legal <terms|privacy|cookies|rules> [--lang tr|en]' to read a document."
                );
            }
        }
        Some(doc) => {
            let path = format!("/legal/{doc}");
            let (_status, headers, bytes, rate_limit) = client
                .execute_request(Method::GET, &path, query, None, None)
                .await?;

            let content_type = headers
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            let is_json_response = content_type.contains("application/json");
            let parsed_json: Option<Value> = if is_json_response {
                Some(serde_json::from_slice(&bytes).map_err(|e| {
                    CliError::General(format!("Failed to parse JSON response: {e}"))
                })?)
            } else {
                serde_json::from_slice::<Value>(&bytes)
                    .ok()
                    .filter(Value::is_object)
            };

            if let Some(val) = parsed_json {
                if output.json {
                    output.print_json(&val, Some(rate_limit));
                } else {
                    if let Some(title) = val.get("title").and_then(|v| v.as_str()) {
                        println!("{title}");
                    }
                    let mut meta_parts = Vec::new();
                    if let Some(v) = val.get("version").and_then(|v| v.as_str()) {
                        meta_parts.push(format!("version: {v}"));
                    }
                    if let Some(d) = val.get("effective_date").and_then(|v| v.as_str()) {
                        meta_parts.push(format!("effective: {d}"));
                    }
                    if let Some(l) = val.get("lang").and_then(|v| v.as_str()) {
                        meta_parts.push(format!("lang: {l}"));
                    }
                    if !meta_parts.is_empty() {
                        println!("({})", meta_parts.join(", "));
                        println!();
                    }

                    let body = val
                        .get("content")
                        .or_else(|| val.get("text"))
                        .or_else(|| val.get("body"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    print!("{body}");
                    if !body.is_empty() && !body.ends_with('\n') {
                        println!();
                    }
                }
            } else {
                let text = String::from_utf8_lossy(&bytes).to_string();
                if output.json {
                    let res = json!({
                        "doc": doc,
                        "lang": args.lang,
                        "content": text,
                    });
                    output.print_json(&res, Some(rate_limit));
                } else {
                    print!("{text}");
                    if !text.is_empty() && !text.ends_with('\n') {
                        println!();
                    }
                }
            }
        }
    }

    Ok(())
}
