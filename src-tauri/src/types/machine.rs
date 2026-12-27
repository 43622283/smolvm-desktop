use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::common::{EnvVar, PortMapping, VolumeMount};
use super::secret::{SecretRefMapping, SecretRefView};

/// Restart policy persisted into a VM's `[restart]` Smolfile section.
/// Mirrors smolvm's `RestartPolicy` enum.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum RestartPolicy {
    Never,
    Always,
    OnFailure,
    UnlessStopped,
}

impl RestartPolicy {
    pub fn as_smolfile_str(self) -> &'static str {
        match self {
            RestartPolicy::Never => "never",
            RestartPolicy::Always => "always",
            RestartPolicy::OnFailure => "on-failure",
            RestartPolicy::UnlessStopped => "unless-stopped",
        }
    }
}

/// `[restart]` section of the Smolfile we emit at create-time. Only fields
/// the user explicitly set are written; missing fields fall back to smolvm's
/// defaults.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RestartSpec {
    pub policy: RestartPolicy,
    #[serde(default)]
    pub max_retries: Option<u32>,
    #[serde(default)]
    pub max_backoff_secs: Option<u32>,
}

/// `[health]` section of the Smolfile we emit at create-time.
/// `exec` is a free-form argv (usually `["sh", "-c", "<cmd>"]` wrapped by
/// the UI). Durations are stored as integer seconds and serialized as
/// `"<N>s"` strings which `parse_duration_secs` accepts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthSpec {
    pub exec: Vec<String>,
    #[serde(default)]
    pub interval_secs: Option<u32>,
    #[serde(default)]
    pub timeout_secs: Option<u32>,
    #[serde(default)]
    pub retries: Option<u32>,
    #[serde(default)]
    pub startup_grace_secs: Option<u32>,
}

/// Machine lifecycle state as reported by `machine ls --json` / `status --json`.
/// smolvm's `RecordState` includes created, running, stopped, paused, pausing,
/// failed, unreachable and frozen. `Starting` and `Exited` are retained for
/// older versions and UI compatibility.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MachineStatus {
    Running,
    Stopped,
    Starting,
    Created,
    Paused,
    Pausing,
    Failed,
    Frozen,
    Exited,
    Unreachable,
    Unknown,
}

