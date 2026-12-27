//! Parse `smolvm machine ls --json` / `status --json` output into our
//! [`Machine`] type, plus the verbose text form for fields (env vars) that the
//! JSON listing does not expose.
//!
//! The CLI emits a JSON array whose shape evolves across releases; we read the
//! verified smolvm 1.45.x fields and ignore unknown ones.

use std::collections::BTreeMap;

use crate::types::{
    LastExit, Machine, MachineStatus, PortMapping, SecretRefView, VolumeMount,
};
use serde_json::Value;

pub fn parse_machines(raw: &str) -> Result<Vec<Machine>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let value: Value = serde_json::from_str(trimmed).map_err(|e| format!("parse ls json: {e}"))?;
    let arr = value
        .as_array()
        .ok_or_else(|| "expected JSON array from `machine ls --json`".to_string())?;

    Ok(arr.iter().filter_map(machine_from_value).collect())
}

/// Parse a single `machine status --json` object.
pub fn parse_machine(raw: &str) -> Result<Machine, String> {
    let trimmed = raw.trim();
    let value: Value =
        serde_json::from_str(trimmed).map_err(|e| format!("parse status json: {e}"))?;
    machine_from_value(&value).ok_or_else(|| "expected machine object from status --json".into())
}

fn machine_from_value(v: &Value) -> Option<Machine> {
    let obj = v.as_object()?;
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .map(ToString::to_string)?;

    let raw_state = obj
        .get("state")
        .or_else(|| obj.get("status"))
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let status = raw_state
        .as_deref()
        .map(parse_status)
        .unwrap_or(MachineStatus::Unknown);

    let image = string_field(obj, &["image", "image_ref", "imageRef"]);
    let created = created_field(obj);
    let cpus = obj.get("cpus").and_then(Value::as_u64).map(|n| n as u32);
    let memory_mb = obj
        .get("memory_mib")
        .or_else(|| obj.get("memory_mb"))
        .or_else(|| obj.get("memory"))
        .or_else(|| obj.get("mem"))
        .and_then(Value::as_u64)
        .map(|n| n as u32);
    let network = obj
        .get("network")
        .or_else(|| obj.get("net"))
        .map(truthy)
        .unwrap_or(false);
    let pid = obj
        .get("pid")
        .and_then(Value::as_u64)
        .filter(|&n| n > 0)
        .map(|n| n as u32);

    // `port_mappings` carries the detail; `ports` is a count on smolvm 1.45+
    // (older versions occasionally emitted an array there).
    let mut ports: Vec<PortMapping> = obj
        .get("port_mappings")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(port_from_value).collect())
        .unwrap_or_default();
    let port_count = obj
        .get("ports")
        .and_then(Value::as_u64)
        .map(|n| n as u32)
        .or_else(|| {
            obj.get("ports")
                .and_then(Value::as_array)
                .map(|arr| {
                    if ports.is_empty() {
                        ports = arr.iter().filter_map(port_from_value).collect();
                    }
                    arr.len() as u32
                })
        })
        .unwrap_or(ports.len() as u32);

    // `shared_folders` is the detailed list; `mounts` is a count on 1.45+
    // (or an older array of objects).
    let mut mounts: Vec<VolumeMount> = obj
        .get("shared_folders")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(shared_folder_from_value).collect())
        .unwrap_or_default();
    let mount_count = obj
        .get("mounts")
        .and_then(Value::as_u64)
        .map(|n| n as u32)
        .or_else(|| {
            obj.get("mounts")
                .and_then(Value::as_array)
                .map(|arr| {
                    if mounts.is_empty() {
                        mounts = arr.iter().filter_map(mount_from_value).collect();
                    }
                    arr.len() as u32
                })
        })
        .or_else(|| {
            obj.get("shared_folders")
                .and_then(Value::as_array)
                .map(|arr| arr.len() as u32)
        })
        .unwrap_or(mounts.len() as u32);

    // Persisted restart/health policy.
    let restart_policy = string_field(obj, &["restart_policy"]);
    let restart_max_retries = u32_field(obj, "restart_max_retries");
    let restart_count = u32_field(obj, "restart_count");
    let health_cmd = string_field(obj, &["health_cmd"]);
    let health_interval_secs = obj.get("health_interval_secs").and_then(Value::as_u64);
    let health_timeout_secs = obj.get("health_timeout_secs").and_then(Value::as_u64);
    let health_retries = u32_field(obj, "health_retries");
    let health_startup_grace_secs = obj
        .get("health_startup_grace_secs")
        .and_then(Value::as_u64);

    // `secret_refs` is `ENV: { from_env | from_file | from_keychain }`.
    let secret_refs = obj
        .get("secret_refs")
        .and_then(Value::as_object)
        .map(|refs| {
            let mut out: Vec<SecretRefView> = refs
                .iter()
                .filter_map(|(env_name, r)| secret_ref_from_value(env_name, r))
                .collect();
            out.sort_by(|a, b| a.env_name.cmp(&b.env_name));
            out
        })
        .unwrap_or_default();

    let labels = obj
        .get("labels")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect::<BTreeMap<_, _>>()
        })
        .unwrap_or_default();

    let last_exit = obj
        .get("last_exit")
        .and_then(|v| serde_json::from_value::<LastExit>(v.clone()).ok());

    Some(Machine {
        name,
        status,
        state: raw_state,
        state_reason: string_field(obj, &["state_reason"]),
        image,
        created,
        ports,
        port_count,
        cpus,
        memory_mb,
        network,
        pid,
        env_count: 0,
        mounts,
        mount_count,
        restart_policy,
        restart_max_retries,
        restart_count,
        health_cmd,
        health_interval_secs,
        health_timeout_secs,
        health_retries,
        health_startup_grace_secs,
        secret_refs,
        labels,
        gpu: obj.get("gpu").map(truthy).unwrap_or(false),
        gpu_vram_mib: u32_field(obj, "gpu_vram_mib"),
        cuda: obj.get("cuda").map(truthy).unwrap_or(false),
        branchable: obj
            .get("branchable")
            .or_else(|| obj.get("forkable"))
            .map(truthy)
            .unwrap_or(false),
        ephemeral: obj.get("ephemeral").map(truthy).unwrap_or(false),
        detached: obj.get("detached").map(truthy).unwrap_or(false),
        parent_machine: string_field(obj, &["parent_machine"]),
        storage_gb: u32_field(obj, "storage_gb"),
        overlay_gb: u32_field(obj, "overlay_gb"),
        block_io: string_field(obj, &["block_io"]),
        disk_durability: string_field(obj, &["disk_durability"]),
        last_exit,
        allowed_hosts: string_array_field(obj, "allowed_hosts"),
        allowed_cidrs: string_array_field(obj, "allowed_cidrs"),
        dns: string_field(obj, &["dns"]),
        dns_options: string_array_field(obj, "dns_options"),
        auto_ports: obj.get("auto_ports").cloned(),
        entrypoint: string_array_field(obj, "entrypoint"),
        cmd: string_array_field(obj, "cmd"),
    })
}

