//! Commands wrapping `smolvm pack …`.
//!
//! A pack is a portable VM artifact: by default a launcher stub at `--output`
//! plus a `.smolmachine` sidecar appended to the stub's path (or a single
//! standalone executable with `pack create --single-file`). `pack list --json`
//! lists artifacts in smolvm's registry blob cache; we also scan a couple of
//! conventional local pack directories for `.smolmachine` files.
//!
//! Flag spellings verified against smolvm 1.45.13.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::smolvm::cli;
use crate::types::{CreatePackOpts, Pack, RunPackOpts};

/// List cached registry artifacts (`smolvm pack list --json`) plus packs found
/// in a couple of conventional local directories.
#[tauri::command]
pub async fn list_packs() -> Result<Vec<Pack>, String> {
    let mut out: Vec<Pack> = Vec::new();

    let json = cli::run_checked(&["pack", "list", "--json"]).await?;
    let trimmed = json.trim();
    if !trimmed.is_empty() {
        if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(trimmed) {
            for item in &items {
                if let Some(pack) = pack_from_cached(item) {
                    out.push(pack);
                }
            }
        }
    }

    // Local pack scan (smolvm has no canonical local-pack index; users save to
    // arbitrary paths). A pack stub is paired with `<stub>.smolmachine`.
    let mut seen: std::collections::HashSet<String> =
        out.iter().map(|p| p.path.clone()).collect();
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = home_dir() {
        dirs.push(home.join(".smolvm").join("packs"));
        dirs.push(home.join("Documents").join("smolvm-packs"));
    }
    for d in &dirs {
        let Ok(entries) = std::fs::read_dir(d) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !name.to_ascii_lowercase().ends_with(".smolmachine") {
                continue;
            }
            // `<stub>.smolmachine` has a sibling stub at the path without the
            // suffix; a bare sidecar does not.
            let sidecar = p.clone();
            let sidecar_str = sidecar.to_string_lossy().to_string();
            let stub_str = sidecar_str
                .strip_suffix(".smolmachine")
                .unwrap_or(&sidecar_str)
                .to_string();
            let stub = PathBuf::from(&stub_str);
            let pack = if stub.is_file() {
                let mut pack = local_pack(&stub);
                pack.sidecar_path = Some(sidecar.to_string_lossy().to_string());
                pack
            } else {
                let mut pack = local_pack(&sidecar);
                pack.sidecar_path = Some(sidecar.to_string_lossy().to_string());
                pack
            };
            if seen.insert(pack.path.clone()) {
                out.push(pack);
            }
        }
    }

    Ok(out)
}

fn pack_from_cached(v: &Value) -> Option<Pack> {
    let obj = v.as_object()?;
    let path = obj.get("path").and_then(Value::as_str)?.to_string();
    let digest = obj
        .get("digest")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let size_bytes = obj.get("size").and_then(Value::as_u64);
    let refs = obj.get("refs").and_then(Value::as_array);
    let first = refs.and_then(|r| r.first());
    let reference_from = |item: &Value| -> Option<String> {
        let o = item.as_object()?;
        let registry = o.get("registry").and_then(Value::as_str)?;
        let repository = o.get("repository").and_then(Value::as_str)?;
        let reference = o.get("reference").and_then(Value::as_str).unwrap_or("latest");
        Some(format!("{registry}/{repository}:{reference}"))
    };
    let image = first.and_then(reference_from);
    let name = image
        .clone()
        .or_else(|| {
            Path::new(&path)
                .file_stem()
                .and_then(|s| s.to_str())
                .map(ToString::to_string)
        })
        .unwrap_or_else(|| "pack".to_string());
    let created = first
        .and_then(|r| r.get("pulled_at"))
        .and_then(Value::as_u64)
        .map(format_unix_seconds);
    let sidecar_path = path.ends_with(".smolmachine").then(|| path.clone());
    Some(Pack {
        path,
        name,
        size_bytes,
        image,
        created,
        digest,
        kind: Some("cached".to_string()),
        sidecar_path,
        raw: v.clone(),
    })
}

