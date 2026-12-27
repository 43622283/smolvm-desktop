/**
 * One cached image record reported by `smolvm machine images --json`.
 * Verified against smolvm 1.45.13:
 * `{images: [...], storage: {...}}`.
 */
export interface ImageEntry {
  digest: string | null;
  reference: string | null;
  size_bytes: number | null;
  created: string | null;
  architecture: string | null;
  os: string | null;
  layer_count: number | null;
  layers: string[];
  raw: unknown;
}

/** Storage usage summary reported alongside the cached image list. */
export interface ImageStorage {
  total_bytes: number;
  used_bytes: number;
  layer_count: number;
  image_count: number;
}

/** Result of `list_machine_images`. */
export interface MachineImages {
  images: ImageEntry[];
  storage: ImageStorage;
}

export interface PruneResult {
  output: string;
  dry_run: boolean;
  all: boolean;
  removed_count: number | null;
  reclaimed_bytes: number | null;
}
