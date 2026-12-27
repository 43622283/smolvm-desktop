import { invoke } from "@tauri-apps/api/core";
import type { CreatePackOpts, Pack, RunPackOpts } from "../types";

export const packApi = {
  /** Cached registry artifacts (`pack list --json`) + local pack scan. */
  listPacks: () => invoke<Pack[]>("list_packs"),
  /** Stat a local pack path. smolvm has no JSON inspect for local packs —
   *  this returns filesystem metadata plus an artifact kind. */
  inspectPack: (path: string) => invoke<Pack>("inspect_pack", { path }),
  /** Inspect a registry artifact reference via `pack inspect <ref> --json`. */
  inspectRegistryPack: (reference: string) =>
    invoke<Pack>("inspect_registry_pack", { reference }),
  createPack: (opts: CreatePackOpts) => invoke<string>("create_pack", { opts }),
  runPack: (path: string, opts: RunPackOpts) =>
    invoke<string>("run_pack", { path, opts }),
  pushPack: (path: string, registryRef: string) =>
    invoke<string>("push_pack", { path, registryRef }),
  pullPack: (registryRef: string, output?: string) =>
    invoke<string>("pull_pack", { registryRef, output: output ?? null }),
  /** `pack prune`. `--artifact` conflicts with `--keep`/`--all` upstream
   *  (the backend prioritizes `artifact`). */
  prunePacks: (dryRun: boolean, all: boolean, keep?: number, artifact?: string) =>
    invoke<string>("prune_packs", {
      dryRun,
      all,
      keep: keep ?? null,
      artifact: artifact ?? null,
    }),
};
