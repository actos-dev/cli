use std::path::Path;

use crate::error::CliError;

/// Maximum size accepted for an image that travels with a post, a comment,
/// an avatar, or a banner. The server enforces its own limit too; this is only
/// a friendly client-side check that avoids sending an obviously oversized body.
pub const MAX_UPLOAD_BYTES: u64 = 8 * 1024 * 1024; // 8 MB

/// Maximum number of images accepted on a single post or comment.
pub const MAX_ATTACHMENTS: usize = 4;

/// Splits `--remove-attachment` values on commas and ASCII whitespace, trimming
/// entries and discarding empties (matching `--tag` parsing).
#[must_use]
pub fn split_attachment_ids(values: &[String]) -> Vec<String> {
    values
        .iter()
        .flat_map(|v| v.split([',', ' ', '\t', '\n']))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect()
}

/// Parses `--remove-attachment` arguments, rejecting non-empty flags that yield
/// no valid IDs.
pub fn parse_remove_attachments(values: &[String]) -> Result<Vec<String>, CliError> {
    if values.is_empty() {
        return Ok(Vec::new());
    }
    let parsed = split_attachment_ids(values);
    if parsed.is_empty() {
        return Err(CliError::Usage(
            "No valid attachment IDs provided for '--remove-attachment'.".to_string(),
        ));
    }
    Ok(parsed)
}

/// Validates attachment count (`MAX_ATTACHMENTS`) and loads each image file.
pub fn load_images(paths: &[String], target: &str) -> Result<Vec<actos_sdk::FileUpload>, CliError> {
    if paths.len() > MAX_ATTACHMENTS {
        return Err(CliError::Validation(format!(
            "At most {MAX_ATTACHMENTS} image attachments are allowed per {target} (got {}).",
            paths.len()
        )));
    }
    paths.iter().map(|path| load_image(path)).collect()
}

/// Prints a human-readable attachment list. When `show_empty` is true, prints
/// `Attachments: none` if there are no remaining attachments.
pub fn print_attachments_summary(
    attachments: Option<&[actos_sdk::actos_types::upload::UploadResponse]>,
    show_empty: bool,
) {
    match attachments {
        Some(list) if !list.is_empty() => {
            println!("Attachments ({}):", list.len());
            for att in list {
                println!("  - {} ({})", att.url, att.id);
            }
        }
        _ if show_empty => {
            println!("Attachments: none");
        }
        _ => {}
    }
}

/// Validates an image path and wraps it as the SDK's [`actos_sdk::FileUpload`].
///
/// There is no standalone upload endpoint any more (REFACTOR.md §4): an image
/// is only ever created as a side effect of the content, avatar, or banner
/// request that carries it. The returned value is fed straight into the SDK
/// builder (`.attach(..)`/`.files(..)`, `upload_avatar`, or `upload_banner`),
/// which sends one multipart request.
pub fn load_image(path_str: &str) -> Result<actos_sdk::FileUpload, CliError> {
    let path = Path::new(path_str);
    if !path.is_file() {
        return Err(CliError::Validation(format!(
            "File '{path_str}' does not exist or is not a regular file"
        )));
    }

    let metadata = std::fs::metadata(path).map_err(|e| {
        CliError::Io(format!(
            "Failed to read file metadata for '{path_str}': {e}"
        ))
    })?;

    if metadata.len() > MAX_UPLOAD_BYTES {
        return Err(CliError::Validation(format!(
            "File size exceeds maximum allowed limit of 8 MB (actual: {} bytes)",
            metadata.len()
        )));
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default();

    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => {
            return Err(CliError::Validation(format!(
                "Unsupported file extension '{ext}'. Supported: jpeg, png, gif, webp"
            )));
        }
    };

    let upload = actos_sdk::FileUpload::from_path(path)
        .map_err(|e| CliError::Io(format!("Failed to read file '{path_str}': {e}")))?;

    Ok(upload.content_type(mime))
}
