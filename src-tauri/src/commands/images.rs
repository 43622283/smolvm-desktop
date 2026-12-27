//! Cached image layers per machine.
//!
//! Wraps `smolvm machine images --name <NAME> --json` and
//! `smolvm machine prune --name <NAME> [--dry-run] [--all]`.
//!
//! Verified 1.45.13 JSON shape:
//! ```json
//! {
//!   "images": [
//!     {
//!       "reference": "alpine:latest",
//!       "digest": "sha256:…",
//!       "size": 7500000,
//!       "created": "2026-…",
//!       "architecture": "amd64",
//!       "os": "linux",
//!       "layer_count": 1,
//!       "layers": ["sha256:…"],
//!       "entrypoint": [],
//!       "cmd": [],
//!       "env": [],
//!       "workdir": null,
//!       "user": null
//!     }
//!   ],
//!   "storage": {
//!     "total_bytes": 10737418240,
//!     "used_bytes": 12345678,
//!     "layer_count": 1,
//!     "image_count": 1
//!   }
//! }
//! ```

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::smolvm::cli;

/// Storage usage summary reported alongside the cached image list.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct ImageStorage {
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub used_bytes: u64,
    #[serde(default)]
    pub layer_count: u64,
    #[serde(default)]
    pub image_count: u64,
}

/// One cached image record for a given machine.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ImageEntry {
    /// Image digest (e.g. "sha256:abc…").
    #[serde(default)]
    pub digest: Option<String>,
    /// Image reference (e.g. "alpine:latest").
    #[serde(default)]
    pub reference: Option<String>,
    /// Total image size in bytes.
    #[serde(default)]
    pub size_bytes: Option<u64>,
    /// Created / pulled timestamp (ISO 8601 string, if reported).
    #[serde(default)]
    pub created: Option<String>,
    /// Platform architecture (e.g. "amd64").
    #[serde(default)]
    pub architecture: Option<String>,
    /// Platform OS (e.g. "linux").
    #[serde(default)]
    pub os: Option<String>,
    /// Number of layers in the image.
    #[serde(default)]
    pub layer_count: Option<u64>,
    /// Layer digests in order.
    #[serde(default)]
    pub layers: Vec<String>,
    /// Raw JSON object so the UI can fall back to displaying every field.
    #[serde(default)]
    pub raw: Value,
}

/// Result of `list_machine_images`: cached images plus the machine's storage
/// usage summary.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MachineImages {
    #[serde(default)]
    pub images: Vec<ImageEntry>,
    #[serde(default)]
    pub storage: ImageStorage,
}

/// Result of `machine prune`. We keep `output` as the raw CLI text so the UI
/// can show whatever smolvm prints, and best-effort parse totals out of the
/// human-readable summary.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PruneResult {
    /// The full stdout from `machine prune`, suitable for display.
    pub output: String,
    /// True if `--dry-run` was passed.
    pub dry_run: bool,
    /// True if `--all` was passed.
    pub all: bool,
    /// Number of layers/images reported as removed/removable, if parsable.
    #[serde(default)]
    pub removed_count: Option<u64>,
    /// Total reclaimed (or reclaimable, in dry-run) bytes, if parsable.
    #[serde(default)]
    pub reclaimed_bytes: Option<u64>,
}

#[tauri::command]
pub async fn list_machine_images(name: String) -> Result<MachineImages, String> {
    let out = cli::run_checked(&["machine", "images", "--name", &name, "--json"]).await?;
    parse_machine_images(&out)
}

#[tauri::command]
pub async fn prune_machine_images(
    name: String,
    all: bool,
    dry_run: bool,
) -> Result<PruneResult, String> {
    let mut args: Vec<&str> = vec!["machine", "prune", "--name", &name];
    if dry_run {
        args.push("--dry-run");
    }
    if all {
        args.push("--all");
    }
    let out = cli::run_checked(&args).await?;
    Ok(parse_prune_output(&out, dry_run, all))
}

fn parse_machine_images(raw: &str) -> Result<MachineImages, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(MachineImages::default());
    }
    let value: Value =
        serde_json::from_str(trimmed).map_err(|e| format!("parse images json: {e}"))?;

    // Current shape is `{images: [...], storage: {...}}`.
    if let Some(obj) = value.as_object() {
        let images = obj
            .get("images")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().map(entry_from_value).collect())
            .unwrap_or_default();
        let storage = obj
            .get("storage")
            .map(storage_from_value)
            .unwrap_or_default();
        return Ok(MachineImages { images, storage });
    }

    // Tolerate a bare array from older smolvm versions.
    if let Some(arr) = value.as_array() {
        return Ok(MachineImages {
            images: arr.iter().map(entry_from_value).collect(),
            storage: ImageStorage::default(),
        });
    }

    Err("expected JSON object from `machine images --json`".to_string())
}

