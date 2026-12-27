import type { EnvVar, PortMapping, VolumeMount } from "./common";
import type { SecretRefMapping, SecretRefView } from "./secret";

/** Restart policy persisted into the `[restart]` Smolfile section. */
export type RestartPolicy = "never" | "always" | "on-failure" | "unless-stopped";

/**
 * Authored-at-create-time restart spec. Only `policy` is required; missing
 * fields fall back to smolvm's defaults.
 */
export interface RestartSpec {
  policy: RestartPolicy;
  max_retries?: number | null;
  max_backoff_secs?: number | null;
}

/**
 * Health-check spec. Durations are stored as integer seconds and the backend
 * serializes them as `"<N>s"` duration strings.
 *
 * The UI typically wraps a single text command as `["sh", "-c", "<cmd>"]`.
 */
export interface HealthSpec {
  exec: string[];
  interval_secs?: number | null;
  timeout_secs?: number | null;
  retries?: number | null;
  startup_grace_secs?: number | null;
}

/**
 * Machine lifecycle state as reported by `machine ls --json` /
 * `status --json`. Verified against smolvm 1.45.13 (`RecordState` plus the
 * legacy `exited`/`starting` labels).
 */
export type MachineStatus =
  | "running"
  | "stopped"
  | "starting"
  | "created"
  | "paused"
  | "pausing"
  | "failed"
  | "frozen"
  | "exited"
  | "unreachable"
  | "unknown";

/** Statuses where the VMM process is alive (start/stop toggle shows Stop). */
export const LIVE_STATUSES: readonly MachineStatus[] = [
  "running",
  "starting",
  "paused",
  "pausing",
  "frozen",
];

/** Statuses where the guest is up and exec/files can reach it. */
export const REACHABLE_STATUSES: readonly MachineStatus[] = ["running"];

export function isLiveStatus(status: MachineStatus): boolean {
  return LIVE_STATUSES.includes(status);
}

export function isReachableStatus(status: MachineStatus): boolean {
  return REACHABLE_STATUSES.includes(status);
}

/** Recorded VMM exit details (`last_exit` in `machine ls --json`). */
export interface LastExit {
  pid: number | null;
  exited_at_unix_ms: number | null;
  cause: string | null;
  exit_code: number | null;
  signal: number | null;
  signal_name: string | null;
  core_dumped: boolean | null;
  cgroup_oom_kills: number | null;
}

export interface Machine {
  name: string;
  status: MachineStatus;
  /** Raw `state` string from smolvm (e.g. "running", "stopped"). */
  state: string | null;
  state_reason: string | null;
  image: string | null;
  /** ISO 8601 UTC string derived from `created_at` Unix seconds. */
  created: string | null;
  ports: PortMapping[];
  port_count: number;
  cpus: number | null;
  memory_mb: number | null;
  network: boolean;
  pid: number | null;
  env_count: number;
  mounts: VolumeMount[];
  mount_count: number;
  // Persisted restart/health policy (null on older smolvm versions).
  restart_policy: string | null;
  restart_max_retries: number | null;
  restart_count: number | null;
  health_cmd: string | null;
  health_interval_secs: number | null;
  health_timeout_secs: number | null;
  health_retries: number | null;
  health_startup_grace_secs: number | null;
  /** Secret refs persisted on the record (`secret_refs`). */
  secret_refs: SecretRefView[];
  labels: Record<string, string>;
  gpu: boolean;
  gpu_vram_mib: number | null;
  cuda: boolean;
  branchable: boolean;
  ephemeral: boolean;
  detached: boolean;
  parent_machine: string | null;
  storage_gb: number | null;
  overlay_gb: number | null;
  block_io: string | null;
  disk_durability: string | null;
  last_exit: LastExit | null;
  allowed_hosts: string[];
  allowed_cidrs: string[];
  dns: string | null;
  dns_options: string[];
  /** `auto_ports` config (bool/object) as reported by smolvm, or null. */
  auto_ports: unknown;
  entrypoint: string[];
  cmd: string[];
}

export interface MachineInspect {
  name: string;
  raw: unknown;
}