/// Build a metadata-only `Pack` for a local file/directory path.
fn local_pack(path: &Path) -> Pack {
    let s = path.to_string_lossy().to_string();
    let meta = std::fs::metadata(path).ok();
    let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
    let sidecar = format!("{s}.smolmachine");
    let sidecar_exists = Path::new(&sidecar).is_file();
    let (kind, sidecar_path, size_path) = if is_dir {
        ("checkpoint", None, s.clone())
    } else if s.ends_with(".smolmachine") {
        ("sidecar", Some(s.clone()), s.clone())
    } else if sidecar_exists {
        ("stub", Some(sidecar.clone()), sidecar)
    } else {
        ("single-file", None, s.clone())
    };
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("pack")
        .to_string();
    let size_bytes = std::fs::metadata(&size_path).ok().map(|m| m.len());
    Pack {
        path: s,
        name,
        size_bytes,
        image: None,
        created: None,
        digest: None,
        kind: Some(kind.to_string()),
        sidecar_path,
        raw: Value::Null,
    }
}

/// True if `path` looks like a `.smolmachine` sidecar file (or a pack stub
/// whose sibling sidecar exists). Retained for callers that previously used
/// this helper to filter local pack files.
pub fn is_pack_binary(path: &Path) -> bool {
    let s = path.to_string_lossy();
    if s.to_ascii_lowercase().ends_with(".smolmachine") {
        return path.is_file();
    }
    Path::new(&format!("{s}.smolmachine")).is_file()
}

/// Resolve a pack/checkpoint input for `machine create/run --from`.
///
/// - A directory (stored checkpoint) or `.smolmachine` sidecar / `.smolcheckpoint`
///   is passed through unchanged.
/// - A pack stub path gets its sibling `<path>.smolmachine` sidecar.
/// - A single-file pack executable is not accepted by `--from` (run it directly
///   instead), so fail with a clear message rather than letting smolvm report a
///   footer checksum mismatch.
pub fn resolve_pack_source(path: &str) -> Result<String, String> {
    let path = path.trim();
    if path.is_empty() {
        return Err("pack source path is empty".to_string());
    }
    let p = Path::new(path);
    if p.is_dir() {
        return Ok(path.to_string());
    }
    if path.ends_with(".smolmachine") || path.ends_with(".smolcheckpoint") {
        return Ok(path.to_string());
    }
    let sidecar = format!("{path}.smolmachine");
    if Path::new(&sidecar).is_file() {
        return Ok(sidecar);
    }
    if !p.exists() {
        // Let smolvm produce the canonical "file not found" error.
        return Ok(path.to_string());
    }
    Err(format!(
        "`{path}` has no `.smolmachine` sidecar — `machine create/run --from` needs a .smolmachine sidecar or a stored checkpoint directory (single-file packs are standalone executables and are run directly)"
    ))
}

/// Stat a local pack file. smolvm's `pack inspect` only works on registry
/// references, so this returns filesystem metadata and classifies the artifact
/// as a stub, sidecar, single-file pack, or checkpoint directory.
#[tauri::command]
pub async fn inspect_pack(path: String) -> Result<Pack, String> {
    let p = Path::new(&path);
    if !p.exists() {
        return Err(format!("pack file not found: {path}"));
    }
    Ok(local_pack(p))
}

/// Inspect a registry artifact reference. Maps to `smolvm pack inspect <ref> --json`.
#[tauri::command]
pub async fn inspect_registry_pack(reference: String) -> Result<Pack, String> {
    let json = cli::run_checked(&["pack", "inspect", &reference, "--json"]).await?;
    let raw: Value =
        serde_json::from_str(json.trim()).map_err(|e| format!("parse pack inspect json: {e}"))?;
    Ok(Pack::from_inspect(&reference, raw))
}

#[tauri::command]
pub async fn create_pack(opts: CreatePackOpts) -> Result<String, String> {
    let args = build_create_pack_args(&opts);
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = cli::run_checked(&arg_refs).await?;
    Ok(out.trim().to_string())
}

