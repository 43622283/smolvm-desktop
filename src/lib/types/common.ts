export interface PortMapping {
  host: number;
  guest: number;
  protocol: string;
}

export interface EnvVar {
  key: string;
  value: string;
}

/** Mount mode accepted/reported by smolvm 1.45. */
export type VolumeMode = "ro" | "rw" | "staged";

export interface VolumeMount {
  host_path: string;
  guest_path: string;
  readonly: boolean;
  /** Explicit mode reported by `shared_folders` (ro | rw | staged). */
  mode?: VolumeMode | string | null;
}

/** Effective mode for a mount, matching the backend's `effective_mode()`. */
export function volumeMode(v: VolumeMount): string {
  if (v.mode === "ro" || v.mode === "staged" || v.mode === "rw") {
    return v.mode;
  }
  return v.readonly ? "ro" : "rw";
}