/// Recorded VMM exit details (`last_exit` in `machine ls --json`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LastExit {
    #[serde(default)]
    pub pid: Option<i64>,
    #[serde(default)]
    pub exited_at_unix_ms: Option<u64>,
    #[serde(default)]
    pub cause: Option<String>,
    #[serde(default)]
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub signal: Option<i32>,
    #[serde(default)]
    pub signal_name: Option<String>,
    #[serde(default)]
    pub core_dumped: Option<bool>,
    #[serde(default)]
    pub cgroup_oom_kills: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Machine {
    pub name: String,
    pub status: MachineStatus,
    /// Raw `state` string from smolvm (e.g. "running", "stopped").
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub state_reason: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    /// Creation time (ISO 8601 UTC string derived from `created_at` Unix secs).
    #[serde(default)]
    pub created: Option<String>,
    #[serde(default)]
    pub ports: Vec<PortMapping>,
    /// Count reported by smolvm (`ports` field, may include entries not in
    /// `port_mappings` on older versions).
    #[serde(default)]
    pub port_count: u32,
    #[serde(default)]
    pub cpus: Option<u32>,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub network: bool,
    #[serde(default)]
    pub pid: Option<u32>,
    /// Number of env vars configured. Sourced from `machine ls -v` text
    /// output because the JSON form omits them.
    #[serde(default)]
    pub env_count: u32,
    /// Volume mounts / shared folders. Parsed from `shared_folders` in JSON,
    /// with `machine ls -v` text as a fallback/complement.
    #[serde(default)]
    pub mounts: Vec<VolumeMount>,
    /// Count reported by smolvm (`mounts` field).
    #[serde(default)]
    pub mount_count: u32,
    // Persisted restart/health policy.
    #[serde(default)]
    pub restart_policy: Option<String>,
    #[serde(default)]
    pub restart_max_retries: Option<u32>,
    #[serde(default)]
    pub restart_count: Option<u32>,
    #[serde(default)]
    pub health_cmd: Option<String>,
    #[serde(default)]
    pub health_interval_secs: Option<u64>,
    #[serde(default)]
    pub health_timeout_secs: Option<u64>,
    #[serde(default)]
    pub health_retries: Option<u32>,
    #[serde(default)]
    pub health_startup_grace_secs: Option<u64>,
    /// Secret references persisted on the record, exposed by
    /// `machine ls --json` as `secret_refs`. Empty when absent.
    #[serde(default)]
    pub secret_refs: Vec<SecretRefView>,
    /// User labels attached with `--label KEY=VALUE`.
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
    #[serde(default)]
    pub gpu: bool,
    #[serde(default)]
    pub gpu_vram_mib: Option<u32>,
    #[serde(default)]
    pub cuda: bool,
    #[serde(default)]
    pub branchable: bool,
    #[serde(default)]
    pub ephemeral: bool,
    #[serde(default)]
    pub detached: bool,
    #[serde(default)]
    pub parent_machine: Option<String>,
    #[serde(default)]
    pub storage_gb: Option<u32>,
    #[serde(default)]
    pub overlay_gb: Option<u32>,
    #[serde(default)]
    pub block_io: Option<String>,
    #[serde(default)]
    pub disk_durability: Option<String>,
    #[serde(default)]
    pub last_exit: Option<LastExit>,
    #[serde(default)]
    pub allowed_hosts: Vec<String>,
    #[serde(default)]
    pub allowed_cidrs: Vec<String>,
    #[serde(default)]
    pub dns: Option<String>,
    #[serde(default)]
    pub dns_options: Vec<String>,
    #[serde(default)]
    pub auto_ports: Option<Value>,
    #[serde(default)]
    pub entrypoint: Vec<String>,
    #[serde(default)]
    pub cmd: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MachineInspect {
    pub name: String,
    pub raw: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MachineConfig {
    pub name: Option<String>,
    pub image: Option<String>,
    #[serde(default)]
    pub cpus: Option<u32>,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub network: bool,
    #[serde(default)]
    pub ssh_agent: bool,
    #[serde(default)]
    pub volumes: Vec<VolumeMount>,
    #[serde(default)]
    pub ports: Vec<PortMapping>,
    #[serde(default)]
    pub env: Vec<EnvVar>,
    #[serde(default)]
    pub allow_hosts: Vec<String>,
    #[serde(default)]
    pub init_commands: Vec<String>,
    #[serde(default)]
    pub workdir: Option<String>,
    #[serde(default)]
    pub gpu: Option<bool>,
    #[serde(default)]
    pub gpu_vram_mib: Option<u32>,
    /// Path to a `.smolmachine` pack (or executable stub / `.smolcheckpoint`)
    /// to import from.
    #[serde(default)]
    pub from_pack: Option<String>,
    /// With `--from <checkpoint>`: restore an earlier generation.
    #[serde(default)]
    pub at_generation: Option<String>,
    /// Path to a smolfile to materialize the machine from.
    #[serde(default)]
    pub smolfile: Option<String>,
    /// Optional restart policy authored at create time. When set (and no
    /// user Smolfile is selected), the backend generates a tiny policy-only
    /// Smolfile and appends `--smolfile <tempfile>`.
    #[serde(default)]
    pub restart: Option<RestartSpec>,
    /// Optional health-check spec authored at create time.
    #[serde(default)]
    pub health: Option<HealthSpec>,
    /// Host-resolved secret refs injected as `--secret-env`/`--secret-file`/
    /// `--secret-keychain`.
    #[serde(default)]
    pub secrets: Vec<SecretRefMapping>,
    /// Trailing workload command (passed after `--`).
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub user: Option<String>,
    #[serde(default)]
    pub storage_gib: Option<u32>,
    #[serde(default)]
    pub overlay_gib: Option<u32>,
    #[serde(default)]
    pub block_io: Option<String>,
    #[serde(default)]
    pub disk_durability: Option<String>,
    #[serde(default)]
    pub dns: Option<String>,
    #[serde(default)]
    pub dns_options: Vec<String>,
    #[serde(default)]
    pub network_name: Option<String>,
    #[serde(default)]
    pub allow_cidrs: Vec<String>,
    #[serde(default)]
    pub deny_cidrs: Vec<String>,
    #[serde(default)]
    pub allow_udp: Vec<String>,
    #[serde(default)]
    pub allow_host_patterns: Vec<String>,
    #[serde(default)]
    pub block_private: bool,
    #[serde(default)]
    pub allow_private: Vec<String>,
    #[serde(default)]
    pub enforce_sni: bool,
    #[serde(default)]
    pub auto_ports: bool,
    #[serde(default)]
    pub auto_ports_exclude: Vec<String>,
    #[serde(default)]
    pub rosetta: bool,
    #[serde(default)]
    pub nested: bool,
    #[serde(default)]
    pub no_workspace: bool,
    #[serde(default)]
    pub oci_platform: Option<String>,
    #[serde(default)]
    pub allow_system_mounts: bool,
    #[serde(default)]
    pub use_host_proxy: bool,
    #[serde(default)]
    pub trust_host_certs: bool,
    #[serde(default)]
    pub extra_ca_roots: Vec<String>,
    #[serde(default)]
    pub cuda: bool,
    #[serde(default)]
    pub auto_graph: bool,
    #[serde(default)]
    pub docker_socket: bool,
    #[serde(default)]
    pub shm_size: Option<String>,
    #[serde(default)]
    pub stop_on_exit: bool,
    #[serde(default)]
    pub stop_signal: Option<String>,
    #[serde(default)]
    pub stop_timeout: Option<u32>,
    #[serde(default)]
    pub keep_identity: bool,
    /// Labels attached with `--label KEY=VALUE`.
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
    /// `--max-image-size SIZE` (e.g. "16GiB", "512M", or a raw byte count).
    #[serde(default)]
    pub max_image_size: Option<String>,
    /// `--disk PATH[:ro]` repeatable raw host disk images / block devices.
    #[serde(default)]
    pub disk: Vec<String>,
    /// `--storage-volume NAME` persistent volume store backing the disk.
    #[serde(default)]
    pub storage_volume: Option<String>,
    /// `--volume-fs xfs|ext4` filesystem for blank volumes.
    #[serde(default)]
    pub volume_fs: Option<String>,
    /// `--volume-data-key-file PATH` encryption key for stored volumes.
    #[serde(default)]
    pub volume_data_key_file: Option<String>,
    /// `--volume-namespace NAMESPACE` tenant namespace for volumes.
    #[serde(default)]
    pub volume_namespace: Option<String>,
    /// `--volume-iops-cap N`.
    #[serde(default)]
    pub volume_iops_cap: Option<u64>,
    /// `--volume-mbps-cap N`.
    #[serde(default)]
    pub volume_mbps_cap: Option<u64>,
    /// `--cache-disk BASE:/guest/path`.
    #[serde(default)]
    pub cache_disk: Option<String>,
    /// `--net-backend tsi|virtio-net|host`.
    #[serde(default)]
    pub net_backend: Option<String>,
    /// `--guest-subnet CIDR`.
    #[serde(default)]
    pub guest_subnet: Option<String>,
    /// `--credential NAME=ENV_VAR@HOST[,HOST...][:body][:set-header=HEADER]`.
    #[serde(default)]
    pub credential: Vec<String>,
    /// `--outbound-localhost-only`.
    #[serde(default)]
    pub outbound_localhost_only: bool,
    /// `--expose-socket GUEST_PATH[:HOST_PATH]` repeatable.
    #[serde(default)]
    pub expose_socket: Vec<String>,
    /// `--mount-socket HOST_PATH:GUEST_PATH` repeatable.
    #[serde(default)]
    pub mount_socket: Vec<String>,
    /// `--serial DEVICE[:BAUD]` repeatable.
    #[serde(default)]
    pub serial: Vec<String>,
    /// `--restore-cache-entries N` (0 disables checkpoint restore cache).
    #[serde(default)]
    pub restore_cache_entries: Option<u8>,
    /// `--restore-cache-gib GiB` checkpoint restore cache space cap.
    #[serde(default)]
    pub restore_cache_gib: Option<u64>,
}

/// Patch sent to `machine update`. Only fields with `Some(_)` (or non-empty
/// vectors) are translated into CLI flags — the rest are left untouched on
/// the existing machine config.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MachinePatch {
    #[serde(default)]
    pub cpus: Option<u32>,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub network: Option<bool>,
    #[serde(default)]
    pub workdir: Option<String>,
    #[serde(default)]
    pub gpu: Option<bool>,
    #[serde(default)]
    pub storage_gib: Option<u32>,
    #[serde(default)]
    pub overlay_gib: Option<u32>,
    /// Volumes to add (additive).
    #[serde(default)]
    pub add_volumes: Vec<VolumeMount>,
    /// Volume specs to remove (matched verbatim by smolvm).
    #[serde(default)]
    pub remove_volumes: Vec<String>,
    /// Ports to add (additive).
    #[serde(default)]
    pub add_ports: Vec<PortMapping>,
    /// Port specs to remove (e.g. `8080:80`).
    #[serde(default)]
    pub remove_ports: Vec<String>,
    /// Env vars to add or overwrite.
    #[serde(default)]
    pub add_env: Vec<EnvVar>,
    /// Env var keys to remove.
    #[serde(default)]
    pub remove_env: Vec<String>,
    /// Labels to add/replace.
    #[serde(default)]
    pub add_labels: BTreeMap<String, String>,
    /// Label keys to remove.
    #[serde(default)]
    pub remove_labels: Vec<String>,
    /// Replacement workload command (passed after `--`).
    #[serde(default)]
    pub command: Option<String>,
    /// `--allow-system-mounts` for newly added volumes.
    #[serde(default)]
    pub allow_system_mounts: bool,
    /// `--auto-ports` / `--no-auto-ports`.
    #[serde(default)]
    pub auto_ports: Option<bool>,
    /// `--auto-ports-exclude PORT` (implies `--auto-ports`).
    #[serde(default)]
    pub auto_ports_exclude: Vec<String>,
    /// `--rosetta` / `--no-rosetta`.
    #[serde(default)]
    pub rosetta: Option<bool>,
    /// `--block-io sync|async`.
    #[serde(default)]
    pub block_io: Option<String>,
    /// `--disk-durability full|deferred`.
    #[serde(default)]
    pub disk_durability: Option<String>,
    /// `--dns-option OPTION` replacement list.
    #[serde(default)]
    pub dns_options: Vec<String>,
    /// `--clear-dns-options`.
    #[serde(default)]
    pub clear_dns_options: bool,
    /// `--shm-size SIZE`.
    #[serde(default)]
    pub shm_size: Option<String>,
    /// `--extra-ca-roots PEM_FILE` replacement list.
    #[serde(default)]
    pub extra_ca_roots: Vec<String>,
    /// `--remove-extra-ca-roots`.
    #[serde(default)]
    pub remove_extra_ca_roots: bool,
    /// `--allow-host HOSTNAME` additions.
    #[serde(default)]
    pub allow_hosts: Vec<String>,
    /// `--allow-host-pattern PATTERN` additions.
    #[serde(default)]
    pub allow_host_patterns: Vec<String>,
    /// `--allow-cidr CIDR` additions.
    #[serde(default)]
    pub allow_cidrs: Vec<String>,
    /// `--remove-allow-host HOSTNAME|PATTERN`.
    #[serde(default)]
    pub remove_allow_hosts: Vec<String>,
    /// `--remove-allow-cidr CIDR`.
    #[serde(default)]
    pub remove_allow_cidrs: Vec<String>,
    /// `--allow-udp CIDR[:PORT[-END]]` additions.
    #[serde(default)]
    pub allow_udp: Vec<String>,
    /// `--remove-allow-udp CIDR[:PORT[-END]]`.
    #[serde(default)]
    pub remove_allow_udp: Vec<String>,
    /// `--outbound-localhost-only`.
    #[serde(default)]
    pub outbound_localhost_only: bool,
    /// `--reset-allow-list`.
    #[serde(default)]
    pub reset_allow_list: bool,
    /// `--allow-private CIDR` additions (implies block-private).
    #[serde(default)]
    pub allow_private: Vec<String>,
    /// `--remove-allow-private CIDR`.
    #[serde(default)]
    pub remove_allow_private: Vec<String>,
    /// `--reset-allow-private`.
    #[serde(default)]
    pub reset_allow_private: bool,
    /// `--no-egress-interceptor`.
    #[serde(default)]
    pub no_egress_interceptor: bool,
}

/// Per-session overrides for `smolvm machine monitor`. Each field is optional;
/// empty means "use the persisted policy as-is". Sent verbatim from the UI to
/// the supervisor spawn.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MonitorOverrides {
    /// `--restart` flag: never | always | on-failure | unless-stopped.
    #[serde(default)]
    pub restart: Option<String>,
    /// `--health-cmd` flag: a single shell-style command string.
    #[serde(default)]
    pub health_cmd: Option<String>,
    /// `--health-timeout` flag, in seconds (numeric).
    #[serde(default)]
    pub health_timeout_secs: Option<u32>,
    /// `--interval` flag, in seconds (numeric).
    #[serde(default)]
    pub interval_secs: Option<u32>,
    /// `--health-retries` flag.
    #[serde(default)]
    pub health_retries: Option<u32>,
}