fn build_create_pack_args(opts: &CreatePackOpts) -> Vec<String> {
    let mut args: Vec<String> = vec!["pack".into(), "create".into()];

    if let Some(smolfile) = opts.smolfile.as_ref().and_then(trim_opt) {
        args.push("--smolfile".into());
        args.push(smolfile);
    }
    if let Some(from_vm) = opts.from_vm.as_ref().and_then(trim_opt) {
        args.push("--from-vm".into());
        args.push(from_vm);
    }
    if let Some(image) = opts.image.as_ref().and_then(trim_opt) {
        args.push("--image".into());
        args.push(image);
    }
    // `--output` is required by smolvm — let it error if missing rather than
    // guessing a default that surprises the user.
    if let Some(output) = opts.output.as_ref().and_then(trim_opt) {
        args.push("--output".into());
        args.push(output);
    }
    if let Some(cpus) = opts.cpus {
        args.push("--cpus".into());
        args.push(cpus.to_string());
    }
    if let Some(mem) = opts.memory_mb {
        args.push("--mem".into());
        args.push(mem.to_string());
    }
    if let Some(storage) = opts.storage_gib {
        args.push("--storage".into());
        args.push(storage.to_string());
    }
    if let Some(platform) = opts.oci_platform.as_ref().and_then(trim_opt) {
        args.push("--oci-platform".into());
        args.push(platform);
    }
    if let Some(entrypoint) = opts.entrypoint.as_ref().and_then(trim_opt) {
        args.push("--entrypoint".into());
        args.push(entrypoint);
    }
    if opts.single_file {
        args.push("--single-file".into());
    }
    if opts.no_sign {
        args.push("--no-sign".into());
    }
    if opts.include_workspace {
        args.push("--include-workspace".into());
    }
    if let Some(volumes) = opts.volumes.as_ref().and_then(trim_opt) {
        args.push("--volumes".into());
        args.push(volumes);
    }
    if opts.gpu {
        args.push("--gpu".into());
    }
    if let Some(staging) = opts.staging_dir.as_ref().and_then(trim_opt) {
        args.push("--staging-dir".into());
        args.push(staging);
    }
    if let Some(dns) = opts.dns.as_ref().and_then(trim_opt) {
        args.push("--dns".into());
        args.push(dns);
    }
    if let Some(proxy) = opts.proxy.as_ref().and_then(trim_opt) {
        args.push("--proxy".into());
        args.push(proxy);
    }
    if let Some(no_proxy) = opts.no_proxy.as_ref().and_then(trim_opt) {
        args.push("--no-proxy".into());
        args.push(no_proxy);
    }
    if opts.rebase_from_image {
        args.push("--rebase-from-image".into());
    }

    args
}

