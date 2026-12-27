import { invoke } from "@tauri-apps/api/core";
import type { MachineImages, PruneResult } from "../types";

export const imageApi = {
  /** `smolvm machine images --name X --json` → `{images, storage}`. */
  listMachineImages: (name: string) =>
    invoke<MachineImages>("list_machine_images", { name }),
  pruneMachineImages: (name: string, all: boolean, dryRun: boolean) =>
    invoke<PruneResult>("prune_machine_images", { name, all, dryRun }),
};