/// Snapshot of a running supervisor returned by `supervise_status`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupervisorStatus {
    pub machine: String,
    pub overrides: MonitorOverrides,
    /// Unix-millis since epoch when the supervisor started.
    pub started_at_ms: u64,
    /// `Some(code)` iff the child has exited; `None` while running.
    pub exit_code: Option<i32>,
    /// Snapshot of the log ring buffer (oldest → newest), so a freshly-mounted
    /// MonitorTab can backfill instead of starting blank.
    pub log_tail: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RunConfig {
    /// Container image reference. May be empty when a Smolfile or `from_pack`
    /// supplies the source.
    #[serde(default)]
    pub image: String,
    #[serde(default)]
    pub cpus: Option<u32>,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub network: bool,
    #[serde(default)]
    pub interactive: bool,
    #[serde(default)]
    pub ssh_agent: bool,
    #[serde(default)]
    pub volumes: Vec<VolumeMount>,
    #[serde(default)]
    pub ports: Vec<PortMapping>,
    #[serde(default)]
    pub env: Vec<EnvVar>,
    #[serde(default)]
    pub allow_hosts: Vec<String>,
    #[serde(default)]
    pub workdir: Option<String>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub gpu: Option<bool>,
    #[serde(default)]
    pub gpu_vram_mib: Option<u32>,
    /// Optional restart policy. Persisted into the ephemeral VM's record
    /// via a generated `--smolfile` (same mechanism as `create_machine`).
    #[serde(default)]
    pub restart: Option<RestartSpec>,
    /// Optional health-check spec.
    #[serde(default)]
    pub health: Option<HealthSpec>,
    /// Guest-env-var → stored-secret mappings (same encoding as
    /// `MachineConfig::secrets`).
    #[serde(default)]
    pub secrets: Vec<SecretRefMapping>,
    /// `--proxy` URL for the in-VM image pull.
    #[serde(default)]
    pub proxy: Option<String>,
    /// `--no-proxy` comma-separated bypass list.
    #[serde(default)]
    pub no_proxy: Option<String>,
    /// Name a persistent machine when used with `--detach` (`-n/--name`).
    #[serde(default)]
    pub name: Option<String>,
    /// Detach and leave the VM running. Defaults to true for the desktop app.
    #[serde(default)]
    pub detach: Option<bool>,
    /// Path to a `.smolmachine` pack to run from (`--from`).
    #[serde(default)]
    pub from_pack: Option<String>,
    #[serde(default)]
    pub init_commands: Vec<String>,
    #[serde(default)]
    pub user: Option<String>,
    #[serde(default)]
    pub storage_gib: Option<u32>,
    #[serde(default)]
    pub overlay_gib: Option<u32>,
    #[serde(default)]
    pub block_io: Option<String>,
    #[serde(default)]
    pub disk_durability: Option<String>,
    #[serde(default)]
    pub dns: Option<String>,
    #[serde(default)]
    pub dns_options: Vec<String>,
    #[serde(default)]
    pub network_name: Option<String>,
    #[serde(default)]
    pub allow_cidrs: Vec<String>,
    #[serde(default)]
    pub deny_cidrs: Vec<String>,
    #[serde(default)]
    pub allow_udp: Vec<String>,
    #[serde(default)]
    pub allow_host_patterns: Vec<String>,
    #[serde(default)]
    pub block_private: bool,
    #[serde(default)]
    pub allow_private: Vec<String>,
    #[serde(default)]
    pub enforce_sni: bool,
    #[serde(default)]
    pub auto_ports: bool,
    #[serde(default)]
    pub auto_ports_exclude: Vec<String>,
    #[serde(default)]
    pub rosetta: bool,
    #[serde(default)]
    pub nested: bool,
    #[serde(default)]
    pub no_workspace: bool,
    #[serde(default)]
    pub oci_platform: Option<String>,
    #[serde(default)]
    pub allow_system_mounts: bool,
    #[serde(default)]
    pub use_host_proxy: bool,
    #[serde(default)]
    pub trust_host_certs: bool,
    #[serde(default)]
    pub extra_ca_roots: Vec<String>,
    #[serde(default)]
    pub cuda: bool,
    #[serde(default)]
    pub auto_graph: bool,
    #[serde(default)]
    pub docker_socket: bool,
    #[serde(default)]
    pub shm_size: Option<String>,
    #[serde(default)]
    pub allow_host_loopback: bool,
    #[serde(default)]
    pub timeout: Option<String>,
    #[serde(default)]
    pub unprivileged: bool,
    /// `--smolfile PATH`.
    #[serde(default)]
    pub smolfile: Option<String>,
    /// `--max-image-size SIZE`.
    #[serde(default)]
    pub max_image_size: Option<String>,
    /// `--seed-digest-ttl SECONDS`.
    #[serde(default)]
    pub seed_digest_ttl: Option<u64>,
    /// `--net-backend tsi|virtio-net|host`.
    #[serde(default)]
    pub net_backend: Option<String>,
    /// `--guest-subnet CIDR`.
    #[serde(default)]
    pub guest_subnet: Option<String>,
    /// `--credential ...` repeatable.
    #[serde(default)]
    pub credential: Vec<String>,
    /// `--outbound-localhost-only`.
    #[serde(default)]
    pub outbound_localhost_only: bool,
    /// `--disk PATH[:ro]` repeatable.
    #[serde(default)]
    pub disk: Vec<String>,
    /// `--cache-disk BASE:/guest/path`.
    #[serde(default)]
    pub cache_disk: Option<String>,
    /// `--expose-socket GUEST_PATH[:HOST_PATH]` repeatable.
    #[serde(default)]
    pub expose_socket: Vec<String>,
    /// `--mount-socket HOST_PATH:GUEST_PATH` repeatable.
    #[serde(default)]
    pub mount_socket: Vec<String>,
    /// `--serial DEVICE[:BAUD]` repeatable.
    #[serde(default)]
    pub serial: Vec<String>,
    /// `--docker-config`.
    #[serde(default)]
    pub docker_config: bool,
    /// `--no-init-cache`.
    #[serde(default)]
    pub no_init_cache: bool,
    /// `--rebuild-init-cache`.
    #[serde(default)]
    pub rebuild_init_cache: bool,
    /// `--oci-cache`.
    #[serde(default)]
    pub oci_cache: bool,
    /// Allocate a pseudo-TTY (`-t`); `interactive` also implies `-t`.
    #[serde(default)]
    pub tty: bool,
}
