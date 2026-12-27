use serde::{Deserialize, Serialize};

/// A guest-env-var ← host-source secret mapping authored at create/run time.
/// The value is resolved on the host at launch and never persisted to the
/// machine record or a pack.
///
/// Maps directly onto smolvm's repeatable flags:
/// - `source == "env"`      → `--secret-env      GUEST=HOST_VAR`
/// - `source == "file"`     → `--secret-file     GUEST=/abs/path`
/// - `source == "keychain"` → `--secret-keychain GUEST=SERVICE[/ACCOUNT]`
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SecretRefMapping {
    /// Guest-side env var the secret is injected as (the `KEY`).
    pub env_name: String,
    /// Host source kind: "env" | "file" | "keychain".
    pub source: String,
    /// Host env var name (`env`), absolute host file path (`file`), or
    /// keychain item `SERVICE[/ACCOUNT]` (`keychain`).
    pub value: String,
}

/// A secret reference persisted on a machine record, surfaced by
/// `machine ls --json` as `secret_refs` when present. Read-only view.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SecretRefView {
    /// Guest-side env var name.
    pub env_name: String,
    /// Where the value comes from: "env" | "file" | "keychain".
    pub source: String,
    /// The ref target: host env var name, file path, or keychain item.
    pub target: String,
}