/**
 * Options for `smolvm machine create`. Field names map 1:1 to the CLI flags
 * of smolvm 1.45.13; the backend forwards each as its flag.
 */
export interface MachineConfig {
  name: string | null;
  image: string | null;
  cpus: number | null;
  memory_mb: number | null;
  network: boolean;
  ssh_agent: boolean;
  volumes: VolumeMount[];
  ports: PortMapping[];
  env: EnvVar[];
  allow_hosts: string[];
  init_commands: string[];
  workdir: string | null;
  gpu: boolean | null;
  gpu_vram_mib: number | null;
  /** Path to a `.smolmachine` pack / pack stub / `.smolcheckpoint` dir. */
  from_pack?: string | null;
  /** With `--from <checkpoint>`: restore an earlier generation (`~N`). */
  at_generation?: string | null;
  /** Path to a smolfile to materialize the machine from. */
  smolfile?: string | null;
  /**
   * Optional restart policy. When set, the backend generates a tiny
   * policy-only Smolfile and appends `--smolfile <tempfile>` to the
   * `machine create` argv.
   */
  restart?: RestartSpec | null;
  /** Optional health-check spec; same mechanism as `restart`. */
  health?: HealthSpec | null;
  /** Host-resolved secret refs (`--secret-env`/`--secret-file`/
   *  `--secret-keychain`). */
  secrets?: SecretRefMapping[];
  /** Trailing workload command (passed after `--`). */
  command?: string | null;
  user?: string | null;
  storage_gib?: number | null;
  overlay_gib?: number | null;
  block_io?: string | null; // "sync" | "async"
  disk_durability?: string | null; // "full" | "deferred"
  dns?: string | null;
  dns_options?: string[];
  network_name?: string | null;
  allow_cidrs?: string[];
  deny_cidrs?: string[];
  allow_udp?: string[];
  allow_host_patterns?: string[];
  block_private?: boolean;
  allow_private?: string[];
  enforce_sni?: boolean;
  auto_ports?: boolean;
  auto_ports_exclude?: string[];
  rosetta?: boolean;
  nested?: boolean;
  no_workspace?: boolean;
  oci_platform?: string | null;
  allow_system_mounts?: boolean;
  use_host_proxy?: boolean;
  trust_host_certs?: boolean;
  extra_ca_roots?: string[];
  cuda?: boolean;
  auto_graph?: boolean;
  docker_socket?: boolean;
  shm_size?: string | null;
  stop_on_exit?: boolean;
  stop_signal?: string | null;
  stop_timeout?: number | null;
  keep_identity?: boolean;
  /** Labels attached with `--label KEY=VALUE`. */
  labels?: Record<string, string>;
  max_image_size?: string | null;
  disk?: string[];
  storage_volume?: string | null;
  volume_fs?: string | null;
  volume_data_key_file?: string | null;
  volume_namespace?: string | null;
  volume_iops_cap?: number | null;
  volume_mbps_cap?: number | null;
  cache_disk?: string | null;
  net_backend?: string | null; // "tsi" | "virtio-net" | "host"
  guest_subnet?: string | null;
  credential?: string[];
  outbound_localhost_only?: boolean;
  expose_socket?: string[];
  mount_socket?: string[];
  serial?: string[];
  restore_cache_entries?: number | null;
  restore_cache_gib?: number | null;
}

/**
 * Patch sent to `machine update`. Only fields that are set (or non-empty) are
 * translated into CLI flags. smolvm 1.45 allows labels, env vars, TCP port
 * mappings and egress policy to change on a running machine; everything else
 * requires it stopped (the backend enforces this with a clear error).
 */
