export interface Pack {
  /** Filesystem path (or registry reference for `inspectRegistryPack`). */
  path: string;
  name: string;
  size_bytes: number | null;
  image: string | null;
  created: string | null;
  digest: string | null;
  /** "stub" | "sidecar" | "single-file" | "checkpoint" | "registry" | "cached" */
  kind: string | null;
  /** Sibling `.smolmachine` sidecar for a stub / sidecar artifact. */
  sidecar_path: string | null;
  raw: unknown;
}

export interface CreatePackOpts {
  smolfile?: string | null;
  /** Stopped VM name to snapshot. Maps to `--from-vm`. */
  from_vm?: string | null;
  /** OCI image reference. Maps to `--image`. */
  image?: string | null;
  /** Output path. Required by smolvm. Writes a stub plus `<path>.smolmachine`. */
  output?: string | null;
  cpus?: number | null;
  memory_mb?: number | null;
  storage_gib?: number | null;
  oci_platform?: string | null;
  entrypoint?: string | null;
  /** Write one self-contained executable instead of stub + sidecar. */
  single_file?: boolean;
  no_sign?: boolean;
  include_workspace?: boolean;
  /** Volume handling with `--from-vm`: "copy" | "none". */
  volumes?: string | null;
  gpu?: boolean;
  staging_dir?: string | null;
  dns?: string | null;
  proxy?: string | null;
  no_proxy?: string | null;
  rebase_from_image?: boolean;
}

export interface RunPackOpts {
  network?: boolean;
  info?: boolean;
  debug?: boolean;
  force_extract?: boolean;
  interactive?: boolean;
  tty?: boolean;
  timeout?: string | null;
  workdir?: string | null;
  user?: string | null;
  env?: string[];
  volumes?: string[];
  ports?: string[];
  dns?: string | null;
  dns_options?: string[];
  ssh_agent?: boolean;
  cpus?: number | null;
  memory_mb?: number | null;
  storage_gib?: number | null;
  overlay_gib?: number | null;
  block_io?: string | null;
  allow_system_mounts?: boolean;
  /** "tsi" | "virtio-net" | "host" */
  net_backend?: string | null;
  cuda?: boolean;
  auto_graph?: boolean;
  command?: string[];
}