/// Run a packed artifact. smolvm's `pack run` runs in the foreground and
/// blocks until the workload exits — there is no detach flag.
///
/// `path` may be:
/// - a `.smolmachine` sidecar,
/// - a pack stub (its `<path>.smolmachine` sidecar is used), or
/// - a standalone single-file pack executable (invoked directly with its
///   `run` / `info` subcommands).
#[tauri::command]
pub async fn run_pack(path: String, opts: RunPackOpts) -> Result<String, String> {
    let p = Path::new(&path);
    if !p.exists() {
        return Err(format!("pack file not found: {path}"));
    }

    let sidecar = if path.ends_with(".smolmachine") {
        Some(path.clone())
    } else {
        let candidate = format!("{path}.smolmachine");
        Path::new(&candidate).is_file().then_some(candidate)
    };

    let mut args: Vec<String> = Vec::new();
    let single_file = sidecar.is_none();
    if let Some(sidecar) = sidecar {
        args.push("pack".into());
        args.push("run".into());
        args.push("--sidecar".into());
        args.push(sidecar);
    } else if opts.info {
        args.push("info".into());
    } else {
        args.push("run".into());
    }

    if opts.info {
        if !single_file {
            args.push("--info".into());
        }
    } else {
        if opts.interactive {
            args.push("-i".into());
        }
        if opts.tty {
            args.push("-t".into());
        }
        if let Some(timeout) = opts.timeout.as_ref().and_then(trim_opt) {
            args.push("--timeout".into());
            args.push(timeout);
        }
        if let Some(workdir) = opts.workdir.as_ref().and_then(trim_opt) {
            args.push("--workdir".into());
            args.push(workdir);
        }
        if let Some(user) = opts.user.as_ref().and_then(trim_opt) {
            args.push("--user".into());
            args.push(user);
        }
        for env in &opts.env {
            let t = env.trim();
            if !t.is_empty() {
                args.push("-e".into());
                args.push(t.to_string());
            }
        }
        for vol in &opts.volumes {
            let t = vol.trim();
            if !t.is_empty() {
                args.push("-v".into());
                args.push(t.to_string());
            }
        }
        if opts.allow_system_mounts {
            args.push("--allow-system-mounts".into());
        }
        for port in &opts.ports {
            let t = port.trim();
            if !t.is_empty() {
                args.push("-p".into());
                args.push(t.to_string());
            }
        }
        if opts.network {
            args.push("--net".into());
        }
        if let Some(backend) = opts.net_backend.as_ref().and_then(trim_opt) {
            args.push("--net-backend".into());
            args.push(backend);
        }
        if opts.ssh_agent {
            args.push("--ssh-agent".into());
        }
        if let Some(dns) = opts.dns.as_ref().and_then(trim_opt) {
            args.push("--dns".into());
            args.push(dns);
        }
        for opt in &opts.dns_options {
            let t = opt.trim();
            if !t.is_empty() {
                args.push("--dns-option".into());
                args.push(t.to_string());
            }
        }
        if let Some(cpus) = opts.cpus {
            args.push("--cpus".into());
            args.push(cpus.to_string());
        }
        if let Some(mem) = opts.memory_mb {
            args.push("--mem".into());
            args.push(mem.to_string());
        }
        if let Some(storage) = opts.storage_gib {
            args.push("--storage".into());
            args.push(storage.to_string());
        }
        if let Some(overlay) = opts.overlay_gib {
            args.push("--overlay".into());
            args.push(overlay.to_string());
        }
        if let Some(block_io) = opts.block_io.as_ref().and_then(trim_opt) {
            args.push("--block-io".into());
            args.push(block_io);
        }
        if opts.force_extract {
            args.push("--force-extract".into());
        }
        if opts.debug {
            args.push("--debug".into());
        }
        if opts.cuda {
            args.push("--cuda".into());
        }
        // The single-file CLI exposes --cuda but not --auto-graph.
        if opts.auto_graph && !single_file {
            args.push("--auto-graph".into());
        }
        if !opts.command.is_empty() {
            args.push("--".into());
            args.extend(opts.command.iter().cloned());
        }
    }

    if single_file {
        // Standalone pack: execute the artifact itself with its subcommand.
        let out = run_single_file(&path, &args).await?;
        return Ok(out.trim().to_string());
    }

    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = cli::run_checked(&arg_refs).await?;
    Ok(out.trim().to_string())
}