export interface MachinePatch {
  cpus?: number | null;
  memory_mb?: number | null;
  network?: boolean | null;
  workdir?: string | null;
  gpu?: boolean | null;
  storage_gib?: number | null;
  overlay_gib?: number | null;
  add_volumes?: VolumeMount[];
  remove_volumes?: string[];
  add_ports?: PortMapping[];
  remove_ports?: string[];
  add_env?: EnvVar[];
  remove_env?: string[];
  add_labels?: Record<string, string>;
  remove_labels?: string[];
  command?: string | null;
  allow_system_mounts?: boolean;
  auto_ports?: boolean | null;
  auto_ports_exclude?: string[];
  rosetta?: boolean | null;
  block_io?: string | null;
  disk_durability?: string | null;
  dns_options?: string[];
  clear_dns_options?: boolean;
  shm_size?: string | null;
  extra_ca_roots?: string[];
  remove_extra_ca_roots?: boolean;
  allow_hosts?: string[];
  allow_host_patterns?: string[];
  allow_cidrs?: string[];
  remove_allow_hosts?: string[];
  remove_allow_cidrs?: string[];
  allow_udp?: string[];
  remove_allow_udp?: string[];
  outbound_localhost_only?: boolean;
  reset_allow_list?: boolean;
  allow_private?: string[];
  remove_allow_private?: string[];
  reset_allow_private?: boolean;
  no_egress_interceptor?: boolean;
}

/** Per-session overrides for `smolvm machine monitor`. All fields optional;
 *  numeric durations are whole seconds (the 1.45 CLI rejects "2s"-style
 *  suffixes on these flags). */
export interface MonitorOverrides {
  restart?: string | null;
  health_cmd?: string | null;
  health_timeout_secs?: number | null;
  interval_secs?: number | null;
  health_retries?: number | null;
}

export interface SupervisorStatus {
  machine: string;
  overrides: MonitorOverrides;
  started_at_ms: number;
  exit_code: number | null;
  log_tail: string[];
}

/** Options for `smolvm machine run`. New fields map to run flags of
 *  smolvm 1.45.13; the backend forwards them (and skips the ones that
 *  conflict with `--from`). */
export interface RunConfig {
  image: string;
  cpus: number | null;
  memory_mb: number | null;
  network: boolean;
  interactive: boolean;
  ssh_agent: boolean;
  volumes: VolumeMount[];
  ports: PortMapping[];
  env: EnvVar[];
  allow_hosts: string[];
  workdir: string | null;
  command: string | null;
  gpu: boolean | null;
  gpu_vram_mib: number | null;
  restart?: RestartSpec | null;
  health?: HealthSpec | null;
  secrets?: SecretRefMapping[];
  /** `--proxy` URL for the in-VM image pull. */
  proxy?: string | null;
  /** `--no-proxy` comma-separated bypass list. */
  no_proxy?: string | null;
  /** Name for `run -d` (`--name`). */
  name?: string | null;
  /** Detach and leave the VM running (defaults to true for the app). */
  detach?: boolean | null;
  /** Path to a `.smolmachine` pack to run from (`--from`). */
  from_pack?: string | null;
  smolfile?: string | null;
  init_commands?: string[];
  user?: string | null;
  storage_gib?: number | null;
  overlay_gib?: number | null;
  block_io?: string | null;
  disk_durability?: string | null;
  dns?: string | null;
  dns_options?: string[];
  network_name?: string | null;
  allow_cidrs?: string[];
  deny_cidrs?: string[];
  allow_udp?: string[];
  allow_host_patterns?: string[];
  block_private?: boolean;
  allow_private?: string[];
  enforce_sni?: boolean;
  allow_host_loopback?: boolean;
  outbound_localhost_only?: boolean;
  auto_ports?: boolean;
  auto_ports_exclude?: string[];
  rosetta?: boolean;
  nested?: boolean;
  no_workspace?: boolean;
  oci_platform?: string | null;
  allow_system_mounts?: boolean;
  use_host_proxy?: boolean;
  trust_host_certs?: boolean;
  extra_ca_roots?: string[];
  cuda?: boolean;
  auto_graph?: boolean;
  docker_socket?: boolean;
  docker_config?: boolean;
  unprivileged?: boolean;
  no_init_cache?: boolean;
  rebuild_init_cache?: boolean;
  oci_cache?: boolean;
  tty?: boolean;
  shm_size?: string | null;
  timeout?: string | null;
  max_image_size?: string | null;
  seed_digest_ttl?: number | null;
  net_backend?: string | null;
  guest_subnet?: string | null;
  credential?: string[];
  disk?: string[];
  cache_disk?: string | null;
  expose_socket?: string[];
  mount_socket?: string[];
  serial?: string[];
}
