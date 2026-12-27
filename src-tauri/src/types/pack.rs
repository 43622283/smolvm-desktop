use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pack {
    /// Filesystem path to the `.smolmachine` artifact (stub, sidecar, or
    /// single-file executable), or registry reference when produced from
    /// `pack inspect <ref> --json`.
    pub path: String,
    /// Display name derived from metadata or the file stem.
    pub name: String,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub created: Option<String>,
    #[serde(default)]
    pub digest: Option<String>,
    /// Kind of local artifact: "stub" (binary with a `.smolmachine` sidecar),
    /// "sidecar" (the `.smolmachine` blob itself), "single-file" (standalone
    /// executable), "checkpoint", or "registry".
    #[serde(default)]
    pub kind: Option<String>,
    /// Path to the sidecar file for a stub, when one exists.
    #[serde(default)]
    pub sidecar_path: Option<String>,
    /// Full manifest payload (`pack inspect --json`, or `--info` text fields
    /// for local files) for debugging / display.
    #[serde(default)]
    pub raw: serde_json::Value,
}

impl Pack {
    pub fn stub(path: &std::path::Path) -> Self {
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("pack")
            .to_string();
        let size_bytes = std::fs::metadata(path).ok().map(|m| m.len());
        Self {
            path: path.to_string_lossy().to_string(),
            name,
            size_bytes,
            image: None,
            created: None,
            digest: None,
            kind: Some("stub".to_string()),
            sidecar_path: None,
            raw: serde_json::Value::Null,
        }
    }

    pub fn from_inspect(path: &str, raw: serde_json::Value) -> Self {
        let pick = |k: &str| raw.get(k).and_then(|v| v.as_str()).map(|s| s.to_string());
        let name = pick("name").unwrap_or_else(|| {
            std::path::Path::new(path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("pack")
                .to_string()
        });
        let size_bytes = raw
            .get("size")
            .and_then(|v| v.as_u64())
            .or_else(|| raw.get("layer_size").and_then(|v| v.as_u64()))
            .or_else(|| std::fs::metadata(path).ok().map(|m| m.len()));
        Self {
            path: path.to_string(),
            name,
            size_bytes,
            image: pick("image"),
            created: pick("created"),
            digest: pick("digest")
                .or_else(|| pick("layer_digest"))
                .filter(|d| d != "unknown"),
            kind: Some("registry".to_string()),
            sidecar_path: None,
            raw,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CreatePackOpts {
    /// Path to a smolfile to build from.
    #[serde(default)]
    pub smolfile: Option<String>,
    /// Name of a stopped VM to snapshot. Maps to `--from-vm`.
    #[serde(default)]
    pub from_vm: Option<String>,
    /// OCI image reference. Maps to `--image`.
    #[serde(default)]
    pub image: Option<String>,
    /// Output `.smolmachine` path. Required by smolvm.
    #[serde(default)]
    pub output: Option<String>,
    #[serde(default)]
    pub cpus: Option<u32>,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub storage_gib: Option<u32>,
    #[serde(default)]
    pub oci_platform: Option<String>,
    #[serde(default)]
    pub entrypoint: Option<String>,
    #[serde(default)]
    pub single_file: bool,
    #[serde(default)]
    pub no_sign: bool,
    #[serde(default)]
    pub include_workspace: bool,
    /// `copy` or `none` for named volumes (`--volumes`).
    #[serde(default)]
    pub volumes: Option<String>,
    #[serde(default)]
    pub gpu: bool,
    #[serde(default)]
    pub staging_dir: Option<String>,
    #[serde(default)]
    pub dns: Option<String>,
    #[serde(default)]
    pub proxy: Option<String>,
    #[serde(default)]
    pub no_proxy: Option<String>,
    #[serde(default)]
    pub rebase_from_image: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RunPackOpts {
    #[serde(default)]
    pub network: bool,
    #[serde(default)]
    pub info: bool,
    #[serde(default)]
    pub debug: bool,
    #[serde(default)]
    pub force_extract: bool,
    #[serde(default)]
    pub interactive: bool,
    #[serde(default)]
    pub tty: bool,
    #[serde(default)]
    pub timeout: Option<String>,
    #[serde(default)]
    pub workdir: Option<String>,
    #[serde(default)]
    pub user: Option<String>,
    #[serde(default)]
    pub env: Vec<String>,
    #[serde(default)]
    pub volumes: Vec<String>,
    #[serde(default)]
    pub ports: Vec<String>,
    #[serde(default)]
    pub dns: Option<String>,
    #[serde(default)]
    pub dns_options: Vec<String>,
    #[serde(default)]
    pub ssh_agent: bool,
    #[serde(default)]
    pub cpus: Option<u32>,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub storage_gib: Option<u32>,
    #[serde(default)]
    pub overlay_gib: Option<u32>,
    #[serde(default)]
    pub block_io: Option<String>,
    #[serde(default)]
    pub allow_system_mounts: bool,
    /// `--net-backend tsi|virtio-net|host`.
    #[serde(default)]
    pub net_backend: Option<String>,
    #[serde(default)]
    pub cuda: bool,
    #[serde(default)]
    pub auto_graph: bool,
    /// Workload command arguments passed after options.
    #[serde(default)]
    pub command: Vec<String>,
}