fn storage_from_value(v: &Value) -> ImageStorage {
    let Some(obj) = v.as_object() else {
        return ImageStorage::default();
    };
    ImageStorage {
        total_bytes: u64_field(obj, &["total_bytes", "totalBytes", "total"]).unwrap_or(0),
        used_bytes: u64_field(obj, &["used_bytes", "usedBytes", "used"]).unwrap_or(0),
        layer_count: u64_field(obj, &["layer_count", "layerCount", "layers"]).unwrap_or(0),
        image_count: u64_field(obj, &["image_count", "imageCount", "images"]).unwrap_or(0),
    }
}

fn entry_from_value(v: &Value) -> ImageEntry {
    let obj = match v.as_object() {
        Some(o) => o,
        None => {
            return ImageEntry {
                raw: v.clone(),
                ..Default::default()
            };
        }
    };

    let digest = string_field(obj, &["digest", "id", "sha", "sha256", "hash"]);
    let reference = string_field(obj, &["reference", "ref", "image", "image_ref", "imageRef"]);
    let size_bytes = u64_field(obj, &["size", "size_bytes", "sizeBytes", "bytes"]);
    let created = string_field(obj, &["created", "created_at", "createdAt", "pulled_at"]);
    let architecture = string_field(obj, &["architecture", "arch"]);
    let os = string_field(obj, &["os"]);
    let layer_count = u64_field(obj, &["layer_count", "layerCount"]);
    let layers = obj
        .get("layers")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|l| l.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_default();

    ImageEntry {
        digest,
        reference,
        size_bytes,
        created,
        architecture,
        os,
        layer_count,
        layers,
        raw: v.clone(),
    }
}

fn string_field(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(Value::as_str) {
            if !s.is_empty() {
                return Some(s.to_string());
            }
        }
    }
    None
}

