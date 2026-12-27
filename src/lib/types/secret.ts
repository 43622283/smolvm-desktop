/** Host source kind for a secret ref (smolvm 1.45). */
export type SecretSource = "env" | "file" | "keychain";

/**
 * A guest-env-var ← host-source secret mapping authored at create/run time.
 * The value is resolved on the host at launch and never persisted to the
 * machine record. Maps onto smolvm's repeatable flags:
 * - `source === "env"`      → `--secret-env      GUEST=HOST_VAR`
 * - `source === "file"`     → `--secret-file     GUEST=/abs/path`
 * - `source === "keychain"` → `--secret-keychain GUEST=SERVICE[/ACCOUNT]`
 */
export interface SecretRefMapping {
  /** Guest-side env var the secret is injected as. */
  env_name: string;
  source: SecretSource | string;
  /** Host env var name (env), absolute host file path (file), or keychain
   *  item `SERVICE[/ACCOUNT]` (keychain). */
  value: string;
}

/** A secret reference persisted on a machine record (`machine ls --json`
 *  `secret_refs`). Read-only. */
export interface SecretRefView {
  env_name: string;
  /** Where the value comes from: "env" | "file" | "keychain". */
  source: string;
  /** Host env var name, file path, or keychain item. */
  target: string;
}