/// Map one `secret_refs` entry to a view. Exactly one source key is set on a
/// well-formed ref; pick the first known one and label it.
fn secret_ref_from_value(env_name: &str, v: &Value) -> Option<SecretRefView> {
    let obj = v.as_object()?;
    let (source, target) = [
        ("env", "from_env"),
        ("file", "from_file"),
        ("keychain", "from_keychain"),
    ]
    .iter()
    .find_map(|(label, key)| {
        obj.get(*key)
            .and_then(Value::as_str)
            .map(|t| (label.to_string(), t.to_string()))
    })?;
    Some(SecretRefView {
        env_name: env_name.to_string(),
        source,
        target,
    })
}

fn string_field(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(Value::String(s)) = obj.get(*k) {
            return Some(s.clone());
        }
    }
    None
}

fn u32_field(obj: &serde_json::Map<String, Value>, key: &str) -> Option<u32> {
    obj.get(key).and_then(Value::as_u64).map(|n| n as u32)
}

fn string_array_field(obj: &serde_json::Map<String, Value>, key: &str) -> Vec<String> {
    obj.get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::String(s) => !matches!(s.to_ascii_lowercase().as_str(), "" | "false" | "no" | "disabled" | "off"),
        _ => false,
    }
}

/// `created_at` is Unix seconds on smolvm 1.45+; older variants used strings.
fn created_field(obj: &serde_json::Map<String, Value>) -> Option<String> {
    if let Some(s) = string_field(obj, &["created", "createdAt"]) {
        if !s.is_empty() {
            return Some(s);
        }
    }
    if let Some(secs) = obj.get("created_at").and_then(Value::as_u64) {
        return Some(format_unix_seconds(secs));
    }
    obj.get("created_at")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

/// Format Unix seconds as an ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
fn format_unix_seconds(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Howard Hinnant's civil_from_days algorithm.
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let mth = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = if mth <= 2 { y + 1 } else { y };
    format!("{year:04}-{mth:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

fn port_from_value(v: &Value) -> Option<PortMapping> {
    let obj = v.as_object()?;
    let host = obj.get("host").and_then(Value::as_u64)? as u16;
    let guest = obj.get("guest").and_then(Value::as_u64)? as u16;
    let protocol = obj
        .get("protocol")
        .or_else(|| obj.get("proto"))
        .and_then(Value::as_str)
        .unwrap_or("tcp")
        .to_string();
    Some(PortMapping {
        host,
        guest,
        protocol,
    })
}

fn shared_folder_from_value(v: &Value) -> Option<VolumeMount> {
    let obj = v.as_object()?;
    let host = obj
        .get("host")
        .or_else(|| obj.get("host_path"))
        .and_then(Value::as_str)?
        .to_string();
    let guest = obj
        .get("guest")
        .or_else(|| obj.get("guest_path"))
        .and_then(Value::as_str)?
        .to_string();
    let mode = obj
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("rw")
        .to_string();
    Some(VolumeMount {
        host_path: host,
        guest_path: guest,
        readonly: mode == "ro",
        mode: Some(mode),
    })
}

fn mount_from_value(v: &Value) -> Option<VolumeMount> {
    shared_folder_from_value(v)
}

/// Per-machine extras scraped from `smolvm machine ls -v` (text form),
/// since the JSON variant omits env vars and (verbose) formatted timestamps.
#[derive(Default)]
pub struct MachineExtras {
    pub env_count: u32,
    pub mounts: Vec<VolumeMount>,
    pub ports: Vec<PortMapping>,
    pub created: Option<String>,
    pub pid: Option<u32>,
    pub network: Option<bool>,
    pub gpu: Option<bool>,
    pub gpu_vram_mib: Option<u32>,
    pub workdir: Option<String>,
    pub init_commands: Vec<String>,
}

/// Parse `smolvm machine ls -v` text output.
///
/// Output shape:
/// ```text
/// NAME    STATE    CPUS  MEMORY  ...
/// ----------...
/// myvm    running   4    8192 MiB ...
///   PID: 12345
///   Mount: /host -> /guest (ro)
///   Port: 8080 -> 80
///   Port: 5353 -> 53/udp
///   Network: enabled
///   GPU: enabled (4096 MiB VRAM)
///   Init: apt-get update
///   Env: FOO=1
///   Workdir: /app
///   Created: 2026-12-27T00:54:56Z
/// ```
pub fn parse_machine_extras(raw: &str) -> std::collections::HashMap<String, MachineExtras> {
    let mut out: std::collections::HashMap<String, MachineExtras> =
        std::collections::HashMap::new();
    let mut current: Option<String> = None;

    for line in raw.lines() {
        let indented = line.starts_with(' ') || line.starts_with('\t');
        if !indented {
            let trimmed = line.trim_end();
            if trimmed.is_empty() || trimmed.starts_with('-') || trimmed.starts_with("NAME") {
                current = None;
                continue;
            }
            current = trimmed.split_whitespace().next().map(str::to_string);
            continue;
        }
        let Some(name) = current.as_ref() else {
            continue;
        };
        let body = line.trim_start();
        if let Some(_rest) = body.strip_prefix("Env:") {
            out.entry(name.clone()).or_default().env_count += 1;
        } else if let Some(rest) = body.strip_prefix("Mount:") {
            if let Some(mount) = parse_mount_line(rest.trim()) {
                out.entry(name.clone()).or_default().mounts.push(mount);
            }
        } else if let Some(rest) = body.strip_prefix("Port:") {
            if let Some(port) = parse_port_line(rest.trim()) {
                out.entry(name.clone()).or_default().ports.push(port);
            }
        } else if let Some(rest) = body.strip_prefix("Created:") {
            out.entry(name.clone()).or_default().created =
                Some(rest.trim().to_string()).filter(|s| !s.is_empty());
        } else if let Some(rest) = body.strip_prefix("PID:") {
            out.entry(name.clone()).or_default().pid =
                rest.trim().parse::<u32>().ok().filter(|&n| n > 0);
        } else if let Some(rest) = body.strip_prefix("Network:") {
            let enabled = rest.to_ascii_lowercase().contains("enabled");
            out.entry(name.clone()).or_default().network = Some(enabled);
        } else if let Some(rest) = body.strip_prefix("GPU:") {
            let e = out.entry(name.clone()).or_default();
            e.gpu = Some(rest.to_ascii_lowercase().contains("enabled"));
            // "enabled (4096 MiB VRAM)"
            if let Some(open) = rest.find('(') {
                let nums: String = rest[open + 1..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                e.gpu_vram_mib = nums.parse().ok();
            }
        } else if let Some(rest) = body.strip_prefix("Workdir:") {
            out.entry(name.clone()).or_default().workdir =
                Some(rest.trim().to_string()).filter(|s| !s.is_empty());
        } else if let Some(rest) = body.strip_prefix("Init:") {
            let cmd = rest.trim().to_string();
            if !cmd.is_empty() {
                out.entry(name.clone()).or_default().init_commands.push(cmd);
            }
        }
    }
    out
}

/// Parse a mount line body like `/host -> /guest`, `/host -> /guest (ro)` or
/// `/host -> /guest (staged)`.
fn parse_mount_line(s: &str) -> Option<VolumeMount> {
    let (host, rest) = s.split_once("->")?;
    let rest = rest.trim();
    let (guest, mode) = match rest.split_once('(') {
        Some((g, flag)) => {
            let mode = flag.trim_end_matches(')').trim().to_string();
            (g.trim(), Some(mode))
        }
        None => (rest, None),
    };
    let readonly = mode.as_deref() == Some("ro");
    Some(VolumeMount {
        host_path: host.trim().to_string(),
        guest_path: guest.to_string(),
        readonly,
        mode,
    })
}

/// Parse a port line body like `8080 -> 80` or `5353 -> 53/udp`.
fn parse_port_line(s: &str) -> Option<PortMapping> {
    let (host_s, rest) = s.split_once("->")?;
    let rest = rest.trim();
    let (guest_s, protocol) = match rest.split_once('/') {
        Some((g, p)) => (g.trim(), p.trim().to_string()),
        None => (rest, "tcp".to_string()),
    };
    Some(PortMapping {
        host: host_s.trim().parse().ok()?,
        guest: guest_s.trim().parse().ok()?,
        protocol,
    })
}

fn parse_status(s: &str) -> MachineStatus {
    // Verbose text can append markers like " (eph)".
    let token = s
        .split_whitespace()
        .next()
        .unwrap_or(s)
        .to_ascii_lowercase();
    match token.as_str() {
        "running" | "started" => MachineStatus::Running,
        "starting" | "pending" => MachineStatus::Starting,
        "stopped" => MachineStatus::Stopped,
        "exited" | "finished" => MachineStatus::Exited,
        "created" => MachineStatus::Created,
        "paused" => MachineStatus::Paused,
        "pausing" => MachineStatus::Pausing,
        "failed" => MachineStatus::Failed,
        "frozen" => MachineStatus::Frozen,
        "unreachable" => MachineStatus::Unreachable,
        _ => MachineStatus::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_smolvm_1_45_json_shape() {
        let raw = r#"[
          {
            "name": "demo",
            "state": "running",
            "state_reason": null,
            "cpus": 2,
            "memory_mib": 1024,
            "pid": 4242,
            "mounts": 1,
            "ports": 2,
            "created_at": 1700000000,
            "storage_gb": 20,
            "overlay_gb": 10,
            "image": "alpine:latest",
            "network": true,
            "gpu": true,
            "gpu_vram_mib": 4096,
            "ephemeral": false,
            "detached": true,
            "branchable": true,
            "labels": {"owner": "me"},
            "restart_policy": "on-failure",
            "restart_max_retries": 3,
            "restart_count": 1,
            "health_cmd": "true",
            "health_interval_secs": 5,
            "health_timeout_secs": 2,
            "health_retries": 4,
            "health_startup_grace_secs": 10,
            "shared_folders": [
              {"host": "/tmp", "guest": "/hosttmp", "mode": "ro"},
              {"host": "/var", "guest": "/var", "mode": "staged"}
            ],
            "port_mappings": [
              {"host": 8080, "guest": 80, "protocol": "tcp"},
              {"host": 5353, "guest": 53, "protocol": "udp"}
            ],
            "last_exit": {"pid": 100, "exited_at_unix_ms": 1700000001000, "cause": "exited", "exit_code": 0}
          }
        ]"#;
        let machines = parse_machines(raw).unwrap();
        assert_eq!(machines.len(), 1);
        let m = &machines[0];
        assert_eq!(m.name, "demo");
        assert_eq!(m.status, MachineStatus::Running);
        assert_eq!(m.cpus, Some(2));
        assert_eq!(m.memory_mb, Some(1024));
        assert_eq!(m.pid, Some(4242));
        assert_eq!(m.mount_count, 1);
        assert_eq!(m.mounts.len(), 2);
        assert_eq!(m.mounts[0].mode.as_deref(), Some("ro"));
        assert!(m.mounts[0].readonly);
        assert_eq!(m.mounts[1].mode.as_deref(), Some("staged"));
        assert_eq!(m.port_count, 2);
        assert_eq!(m.ports.len(), 2);
        assert_eq!(m.ports[1].protocol, "udp");
        assert_eq!(m.created.as_deref(), Some("2023-11-14T22:13:20Z"));
        assert_eq!(m.labels.get("owner").map(String::as_str), Some("me"));
        assert!(m.network && m.gpu && m.branchable);
        assert_eq!(m.storage_gb, Some(20));
        assert_eq!(m.restart_max_retries, Some(3));
        assert_eq!(m.last_exit.as_ref().and_then(|e| e.exit_code), Some(0));
    }

    #[test]
    fn parses_new_states() {
        assert_eq!(parse_status("paused"), MachineStatus::Paused);
        assert_eq!(parse_status("pausing"), MachineStatus::Pausing);
        assert_eq!(parse_status("failed"), MachineStatus::Failed);
        assert_eq!(parse_status("frozen"), MachineStatus::Frozen);
        assert_eq!(parse_status("stopped (eph)"), MachineStatus::Stopped);
    }

    #[test]
    fn parses_text_extras() {
        let text = "NAME   STATE   CPUS  MEMORY  MOUNTS  PORTS  STORAGE  OVERLAY  BRANCHED FROM\n\
                    ----   -----   ----  ------  ------  -----  -------  -------  -------------\n\
                    vm1    stopped 2     512 MiB 1       1      20 GiB   10 GiB   -\n\
                    \x20 PID: 777\n\
                    \x20 Mount: /tmp -> /hosttmp (ro)\n\
                    \x20 Mount: /var -> /var (staged)\n\
                    \x20 Port: 8080 -> 80\n\
                    \x20 Port: 5353 -> 53/udp\n\
                    \x20 Network: enabled\n\
                    \x20 GPU: enabled (2048 MiB VRAM)\n\
                    \x20 Init: apt-get update\n\
                    \x20 Env: A=1\n\
                    \x20 Env: B=2\n\
                    \x20 Workdir: /app\n\
                    \x20 Created: 2026-12-27T00:54:56Z\n\n";
        let map = parse_machine_extras(text);
        let e = map.get("vm1").unwrap();
        assert_eq!(e.pid, Some(777));
        assert_eq!(e.env_count, 2);
        assert_eq!(e.mounts.len(), 2);
        assert_eq!(e.mounts[1].mode.as_deref(), Some("staged"));
        assert_eq!(e.ports.len(), 2);
        assert_eq!(e.ports[1].protocol, "udp");
        assert_eq!(e.network, Some(true));
        assert_eq!(e.gpu, Some(true));
        assert_eq!(e.gpu_vram_mib, Some(2048));
        assert_eq!(e.workdir.as_deref(), Some("/app"));
        assert_eq!(e.created.as_deref(), Some("2026-12-27T00:54:56Z"));
        assert_eq!(e.init_commands, vec!["apt-get update"]);
    }
}