fn u64_field(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<u64> {
    for k in keys {
        if let Some(n) = obj.get(*k).and_then(Value::as_u64) {
            return Some(n);
        }
        // Some CLIs emit size as a stringified number.
        if let Some(s) = obj.get(*k).and_then(Value::as_str) {
            if let Ok(n) = s.parse::<u64>() {
                return Some(n);
            }
        }
    }
    None
}

/// Best-effort scrape of numeric summary out of `machine prune` text output.
/// Verified 1.45.13 messages include:
/// - `No unreferenced layers to remove.`
/// - `Would free 1.2 MB of unreferenced layers` / `Freed 1.2 MB`
/// - `No cached images to remove.`
/// - `Would remove 2 images (3.0 MB)` / `Removed 2 images, freed 3.0 MB`
/// - `Machine 'x' is image-backed: would keep 1 cached image(s) (7.0 MB) …`
/// - `Kept 1 cached image(s) in use by machine 'x'; freed 0 B of unreferenced layers.`
fn parse_prune_output(raw: &str, dry_run: bool, all: bool) -> PruneResult {
    let mut result = PruneResult {
        output: raw.to_string(),
        dry_run,
        all,
        ..Default::default()
    };

    // If smolvm gives us a JSON object (some versions / wrappers), prefer that.
    if let Ok(v) = serde_json::from_str::<Value>(raw.trim()) {
        if let Some(obj) = v.as_object() {
            result.removed_count =
                u64_field(obj, &["removed", "removed_count", "removedCount", "count"]);
            result.reclaimed_bytes = u64_field(
                obj,
                &[
                    "reclaimed",
                    "reclaimed_bytes",
                    "reclaimedBytes",
                    "freed",
                    "freed_bytes",
                ],
            );
            return result;
        }
    }

    let text = raw.trim();
    // Summary wording varies in case across versions ("Freed …" vs "freed …"),
    // so match the prose case-insensitively (ASCII-only, byte offsets stable).
    let lower = text.to_ascii_lowercase();
    if lower.contains("no unreferenced layers") || lower.contains("no cached images") {
        result.removed_count = Some(0);
        result.reclaimed_bytes = Some(0);
        return result;
    }

    // "Would remove N images (SIZE)" / "Removed N images, freed SIZE"
    if lower.contains("removed") || lower.contains("would remove") {
        if let Some(n) = extract_number_before(text, " image") {
            result.removed_count = Some(n);
        }
    }
    // "Kept N cached image(s)" leaves all removable images in place. Only
    // meaningful for the image-backed --all path, where nothing was removed
    // from the cache (only unreferenced layers may be freed).
    if result.removed_count.is_none() && lower.contains("kept") {
        result.removed_count = Some(0);
    }

    // Prefer the "freed"/"free"/"Would free"/"Would remove ... (SIZE)" value.
    result.reclaimed_bytes = extract_size_after(text, "freed ")
        .or_else(|| extract_size_after(text, "would free "))
        .or_else(|| extract_size_after(text, "free "))
        .or_else(|| extract_size_in_parens(text));

    result
}

fn extract_number_before(text: &str, suffix: &str) -> Option<u64> {
    let idx = text.find(suffix)?;
    let prefix = &text[..idx];
    let num: String = prefix
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    num.parse().ok()
}

/// Find `marker` in `text` ignoring ASCII case. Both sides are lowercased
/// with `to_ascii_lowercase`, which never changes byte offsets, so the
/// returned index is valid in the original `text`. Markers are ASCII.
fn find_ignore_ascii(text: &str, marker: &str) -> Option<usize> {
    text.to_ascii_lowercase().find(&marker.to_ascii_lowercase())
}

fn extract_size_after(text: &str, marker: &str) -> Option<u64> {
    let idx = find_ignore_ascii(text, marker)?;
    let rest = &text[idx + marker.len()..];
    parse_leading_size(rest)
}

/// Find a leading byte size like `1.2 MB` or `512 B` at the start of `s`.
fn parse_leading_size(s: &str) -> Option<u64> {
    let s = s.trim_start();
    let mut num = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() || c == '.' {
            num.push(c);
        } else {
            break;
        }
    }
    if num.is_empty() {
        return None;
    }
    let value: f64 = num.parse().ok()?;
    let rest = s[num.len()..].trim_start();
    let unit: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    let mult = match unit.to_ascii_lowercase().as_str() {
        "b" | "" => 1.0,
        "k" | "kb" | "kib" => 1024.0,
        "m" | "mb" | "mib" => 1024.0 * 1024.0,
        "g" | "gb" | "gib" => 1024.0 * 1024.0 * 1024.0,
        "t" | "tb" | "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((value * mult).round() as u64)
}

fn extract_size_in_parens(text: &str) -> Option<u64> {
    // "... (3.0 MB)" or "(7.0 MB)"
    let open = text.find('(')?;
    let rest = &text[open + 1..];
    parse_leading_size(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_images_object_shape() {
        let raw = r#"{
          "images": [{
            "reference": "alpine:latest",
            "digest": "sha256:abc",
            "size": 7500000,
            "created": "2026-01-01T00:00:00Z",
            "architecture": "amd64",
            "os": "linux",
            "layer_count": 2,
            "layers": ["sha256:a", "sha256:b"],
            "entrypoint": [],
            "cmd": ["/bin/sh"],
            "env": [],
            "workdir": null,
            "user": null
          }],
          "storage": {"total_bytes": 10737418240, "used_bytes": 8000000, "layer_count": 2, "image_count": 1}
        }"#;
        let parsed = parse_machine_images(raw).unwrap();
        assert_eq!(parsed.images.len(), 1);
        let img = &parsed.images[0];
        assert_eq!(img.reference.as_deref(), Some("alpine:latest"));
        assert_eq!(img.digest.as_deref(), Some("sha256:abc"));
        assert_eq!(img.size_bytes, Some(7500000));
        assert_eq!(img.architecture.as_deref(), Some("amd64"));
        assert_eq!(img.os.as_deref(), Some("linux"));
        assert_eq!(img.layer_count, Some(2));
        assert_eq!(img.layers.len(), 2);
        assert_eq!(parsed.storage.total_bytes, 10737418240);
        assert_eq!(parsed.storage.used_bytes, 8000000);
        assert_eq!(parsed.storage.layer_count, 2);
        assert_eq!(parsed.storage.image_count, 1);
    }

    #[test]
    fn parses_prune_messages() {
        let r = parse_prune_output("No unreferenced layers to remove.\n", true, false);
        assert_eq!(r.removed_count, Some(0));
        assert_eq!(r.reclaimed_bytes, Some(0));

        let r = parse_prune_output("Freed 1.2 MB\n", false, false);
        assert_eq!(r.reclaimed_bytes, Some((1.2 * 1024.0 * 1024.0_f64).round() as u64));

        let r = parse_prune_output("Would remove 2 images (3.0 MB)\n  - a\n", true, true);
        assert_eq!(r.removed_count, Some(2));
        assert_eq!(r.reclaimed_bytes, Some(3 * 1024 * 1024));

        let r = parse_prune_output("Removed 2 images, freed 3.0 MB\n", false, true);
        assert_eq!(r.removed_count, Some(2));
        assert_eq!(r.reclaimed_bytes, Some(3 * 1024 * 1024));

        let r = parse_prune_output("No cached images to remove.\n", true, true);
        assert_eq!(r.removed_count, Some(0));
        assert_eq!(r.reclaimed_bytes, Some(0));

        let r = parse_prune_output(
            "Kept 1 cached image(s) in use by machine 'web'; freed 0 B of unreferenced layers.\n",
            true,
            true,
        );
        assert_eq!(r.removed_count, Some(0));
        assert_eq!(r.reclaimed_bytes, Some(0));

        // Case-insensitive prose: "Freed" / "freed" / "REMOVED".
        let r = parse_prune_output("Freed 2.5 MiB\n", false, false);
        assert_eq!(r.reclaimed_bytes, Some((2.5 * 1024.0 * 1024.0_f64).round() as u64));
        let r = parse_prune_output("REMOVED 3 images, FREED 1.0 GB\n", false, true);
        assert_eq!(r.removed_count, Some(3));
        assert_eq!(r.reclaimed_bytes, Some(1024 * 1024 * 1024));
    }
}