async fn run_single_file(path: &str, args: &[String]) -> Result<String, String> {
    let _guard = cli::acquire_lock().await;
    let output = tokio::process::Command::new(path)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
        .await
        .map_err(|e| format!("failed to run `{path}`: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let msg = format!("{}{}", stderr.trim(), stdout.trim());
        Err(format!("`{path} {}`: {}", args.join(" "), msg.trim()))
    }
}

#[tauri::command]
pub async fn push_pack(path: String, registry_ref: String) -> Result<String, String> {
    // Verified 1.45.13 usage: `smolvm pack push <REFERENCE> -f <PATH>`.
    let out = cli::run_checked(&["pack", "push", &registry_ref, "-f", &path]).await?;
    Ok(out.trim().to_string())
}

#[tauri::command]
pub async fn pull_pack(registry_ref: String, output: Option<String>) -> Result<String, String> {
    let mut args: Vec<String> = vec!["pack".into(), "pull".into(), registry_ref];
    if let Some(o) = output.as_ref().and_then(trim_opt) {
        args.push("-o".into());
        args.push(o);
    }
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = cli::run_checked(&arg_refs).await?;
    Ok(out.trim().to_string())
}

#[tauri::command]
pub async fn prune_packs(
    dry_run: bool,
    all: bool,
    keep: Option<u32>,
    artifact: Option<String>,
) -> Result<String, String> {
    let mut args: Vec<String> = vec!["pack".into(), "prune".into()];
    if dry_run {
        args.push("--dry-run".into());
    }
    if let Some(artifact) = artifact.as_ref().and_then(trim_opt) {
        // `--artifact` conflicts with `--keep` / `--all` in clap.
        args.push("--artifact".into());
        args.push(artifact);
    } else if all {
        args.push("--all".into());
    } else if let Some(k) = keep {
        args.push("--keep".into());
        args.push(k.to_string());
    }
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = cli::run_checked(&arg_refs).await?;
    Ok(out.trim().to_string())
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn trim_opt(s: &String) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

/// Format Unix seconds as ISO-8601 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
fn format_unix_seconds(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mth = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if mth <= 2 { y + 1 } else { y };
    format!("{year:04}-{mth:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_pack_stub_to_sidecar_and_rejects_single_file() {
        let dir = std::env::temp_dir().join(format!("smolvm-pack-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stub = dir.join("myapp");
        let sidecar = dir.join("myapp.smolmachine");
        std::fs::write(&stub, b"stub").unwrap();
        std::fs::write(&sidecar, b"sidecar").unwrap();
        assert_eq!(
            resolve_pack_source(&stub.to_string_lossy()).unwrap(),
            sidecar.to_string_lossy()
        );
        assert_eq!(
            resolve_pack_source(&sidecar.to_string_lossy()).unwrap(),
            sidecar.to_string_lossy()
        );
        // A standalone file with no sidecar is rejected for --from.
        let single = dir.join("single");
        std::fs::write(&single, b"standalone").unwrap();
        assert!(resolve_pack_source(&single.to_string_lossy()).is_err());
        // A directory checkpoint passes through.
        assert_eq!(
            resolve_pack_source(&dir.to_string_lossy()).unwrap(),
            dir.to_string_lossy()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn build_create_pack_args_covers_1_45_options() {
        let opts = CreatePackOpts {
            image: Some("alpine:latest".into()),
            output: Some("out.bin".into()),
            cpus: Some(2),
            memory_mb: Some(1024),
            storage_gib: Some(8),
            oci_platform: Some("linux/arm64".into()),
            entrypoint: Some("/app/run".into()),
            single_file: true,
            no_sign: true,
            include_workspace: true,
            volumes: Some("none".into()),
            gpu: true,
            staging_dir: Some("/tmp/stage".into()),
            dns: Some("1.1.1.1".into()),
            proxy: Some("http://proxy:3128".into()),
            no_proxy: Some("localhost,.internal".into()),
            ..Default::default()
        };
        let args = build_create_pack_args(&opts);
        for expected in [
            "--image",
            "alpine:latest",
            "--output",
            "out.bin",
            "--cpus",
            "2",
            "--mem",
            "1024",
            "--storage",
            "8",
            "--oci-platform",
            "linux/arm64",
            "--entrypoint",
            "/app/run",
            "--single-file",
            "--no-sign",
            "--include-workspace",
            "--volumes",
            "none",
            "--gpu",
            "--staging-dir",
            "/tmp/stage",
            "--dns",
            "1.1.1.1",
            "--proxy",
            "http://proxy:3128",
            "--no-proxy",
            "localhost,.internal",
        ] {
            assert!(args.iter().any(|a| a == expected), "missing {expected}: {args:?}");
        }
    }
}
