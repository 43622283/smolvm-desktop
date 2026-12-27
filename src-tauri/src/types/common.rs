use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortMapping {
    pub host: u16,
    pub guest: u16,
    #[serde(default = "default_protocol")]
    pub protocol: String,
}

fn default_protocol() -> String {
    "tcp".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EnvVar {
    pub key: String,
    pub value: String,
}

/// A volume mount / shared folder passed to `--volume` (and reported by
/// `machine ls --json` under `shared_folders`).
///
/// smolvm accepts `HOST:GUEST[:ro|rw|staged]`, an S3-compatible remote
/// (`s3://bucket/prefix:GUEST[:ro]`), a named volume (`NAME:GUEST`), or a
/// guest/container path alone. `mode` is the explicit mode reported by
/// `shared_folders` (`ro` | `rw` | `staged`); `readonly` is kept for the
/// create form and backwards compatibility.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VolumeMount {
    #[serde(default)]
    pub host_path: String,
    #[serde(default)]
    pub guest_path: String,
    #[serde(default)]
    pub readonly: bool,
    /// Explicit mode: "ro" | "rw" | "staged". When absent, `readonly`
    /// selects between `:ro` and the default (`rw`).
    #[serde(default)]
    pub mode: Option<String>,
}

impl VolumeMount {
    /// Effective mode string: explicit `mode` wins, then `readonly`.
    pub fn effective_mode(&self) -> &str {
        match self.mode.as_deref().map(str::trim) {
            Some("ro") => "ro",
            Some("staged") => "staged",
            Some("rw") => "rw",
            _ if self.readonly => "ro",
            _ => "rw",
        }
    }
}
