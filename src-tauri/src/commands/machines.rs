use crate::commands::{exec, pack, supervisor};
use crate::smolvm::{cli, parser, smolfile_gen};
use crate::types::{
    HealthSpec, Machine, MachineConfig, MachineInspect, MachinePatch, MachineStatus, RestartSpec,
    RunConfig, VolumeMount,
};

/// RAII guard around a temp Smolfile so the file is cleaned up even if the
/// `cli::run_checked` call panics or returns early via `?`.
struct TempSmolfile {
    path: std::path::PathBuf,
}

impl TempSmolfile {
    fn write(contents: &str) -> Result<Self, String> {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        // Best-effort uniqueness: nanos + pid is plenty for sequential
        // create calls in this process; the global CLI lock serializes
        // smolvm invocations anyway.
        let name = format!(
            "smolvm-desktop-policy-{}-{}.smolfile",
            std::process::id(),
            nanos
        );
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, contents)
            .map_err(|e| format!("failed to write temp smolfile {}: {e}", path.display()))?;
        Ok(Self { path })
    }

    fn path_str(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }
}

impl Drop for TempSmolfile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// If either `restart` or `health` is set, render the policy-only Smolfile
/// to a tempfile and append `--smolfile <path>` to `args`. The returned
/// guard MUST be held for the lifetime of the CLI call so the file isn't
/// deleted before smolvm reads it.
fn maybe_append_policy_smolfile(
    args: &mut Vec<String>,
    restart: Option<&RestartSpec>,
    health: Option<&HealthSpec>,
) -> Result<Option<TempSmolfile>, String> {
    let Some(toml) = smolfile_gen::to_policy_smolfile(restart, health) else {
        return Ok(None);
    };
    let guard = TempSmolfile::write(&toml)?;
    args.push("--smolfile".into());
    args.push(guard.path_str());
    Ok(Some(guard))
}

/// Append `--secret-env GUEST=HOST_VAR` / `--secret-file GUEST=/abs/path` /
/// `--secret-keychain GUEST=SERVICE[/ACCOUNT]` flags. The value is resolved
/// on the host at launch and never persisted to the machine record. Rows with
/// a blank guest name or blank source value are skipped; the UI validates
/// upstream.
fn append_secret_flags(args: &mut Vec<String>, secrets: &[crate::types::SecretRefMapping]) {
    for s in secrets {
        let key = s.env_name.trim();
        let value = s.value.trim();
        if key.is_empty() || value.is_empty() {
            continue;
        }
        let flag = match s.source.as_str() {
            "file" => "--secret-file",
            "keychain" => "--secret-keychain",
            // Default to env for "env" and any unexpected value.
            _ => "--secret-env",
        };
        args.push(flag.into());
        args.push(format!("{key}={value}"));
    }
}

#[tauri::command]
pub async fn list_machines() -> Result<Vec<Machine>, String> {
    let json = cli::run_checked(&["machine", "ls", "-v", "--json"]).await?;
    let mut machines = parser::parse_machines(&json)?;

    // JSON doesn't expose env vars; fall back to the text `ls -v` form and
    // merge in the extras. The text form also provides older-version
    // fallbacks for fields that may be absent from JSON.
    if !machines.is_empty() {
        if let Ok(text) = cli::run_checked(&["machine", "ls", "-v"]).await {
            let extras = parser::parse_machine_extras(&text);
            for m in machines.iter_mut() {
                if let Some(e) = extras.get(&m.name) {
                    m.env_count = e.env_count;
                    if m.mounts.is_empty() && !e.mounts.is_empty() {
                        m.mounts = e.mounts.clone();
                        m.mount_count = m.mounts.len() as u32;
                    }
                    if m.ports.is_empty() && !e.ports.is_empty() {
                        m.ports = e.ports.clone();
                        m.port_count = m.ports.len() as u32;
                    }
                    if m.created.is_none() {
                        m.created = e.created.clone();
                    }
                    if m.pid.is_none() {
                        m.pid = e.pid;
                    }
                    if e.network == Some(true) {
                        m.network = true;
                    }
                    if !m.gpu {
                        if let Some(gpu) = e.gpu {
                            m.gpu = gpu;
                        }
                        if m.gpu_vram_mib.is_none() {
                            m.gpu_vram_mib = e.gpu_vram_mib;
                        }
                    }
                }
            }
        }
    }

    Ok(machines)
}

#[tauri::command]
pub async fn start_machine(name: String) -> Result<(), String> {
    cli::run_checked(&["machine", "start", "-n", &name]).await?;
    Ok(())
}

#[tauri::command]
pub async fn stop_machine(name: String) -> Result<(), String> {
    // Stop the supervisor first — otherwise its restart loop races us and
    // brings the VM back up right after we stop it.
    supervisor::stop_for_machine(&name).await;
    exec::kill_sessions_for(&name);
    cli::run_checked(&["machine", "stop", "-n", &name]).await?;
    Ok(())
}

#[tauri::command]
pub async fn delete_machine(name: String) -> Result<(), String> {
    supervisor::stop_for_machine(&name).await;
    exec::kill_sessions_for(&name);
    cli::run_checked(&["machine", "delete", "--name", &name, "-f"]).await?;
    Ok(())
}

#[tauri::command]
pub async fn inspect_machine(name: String) -> Result<MachineInspect, String> {
    let out = cli::run_checked(&["machine", "ls", "-v", "--json"]).await?;
    let raw: serde_json::Value =
        serde_json::from_str(out.trim()).map_err(|e| format!("parse inspect json: {e}"))?;
    let arr = raw
        .as_array()
        .ok_or_else(|| "expected JSON array".to_string())?;
    let entry = arr
        .iter()
        .find(|v| v.get("name").and_then(|n| n.as_str()) == Some(name.as_str()))
        .ok_or_else(|| format!("machine `{name}` not found"))?;
    Ok(MachineInspect {
        name: name.clone(),
        raw: entry.clone(),
    })
}

#[tauri::command]
pub async fn create_machine(config: MachineConfig) -> Result<Machine, String> {
    let from_pack = config.from_pack.as_ref().and_then(trim_to_some);
    let smolfile = config.smolfile.as_ref().and_then(trim_to_some);
    let image = config.image.as_ref().and_then(trim_to_some);

    let mut args: Vec<String> = vec!["machine".into(), "create".into()];

    // The machine name is a flag on smolvm 1.45+; bare positionals are now
    // parsed as the workload command and rejected unless after `--`.
    if let Some(name) = config.name.as_ref().and_then(trim_to_some) {
        args.push("--name".into());
        args.push(name);
    }

    // Import sources: `--from` conflicts with `--image`; a `--smolfile` may
    // accompany either (it overrides the artifact/image defaults).
    if let Some(from) = from_pack.as_ref() {
        args.push("--from".into());
        args.push(pack::resolve_pack_source(from)?);
        if let Some(at) = config.at_generation.as_ref().and_then(trim_to_some) {
            args.push("--at".into());
            args.push(at);
        }
    }
    if from_pack.is_none() {
        if let Some(image) = image.as_ref() {
            args.push("--image".into());
            args.push(image.clone());
        }
    }
    if let Some(sf) = smolfile.as_ref() {
        args.push("--smolfile".into());
        args.push(sf.clone());
    }

    if config.network {
        args.push("--net".into());
    }
    if let Some(cpus) = config.cpus {
        args.push("--cpus".into());
        args.push(cpus.to_string());
    }
    if let Some(mem) = config.memory_mb {
        args.push("--mem".into());
        args.push(mem.to_string());
    }
    if let Some(storage) = config.storage_gib {
        args.push("--storage".into());
        args.push(storage.to_string());
    }
    if let Some(overlay) = config.overlay_gib {
        args.push("--overlay".into());
        args.push(overlay.to_string());
    }
    if let Some(v) = config.block_io.as_ref().and_then(trim_to_some) {
        args.push("--block-io".into());
        args.push(v);
    }
    if let Some(v) = config.disk_durability.as_ref().and_then(trim_to_some) {
        args.push("--disk-durability".into());
        args.push(v);
    }
    if config.ssh_agent {
        args.push("--ssh-agent".into());
    }
    if config.allow_system_mounts {
        args.push("--allow-system-mounts".into());
    }
    for env in &config.env {
        if let Some((k, v)) = normalize_env(&env.key, &env.value) {
            args.push("--env".into());
            args.push(format!("{k}={v}"));
        }
    }
    for (k, v) in &config.labels {
        let k = k.trim();
        if !k.is_empty() {
            args.push("--label".into());
            args.push(format!("{k}={v}"));
        }
    }
    for vol in &config.volumes {
        if let Some(spec) = format_volume(vol) {
            args.push("--volume".into());
            args.push(spec);
        }
    }
    for p in &config.ports {
        args.push("--port".into());
        args.push(format_port(p));
    }
    if let Some(dns) = config.dns.as_ref().and_then(trim_to_some) {
        args.push("--dns".into());
        args.push(dns);
    }
    for opt in &config.dns_options {
        let t = opt.trim();
        if !t.is_empty() {
            args.push("--dns-option".into());
            args.push(t.to_string());
        }
    }
    if let Some(net) = config.network_name.as_ref().and_then(trim_to_some) {
        args.push("--network".into());
        args.push(net);
    }
    for host in &config.allow_hosts {
        let t = host.trim();
        if !t.is_empty() {
            args.push("--allow-host".into());
            args.push(t.to_string());
        }
    }
    for pat in &config.allow_host_patterns {
        let t = pat.trim();
        if !t.is_empty() {
            args.push("--allow-host-pattern".into());
            args.push(t.to_string());
        }
    }
    for cidr in &config.allow_cidrs {
        let t = cidr.trim();
        if !t.is_empty() {
            args.push("--allow-cidr".into());
            args.push(t.to_string());
        }
    }
    for cidr in &config.deny_cidrs {
        let t = cidr.trim();
        if !t.is_empty() {
            args.push("--deny-cidr".into());
            args.push(t.to_string());
        }
    }
    for udp in &config.allow_udp {
        let t = udp.trim();
        if !t.is_empty() {
            args.push("--allow-udp".into());
            args.push(t.to_string());
        }
    }
    if config.block_private {
        args.push("--block-private".into());
    }
    for cidr in &config.allow_private {
        let t = cidr.trim();
        if !t.is_empty() {
            args.push("--allow-private".into());
            args.push(t.to_string());
        }
    }
    if config.enforce_sni {
        args.push("--enforce-sni".into());
    }
    if config.auto_ports {
        args.push("--auto-ports".into());
    }
    for p in &config.auto_ports_exclude {
        let t = p.trim();
        if !t.is_empty() {
            args.push("--auto-ports-exclude".into());
            args.push(t.to_string());
        }
    }
    for cmd in &config.init_commands {
        let trimmed = cmd.trim();
        if !trimmed.is_empty() {
            args.push("--init".into());
            args.push(trimmed.to_string());
        }
    }
    if let Some(workdir) = config.workdir.as_ref().and_then(trim_to_some) {
        args.push("--workdir".into());
        args.push(workdir);
    }
    if let Some(user) = config.user.as_ref().and_then(trim_to_some) {
        args.push("--user".into());
        args.push(user);
    }
    if config.gpu.unwrap_or(false) {
        args.push("--gpu".into());
    }
    if let Some(vram) = config.gpu_vram_mib {
        args.push("--gpu-vram".into());
        args.push(vram.to_string());
    }
    if config.rosetta {
        args.push("--rosetta".into());
    }
    if config.nested {
        args.push("--nested".into());
    }
    if config.no_workspace {
        args.push("--no-workspace".into());
    }
    if let Some(platform) = config.oci_platform.as_ref().and_then(trim_to_some) {
        args.push("--oci-platform".into());
        args.push(platform);
    }
    if config.use_host_proxy {
        args.push("--use-host-proxy".into());
    }
    if config.trust_host_certs {
        args.push("--trust-host-certs".into());
    }
    for path in &config.extra_ca_roots {
        let t = path.trim();
        if !t.is_empty() {
            args.push("--extra-ca-roots".into());
            args.push(t.to_string());
        }
    }
    if config.cuda {
        args.push("--cuda".into());
    }
    if config.auto_graph {
        args.push("--auto-graph".into());
    }
    if config.docker_socket {
        args.push("--docker-socket".into());
    }
    if let Some(shm) = config.shm_size.as_ref().and_then(trim_to_some) {
        args.push("--shm-size".into());
        args.push(shm);
    }
    if let Some(max_size) = config.max_image_size.as_ref().and_then(trim_to_some) {
        args.push("--max-image-size".into());
        args.push(max_size);
    }
    for disk in &config.disk {
        let t = disk.trim();
        if !t.is_empty() {
            args.push("--disk".into());
            args.push(t.to_string());
        }
    }
    if let Some(v) = config.storage_volume.as_ref().and_then(trim_to_some) {
        args.push("--storage-volume".into());
        args.push(v);
    }
    if let Some(v) = config.volume_fs.as_ref().and_then(trim_to_some) {
        args.push("--volume-fs".into());
        args.push(v);
    }
    if let Some(v) = config
        .volume_data_key_file
        .as_ref()
        .and_then(trim_to_some)
    {
        args.push("--volume-data-key-file".into());
        args.push(v);
    }
    if let Some(v) = config.volume_namespace.as_ref().and_then(trim_to_some) {
        args.push("--volume-namespace".into());
        args.push(v);
    }
    if let Some(n) = config.volume_iops_cap {
        args.push("--volume-iops-cap".into());
        args.push(n.to_string());
    }
    if let Some(n) = config.volume_mbps_cap {
        args.push("--volume-mbps-cap".into());
        args.push(n.to_string());
    }
    if let Some(v) = config.cache_disk.as_ref().and_then(trim_to_some) {
        args.push("--cache-disk".into());
        args.push(v);
    }
    if let Some(n) = config.restore_cache_entries {
        args.push("--restore-cache-entries".into());
        args.push(n.to_string());
    }
    if let Some(n) = config.restore_cache_gib {
        args.push("--restore-cache-gib".into());
        args.push(n.to_string());
    }
    if let Some(v) = config.net_backend.as_ref().and_then(trim_to_some) {
        args.push("--net-backend".into());
        args.push(v);
    }
    if let Some(v) = config.guest_subnet.as_ref().and_then(trim_to_some) {
        args.push("--guest-subnet".into());
        args.push(v);
    }
    for cred in &config.credential {
        let t = cred.trim();
        if !t.is_empty() {
            args.push("--credential".into());
            args.push(t.to_string());
        }
    }
    if config.outbound_localhost_only {
        args.push("--outbound-localhost-only".into());
    }
    for sock in &config.expose_socket {
        let t = sock.trim();
        if !t.is_empty() {
            args.push("--expose-socket".into());
            args.push(t.to_string());
        }
    }
    for sock in &config.mount_socket {
        let t = sock.trim();
        if !t.is_empty() {
            args.push("--mount-socket".into());
            args.push(t.to_string());
        }
    }
    for dev in &config.serial {
        let t = dev.trim();
        if !t.is_empty() {
            args.push("--serial".into());
            args.push(t.to_string());
        }
    }
    if config.stop_on_exit {
        args.push("--stop-on-exit".into());
    }
    if let Some(sig) = config.stop_signal.as_ref().and_then(trim_to_some) {
        args.push("--stop-signal".into());
        args.push(sig);
    }
    if let Some(t) = config.stop_timeout {
        args.push("--stop-timeout".into());
        args.push(t.to_string());
    }
    if config.keep_identity {
        args.push("--keep-identity".into());
    }

    // Host-resolved secret refs compose additively with any source, including
    // a user-supplied `--smolfile`/`--from`.
    append_secret_flags(&mut args, &config.secrets);

    // Policy authored in the dialog → generate a tiny policy-only Smolfile
    // and append `--smolfile <tempfile>`. Skip when the user already picked
    // a Smolfile source: their file is authoritative for restart/health, and
    // stacking two `--smolfile` flags is invalid.
    let _policy_guard = if smolfile_pref(&config).is_none() {
        maybe_append_policy_smolfile(
            &mut args,
            config.restart.as_ref(),
            config.health.as_ref(),
        )?
    } else {
        None
    };

    // Trailing workload command after `--`.
    if let Some(cmd) = config.command.as_ref().and_then(trim_to_some) {
        let parts = split_command_line(&cmd);
        if !parts.is_empty() {
            args.push("--".into());
            args.extend(parts);
        }
    }

    // Snapshot existing machine names before the call, for fallback
    // identification if smolvm generates or adopts a different name.
    let before: std::collections::HashSet<String> = list_machines()
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|m| m.name)
        .collect();

    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    cli::run_checked(&arg_refs).await?;

    let after = list_machines().await?;
    if let Some(name) = config.name.as_ref().and_then(trim_to_some) {
        if let Some(m) = after.iter().find(|m| m.name == name) {
            return Ok(m.clone());
        }
    }
    let new_machine = after
        .iter()
        .find(|m| !before.contains(&m.name))
        .cloned()
        .ok_or_else(|| "machine created but could not be identified afterward".to_string())?;
    Ok(new_machine)
}

/// Return the user-selected smolfile path (if any) so policy generation can
/// avoid stacking two `--smolfile` flags.
fn smolfile_pref(config: &MachineConfig) -> Option<String> {
    config.smolfile.as_ref().and_then(trim_to_some)
}

#[tauri::command]
pub async fn update_machine(name: String, patch: MachinePatch) -> Result<Machine, String> {
    // Pre-check: smolvm requires the VM to be stopped for most edits. Surface
    // a clear message instead of letting the upstream error leak through.
    let machines = list_machines().await?;
    let current = machines
        .iter()
        .find(|m| m.name == name)
        .ok_or_else(|| format!("machine `{name}` not found"))?;
    let busy = matches!(
        current.status,
        MachineStatus::Running
            | MachineStatus::Starting
            | MachineStatus::Paused
            | MachineStatus::Pausing
            | MachineStatus::Frozen
    );
    // smolvm 1.45 allows labels, env vars, egress policy and TCP port
    // mappings to change on a running machine; everything else needs it stopped.
    let touches_stopped_only = patch.cpus.is_some()
        || patch.memory_mb.is_some()
        || patch.network == Some(false)
        || patch.workdir.is_some()
        || patch.gpu.is_some()
        || patch.rosetta.is_some()
        || patch.storage_gib.is_some()
        || patch.overlay_gib.is_some()
        || !patch.add_volumes.is_empty()
        || !patch.remove_volumes.is_empty()
        || patch.allow_system_mounts
        || patch.auto_ports.is_some()
        || !patch.auto_ports_exclude.is_empty()
        || patch.block_io.is_some()
        || patch.disk_durability.is_some()
        || !patch.dns_options.is_empty()
        || patch.clear_dns_options
        || patch.shm_size.is_some()
        || !patch.extra_ca_roots.is_empty()
        || patch.remove_extra_ca_roots
        || !patch.allow_private.is_empty()
        || !patch.remove_allow_private.is_empty()
        || patch.reset_allow_private
        || patch.no_egress_interceptor
        || patch.command.is_some();
    if busy && touches_stopped_only {
        return Err(format!(
            "machine `{name}` is running — stop it before editing"
        ));
    }
    if busy {
        let state_label = current
            .state
            .clone()
            .unwrap_or_else(|| format!("{:?}", current.status).to_lowercase());
        let cats = touches_live_categories(&patch);
        if current.status != MachineStatus::Running {
            // Paused/pausing/frozen: smolvm's `changes_only_labels()` runs
            // before the state check, so labels apply in any state; every
            // other setting needs a stopped machine.
            if cats != [true, false, false, false] {
                return Err(format!(
                    "machine `{name}` is {state_label} — stop it before editing (only labels can change while it is not running)"
                ));
            }
        } else {
            let changes_udp = patch
                .add_ports
                .iter()
                .any(|p| p.protocol.eq_ignore_ascii_case("udp"))
                || patch
                    .remove_ports
                    .iter()
                    .any(|p| p.trim().to_ascii_lowercase().ends_with("/udp"));
            if changes_udp {
                return Err(format!(
                    "machine `{name}` is running — published UDP ports cannot change until it is stopped"
                ));
            }
            // smolvm 1.45 takes a live update only when it changes exactly one
            // of {labels, env, ports, egress} and nothing else. The dialog may
            // send several at once, so split them into sequential
            // single-category updates instead of letting upstream reject the
            // mix.
            if live_category_count(&patch) > 1 {
                for sub in split_live_patches(&patch) {
                    let args = build_update_args(&name, &sub);
                    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
                    cli::run_checked(&arg_refs).await?;
                }
                return refetch_machine(&name).await;
            }
        }
    }

    let args = build_update_args(&name, &patch);
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    cli::run_checked(&arg_refs).await?;

    refetch_machine(&name).await
}

/// True when the patch touches only fields a running machine accepts
/// (`UpdateCmd::changed_settings` minus the `other` bucket).
fn touches_live_categories(patch: &MachinePatch) -> [bool; 4] {
    let labels = !patch.add_labels.is_empty() || !patch.remove_labels.is_empty();
    let env = !patch.add_env.is_empty() || !patch.remove_env.is_empty();
    let ports = !patch.add_ports.is_empty() || !patch.remove_ports.is_empty();
    let egress = patch.network == Some(true)
        || patch.outbound_localhost_only
        || patch.reset_allow_list
        || !patch.allow_hosts.is_empty()
        || !patch.allow_host_patterns.is_empty()
        || !patch.allow_cidrs.is_empty()
        || !patch.remove_allow_hosts.is_empty()
        || !patch.remove_allow_cidrs.is_empty()
        || !patch.allow_udp.is_empty()
        || !patch.remove_allow_udp.is_empty();
    [labels, env, ports, egress]
}

fn live_category_count(patch: &MachinePatch) -> usize {
    touches_live_categories(patch)
        .into_iter()
        .filter(|c| *c)
        .count()
}

/// Split a multi-category patch into one patch per live category, in the
/// order labels → env → ports → egress. Each piece is a valid live update.
fn split_live_patches(patch: &MachinePatch) -> Vec<MachinePatch> {
    let [labels, env, ports, egress] = touches_live_categories(patch);
    let mut out = Vec::new();
    if labels {
        out.push(MachinePatch {
            add_labels: patch.add_labels.clone(),
            remove_labels: patch.remove_labels.clone(),
            ..Default::default()
        });
    }
    if env {
        out.push(MachinePatch {
            add_env: patch.add_env.clone(),
            remove_env: patch.remove_env.clone(),
            ..Default::default()
        });
    }
    if ports {
        out.push(MachinePatch {
            add_ports: patch.add_ports.clone(),
            remove_ports: patch.remove_ports.clone(),
            ..Default::default()
        });
    }
    if egress {
        out.push(MachinePatch {
            network: if patch.network == Some(true) {
                Some(true)
            } else {
                None
            },
            outbound_localhost_only: patch.outbound_localhost_only,
            reset_allow_list: patch.reset_allow_list,
            allow_hosts: patch.allow_hosts.clone(),
            allow_host_patterns: patch.allow_host_patterns.clone(),
            allow_cidrs: patch.allow_cidrs.clone(),
            remove_allow_hosts: patch.remove_allow_hosts.clone(),
            remove_allow_cidrs: patch.remove_allow_cidrs.clone(),
            allow_udp: patch.allow_udp.clone(),
            remove_allow_udp: patch.remove_allow_udp.clone(),
            ..Default::default()
        });
    }
    out
}

/// Build the `smolvm machine update --name <NAME> ...` argv. Only fields
/// explicitly set in the patch are emitted; everything else is left for
/// upstream to preserve.
fn build_update_args(name: &str, patch: &MachinePatch) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "machine".into(),
        "update".into(),
        "--name".into(),
        name.to_string(),
    ];

    if let Some(cpus) = patch.cpus {
        args.push("--cpus".into());
        args.push(cpus.to_string());
    }
    if let Some(mem) = patch.memory_mb {
        args.push("--mem".into());
        args.push(mem.to_string());
    }
    match patch.network {
        Some(true) => args.push("--net".into()),
        Some(false) => args.push("--no-net".into()),
        None => {}
    }
    if let Some(workdir) = patch.workdir.as_ref() {
        let t = workdir.trim();
        if !t.is_empty() {
            args.push("--workdir".into());
            args.push(t.to_string());
        }
    }
    match patch.gpu {
        Some(true) => args.push("--gpu".into()),
        Some(false) => args.push("--no-gpu".into()),
        None => {}
    }
    if let Some(storage) = patch.storage_gib {
        args.push("--storage".into());
        args.push(storage.to_string());
    }
    if let Some(overlay) = patch.overlay_gib {
        args.push("--overlay".into());
        args.push(overlay.to_string());
    }
    if patch.allow_system_mounts {
        args.push("--allow-system-mounts".into());
    }
    match patch.auto_ports {
        Some(true) => args.push("--auto-ports".into()),
        Some(false) => args.push("--no-auto-ports".into()),
        None => {}
    }
    for p in &patch.auto_ports_exclude {
        let t = p.trim();
        if !t.is_empty() {
            args.push("--auto-ports-exclude".into());
            args.push(t.to_string());
        }
    }
    match patch.rosetta {
        Some(true) => args.push("--rosetta".into()),
        Some(false) => args.push("--no-rosetta".into()),
        None => {}
    }
    if let Some(v) = patch.block_io.as_ref().and_then(trim_to_some) {
        args.push("--block-io".into());
        args.push(v);
    }
    if let Some(v) = patch.disk_durability.as_ref().and_then(trim_to_some) {
        args.push("--disk-durability".into());
        args.push(v);
    }
    for opt in &patch.dns_options {
        let t = opt.trim();
        if !t.is_empty() {
            args.push("--dns-option".into());
            args.push(t.to_string());
        }
    }
    if patch.clear_dns_options {
        args.push("--clear-dns-options".into());
    }
    if let Some(shm) = patch.shm_size.as_ref().and_then(trim_to_some) {
        args.push("--shm-size".into());
        args.push(shm);
    }
    for path in &patch.extra_ca_roots {
        let t = path.trim();
        if !t.is_empty() {
            args.push("--extra-ca-roots".into());
            args.push(t.to_string());
        }
    }
    if patch.remove_extra_ca_roots {
        args.push("--remove-extra-ca-roots".into());
    }
    if patch.no_egress_interceptor {
        args.push("--no-egress-interceptor".into());
    }
    for h in &patch.allow_hosts {
        let t = h.trim();
        if !t.is_empty() {
            args.push("--allow-host".into());
            args.push(t.to_string());
        }
    }
    for p in &patch.allow_host_patterns {
        let t = p.trim();
        if !t.is_empty() {
            args.push("--allow-host-pattern".into());
            args.push(t.to_string());
        }
    }
    for c in &patch.allow_cidrs {
        let t = c.trim();
        if !t.is_empty() {
            args.push("--allow-cidr".into());
            args.push(t.to_string());
        }
    }
    for h in &patch.remove_allow_hosts {
        let t = h.trim();
        if !t.is_empty() {
            args.push("--remove-allow-host".into());
            args.push(t.to_string());
        }
    }
    for c in &patch.remove_allow_cidrs {
        let t = c.trim();
        if !t.is_empty() {
            args.push("--remove-allow-cidr".into());
            args.push(t.to_string());
        }
    }
    for u in &patch.allow_udp {
        let t = u.trim();
        if !t.is_empty() {
            args.push("--allow-udp".into());
            args.push(t.to_string());
        }
    }
    for u in &patch.remove_allow_udp {
        let t = u.trim();
        if !t.is_empty() {
            args.push("--remove-allow-udp".into());
            args.push(t.to_string());
        }
    }
    if patch.outbound_localhost_only {
        args.push("--outbound-localhost-only".into());
    }
    if patch.reset_allow_list {
        args.push("--reset-allow-list".into());
    }
    for c in &patch.allow_private {
        let t = c.trim();
        if !t.is_empty() {
            args.push("--allow-private".into());
            args.push(t.to_string());
        }
    }
    for c in &patch.remove_allow_private {
        let t = c.trim();
        if !t.is_empty() {
            args.push("--remove-allow-private".into());
            args.push(t.to_string());
        }
    }
    if patch.reset_allow_private {
        args.push("--reset-allow-private".into());
    }

    for vol in &patch.add_volumes {
        if let Some(spec) = format_volume(vol) {
            args.push("--volume".into());
            args.push(spec);
        }
    }
    for v in &patch.remove_volumes {
        let t = v.trim();
        if !t.is_empty() {
            args.push("--remove-volume".into());
            args.push(t.to_string());
        }
    }
    for p in &patch.add_ports {
        args.push("--port".into());
        args.push(format_port(p));
    }
    for p in &patch.remove_ports {
        let t = p.trim();
        if !t.is_empty() {
            args.push("--remove-port".into());
            args.push(t.to_string());
        }
    }
    for env in &patch.add_env {
        if let Some((k, v)) = normalize_env(&env.key, &env.value) {
            args.push("--env".into());
            args.push(format!("{k}={v}"));
        }
    }
    for k in &patch.remove_env {
        let key = k.trim().to_uppercase();
        if !key.is_empty() {
            args.push("--remove-env".into());
            args.push(key);
        }
    }
    for (k, v) in &patch.add_labels {
        let k = k.trim();
        if !k.is_empty() {
            args.push("--label".into());
            args.push(format!("{k}={v}"));
        }
    }
    for k in &patch.remove_labels {
        let key = k.trim();
        if !key.is_empty() {
            args.push("--remove-label".into());
            args.push(key.to_string());
        }
    }
    if let Some(cmd) = patch.command.as_ref().and_then(trim_to_some) {
        let parts = split_command_line(&cmd);
        if !parts.is_empty() {
            args.push("--".into());
            args.extend(parts);
        }
    }

    args
}

#[tauri::command]
pub async fn run_machine(config: RunConfig) -> Result<String, String> {
    let from_pack = config.from_pack.as_ref().and_then(trim_to_some);
    let smolfile = config.smolfile.as_ref().and_then(trim_to_some);
    let detach = config.detach.unwrap_or(true);
    let mut args: Vec<String> = vec!["machine".into(), "run".into()];

    if let Some(from) = from_pack.as_ref() {
        if smolfile.is_some() {
            return Err("`--from` cannot be combined with a Smolfile in `machine run`".to_string());
        }
        args.push("--from".into());
        args.push(pack::resolve_pack_source(from)?);
    } else {
        if detach {
            args.push("-d".into());
            if let Some(name) = config.name.as_ref().and_then(trim_to_some) {
                args.push("--name".into());
                args.push(name);
            }
        }
        if let Some(image) = trim_to_some(&config.image) {
            args.push("--image".into());
            args.push(image);
        }
        if let Some(sf) = smolfile.as_ref() {
            args.push("--smolfile".into());
            args.push(sf.clone());
        }
    }

    // Flags accepted by both `machine run` and its `--from` pack runner.
    if let Some(timeout) = config.timeout.as_ref().and_then(trim_to_some) {
        args.push("--timeout".into());
        args.push(timeout);
    }
    if config.network {
        args.push("--net".into());
    }
    if let Some(backend) = config.net_backend.as_ref().and_then(trim_to_some) {
        args.push("--net-backend".into());
        args.push(backend);
    }
    if config.interactive {
        args.push("-i".into());
    }
    if config.interactive || config.tty {
        args.push("-t".into());
    }
    if let Some(cpus) = config.cpus {
        args.push("--cpus".into());
        args.push(cpus.to_string());
    }
    if let Some(mem) = config.memory_mb {
        args.push("--mem".into());
        args.push(mem.to_string());
    }
    if let Some(storage) = config.storage_gib {
        args.push("--storage".into());
        args.push(storage.to_string());
    }
    if let Some(overlay) = config.overlay_gib {
        args.push("--overlay".into());
        args.push(overlay.to_string());
    }
    if let Some(v) = config.block_io.as_ref().and_then(trim_to_some) {
        args.push("--block-io".into());
        args.push(v);
    }
    if config.ssh_agent {
        args.push("--ssh-agent".into());
    }
    if config.allow_system_mounts {
        args.push("--allow-system-mounts".into());
    }
    if config.cuda {
        args.push("--cuda".into());
    }
    if config.auto_graph {
        args.push("--auto-graph".into());
    }
    for env in &config.env {
        if let Some((k, v)) = normalize_env(&env.key, &env.value) {
            args.push("--env".into());
            args.push(format!("{k}={v}"));
        }
    }
    for vol in &config.volumes {
        if let Some(spec) = format_volume(vol) {
            args.push("--volume".into());
            args.push(spec);
        }
    }
    for p in &config.ports {
        args.push("--port".into());
        args.push(format_port(p));
    }
    if let Some(dns) = config.dns.as_ref().and_then(trim_to_some) {
        args.push("--dns".into());
        args.push(dns);
    }
    for opt in &config.dns_options {
        let t = opt.trim();
        if !t.is_empty() {
            args.push("--dns-option".into());
            args.push(t.to_string());
        }
    }
    // `machine run --from` rejects egress flags at parse time, so skip the
    // whole policy block for the pack runner.
    if from_pack.is_none() {
        for host in &config.allow_hosts {
            let t = host.trim();
            if !t.is_empty() {
                args.push("--allow-host".into());
                args.push(t.to_string());
            }
        }
        for pat in &config.allow_host_patterns {
            let t = pat.trim();
            if !t.is_empty() {
                args.push("--allow-host-pattern".into());
                args.push(t.to_string());
            }
        }
        for cidr in &config.allow_cidrs {
            let t = cidr.trim();
            if !t.is_empty() {
                args.push("--allow-cidr".into());
                args.push(t.to_string());
            }
        }
        for cidr in &config.deny_cidrs {
            let t = cidr.trim();
            if !t.is_empty() {
                args.push("--deny-cidr".into());
                args.push(t.to_string());
            }
        }
        for udp in &config.allow_udp {
            let t = udp.trim();
            if !t.is_empty() {
                args.push("--allow-udp".into());
                args.push(t.to_string());
            }
        }
        if config.block_private {
            args.push("--block-private".into());
        }
        for cidr in &config.allow_private {
            let t = cidr.trim();
            if !t.is_empty() {
                args.push("--allow-private".into());
                args.push(t.to_string());
            }
        }
        if config.enforce_sni {
            args.push("--enforce-sni".into());
        }
        if config.use_host_proxy {
            args.push("--use-host-proxy".into());
        }
        if config.trust_host_certs {
            args.push("--trust-host-certs".into());
        }
        if config.allow_host_loopback {
            args.push("--allow-host-loopback".into());
        }
        if config.outbound_localhost_only {
            args.push("--outbound-localhost-only".into());
        }
        for path in &config.extra_ca_roots {
            let t = path.trim();
            if !t.is_empty() {
                args.push("--extra-ca-roots".into());
                args.push(t.to_string());
            }
        }
        if let Some(net) = config.network_name.as_ref().and_then(trim_to_some) {
            args.push("--network".into());
            args.push(net);
        }
        for cmd in &config.init_commands {
            let trimmed = cmd.trim();
            if !trimmed.is_empty() {
                args.push("--init".into());
                args.push(trimmed.to_string());
            }
        }
        if config.gpu.unwrap_or(false) {
            args.push("--gpu".into());
        }
        if let Some(vram) = config.gpu_vram_mib {
            args.push("--gpu-vram".into());
            args.push(vram.to_string());
        }
        if config.rosetta {
            args.push("--rosetta".into());
        }
        if config.nested {
            args.push("--nested".into());
        }
        if config.no_workspace {
            args.push("--no-workspace".into());
        }
        if let Some(platform) = config.oci_platform.as_ref().and_then(trim_to_some) {
            args.push("--oci-platform".into());
            args.push(platform);
        }
        if let Some(v) = config.disk_durability.as_ref().and_then(trim_to_some) {
            args.push("--disk-durability".into());
            args.push(v);
        }
        if let Some(v) = config.guest_subnet.as_ref().and_then(trim_to_some) {
            args.push("--guest-subnet".into());
            args.push(v);
        }
        if let Some(v) = config.max_image_size.as_ref().and_then(trim_to_some) {
            args.push("--max-image-size".into());
            args.push(v);
        }
        if let Some(ttl) = config.seed_digest_ttl {
            args.push("--seed-digest-ttl".into());
            args.push(ttl.to_string());
        }
        for disk in &config.disk {
            let t = disk.trim();
            if !t.is_empty() {
                args.push("--disk".into());
                args.push(t.to_string());
            }
        }
        if let Some(v) = config.cache_disk.as_ref().and_then(trim_to_some) {
            args.push("--cache-disk".into());
            args.push(v);
        }
        for sock in &config.expose_socket {
            let t = sock.trim();
            if !t.is_empty() {
                args.push("--expose-socket".into());
                args.push(t.to_string());
            }
        }
        for sock in &config.mount_socket {
            let t = sock.trim();
            if !t.is_empty() {
                args.push("--mount-socket".into());
                args.push(t.to_string());
            }
        }
        for dev in &config.serial {
            let t = dev.trim();
            if !t.is_empty() {
                args.push("--serial".into());
                args.push(t.to_string());
            }
        }
        if config.auto_ports {
            args.push("--auto-ports".into());
        }
        for p in &config.auto_ports_exclude {
            let t = p.trim();
            if !t.is_empty() {
                args.push("--auto-ports-exclude".into());
                args.push(t.to_string());
            }
        }
        if config.docker_socket {
            args.push("--docker-socket".into());
        }
        if config.docker_config {
            args.push("--docker-config".into());
        }
        if let Some(shm) = config.shm_size.as_ref().and_then(trim_to_some) {
            args.push("--shm-size".into());
            args.push(shm);
        }
        if config.unprivileged {
            args.push("--unprivileged".into());
        }
        if config.no_init_cache {
            args.push("--no-init-cache".into());
        }
        if config.rebuild_init_cache {
            args.push("--rebuild-init-cache".into());
        }
        if config.oci_cache {
            args.push("--oci-cache".into());
        }
        // Image-pull proxy. `machine run` performs the pull, so the flags live
        // here (not on `create`, which doesn't pull).
        if let Some(proxy) = config.proxy.as_ref().and_then(trim_to_some) {
            args.push("--proxy".into());
            args.push(proxy);
        }
        if let Some(no_proxy) = config.no_proxy.as_ref().and_then(trim_to_some) {
            args.push("--no-proxy".into());
            args.push(no_proxy);
        }
        // Host-resolved secret refs (conflicts with `--from`).
        append_secret_flags(&mut args, &config.secrets);
    }
    // `--credential` is accepted by the parser alongside `--from`, but the
    // one-shot pack runner refuses it with a clear error, so always forward.
    for cred in &config.credential {
        let t = cred.trim();
        if !t.is_empty() {
            args.push("--credential".into());
            args.push(t.to_string());
        }
    }
    if let Some(workdir) = config.workdir.as_ref().and_then(trim_to_some) {
        args.push("--workdir".into());
        args.push(workdir);
    }
    if let Some(user) = config.user.as_ref().and_then(trim_to_some) {
        args.push("--user".into());
        args.push(user);
    }

    // Policy authored in the dialog (ephemeral path). `machine run --from`
    // conflicts with `--smolfile`, and a user-smolfile is authoritative.
    let _policy_guard = if from_pack.is_none() && smolfile.is_none() {
        maybe_append_policy_smolfile(
            &mut args,
            config.restart.as_ref(),
            config.health.as_ref(),
        )?
    } else {
        None
    };

    if let Some(cmd) = config.command.as_ref().and_then(trim_to_some) {
        let parts = split_command_line(&cmd);
        if !parts.is_empty() {
            args.push("--".into());
            args.extend(parts);
        }
    }

    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = cli::run_checked(&arg_refs).await?;
    Ok(out.trim().to_string())
}

/// Pre-flight check used by `exec`/tasks: ask `smolvm machine status --json`
/// (which probes the VM via vsock instead of trusting the cached list state)
/// and require `state == "running"`.
pub async fn ensure_machine_running(name: &str) -> Result<(), String> {
    let json = cli::run_checked(&["machine", "status", "--name", name, "--json"]).await?;
    let machine = parser::parse_machine(&json)?;
    if machine.status == MachineStatus::Running {
        Ok(())
    } else {
        let state = machine
            .state
            .clone()
            .unwrap_or_else(|| "unknown".to_string());
        Err(format!("machine '{name}' is not reachable (state: {state})"))
    }
}

async fn refetch_machine(name: &str) -> Result<Machine, String> {
    let all = list_machines().await?;
    all.into_iter()
        .find(|m| m.name == name)
        .ok_or_else(|| format!("machine `{name}` not found after update"))
}

fn trim_to_some(s: &String) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

/// Upper-cases and validates an env var name. Returns `Some((KEY, value))` if
/// the key is a POSIX-compliant identifier (starts with letter/underscore,
/// followed by letters/digits/underscores), else `None`.
fn normalize_env(key: &str, value: &str) -> Option<(String, String)> {
    let k = key.trim().to_uppercase();
    if k.is_empty() {
        return None;
    }
    let mut chars = k.chars();
    let first = chars.next()?;
    if !(first.is_ascii_alphabetic() || first == '_') {
        return None;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    Some((k, value.to_string()))
}

/// Format a `--volume` spec for `create`/`update`/`run`.
fn format_volume(vol: &VolumeMount) -> Option<String> {
    let host = vol.host_path.trim();
    let guest = vol.guest_path.trim();
    if host.is_empty() && guest.is_empty() {
        return None;
    }
    if host.is_empty() {
        return Some(guest.to_string());
    }
    if guest.is_empty() {
        return Some(host.to_string());
    }
    let base = format!("{host}:{guest}");
    match vol.effective_mode() {
        "ro" => Some(format!("{base}:ro")),
        "staged" => Some(format!("{base}:staged")),
        _ => Some(base),
    }
}

fn format_port(p: &crate::types::PortMapping) -> String {
    let base = format!("{}:{}", p.host, p.guest);
    if p.protocol.eq_ignore_ascii_case("udp") {
        format!("{base}/udp")
    } else {
        base
    }
}

/// Split a command string into argv tokens, honoring single and double quotes
/// and backslash escapes. Used for trailing workload commands (`-- cmd arg`)
/// so quoted arguments survive instead of being split on whitespace.
pub(crate) fn split_command_line(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut has_token = false;
    let mut quote: Option<char> = None;
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if c == '\\' && q == '"' {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    }
                } else {
                    cur.push(c);
                }
            }
            None => match c {
                '\'' | '"' => {
                    quote = Some(c);
                    has_token = true;
                }
                '\\' => {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                        has_token = true;
                    }
                }
                c if c.is_whitespace() => {
                    if has_token {
                        out.push(std::mem::take(&mut cur));
                        has_token = false;
                    }
                }
                c => {
                    cur.push(c);
                    has_token = true;
                }
            },
        }
    }
    if has_token {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{EnvVar, PortMapping, SecretRefMapping};

    #[test]
    fn update_args_use_name_flag_and_no_gpu_vram() {
        let patch = MachinePatch {
            cpus: Some(2),
            add_env: vec![EnvVar {
                key: "foo".into(),
                value: "bar".into(),
            }],
            ..Default::default()
        };
        let args = build_update_args("vm1", &patch);
        assert_eq!(
            args,
            vec![
                "machine", "update", "--name", "vm1", "--cpus", "2", "--env", "FOO=bar"
            ]
        );
        assert!(!args.iter().any(|a| a == "--gpu-vram"));
    }

    #[test]
    fn update_args_labels_and_command() {
        let mut labels = std::collections::BTreeMap::new();
        labels.insert("owner".into(), "me".into());
        let patch = MachinePatch {
            add_labels: labels,
            remove_labels: vec!["old".into()],
            command: Some("sh -c 'echo hi'".into()),
            ..Default::default()
        };
        let args = build_update_args("vm1", &patch);
        assert_eq!(
            args,
            vec![
                "machine",
                "update",
                "--name",
                "vm1",
                "--label",
                "owner=me",
                "--remove-label",
                "old",
                "--",
                "sh",
                "-c",
                "echo hi",
            ]
        );
    }

    #[test]
    fn secret_flags_cover_keychain() {
        let mut args = Vec::new();
        append_secret_flags(
            &mut args,
            &[
                SecretRefMapping {
                    env_name: "A".into(),
                    source: "env".into(),
                    value: "HOST_A".into(),
                },
                SecretRefMapping {
                    env_name: "B".into(),
                    source: "file".into(),
                    value: "/tmp/b".into(),
                },
                SecretRefMapping {
                    env_name: "C".into(),
                    source: "keychain".into(),
                    value: "svc/acct".into(),
                },
                SecretRefMapping {
                    env_name: "".into(),
                    source: "env".into(),
                    value: "X".into(),
                },
            ],
        );
        assert_eq!(
            args,
            vec![
                "--secret-env",
                "A=HOST_A",
                "--secret-file",
                "B=/tmp/b",
                "--secret-keychain",
                "C=svc/acct",
            ]
        );
    }

    #[test]
    fn volume_and_port_formatting() {
        let ro = VolumeMount {
            host_path: "/tmp".into(),
            guest_path: "/hosttmp".into(),
            readonly: true,
            mode: None,
        };
        assert_eq!(format_volume(&ro).as_deref(), Some("/tmp:/hosttmp:ro"));
        let staged = VolumeMount {
            host_path: "/a".into(),
            guest_path: "/b".into(),
            readonly: false,
            mode: Some("staged".into()),
        };
        assert_eq!(format_volume(&staged).as_deref(), Some("/a:/b:staged"));
        let remote = VolumeMount {
            host_path: "s3://bucket/prefix".into(),
            guest_path: "/data".into(),
            readonly: true,
            mode: None,
        };
        assert_eq!(
            format_volume(&remote).as_deref(),
            Some("s3://bucket/prefix:/data:ro")
        );
        let named = VolumeMount {
            host_path: "agent-data".into(),
            guest_path: "/work".into(),
            readonly: false,
            mode: None,
        };
        assert_eq!(format_volume(&named).as_deref(), Some("agent-data:/work"));
        let port = PortMapping {
            host: 5353,
            guest: 53,
            protocol: "udp".into(),
        };
        assert_eq!(format_port(&port), "5353:53/udp");
    }

    #[test]
    fn splits_quoted_command() {
        assert_eq!(
            split_command_line(r#"sh -c "echo hi there" 'a b'"#),
            vec!["sh", "-c", "echo hi there", "a b"]
        );
    }

    #[test]
    fn counts_and_splits_live_categories() {
        // Nothing set → no live category.
        assert_eq!(live_category_count(&MachinePatch::default()), 0);

        // Stopped-only fields don't count as live categories.
        let stopped_only = MachinePatch {
            cpus: Some(2),
            ..Default::default()
        };
        assert_eq!(live_category_count(&stopped_only), 0);

        // Labels + env + ports + egress together → four categories, split
        // into four single-category patches (each a valid live update).
        let mixed = MachinePatch {
            add_labels: [("kit".to_string(), "git".to_string())]
                .into_iter()
                .collect(),
            add_env: vec![crate::types::EnvVar {
                key: "FOO".into(),
                value: "bar".into(),
            }],
            add_ports: vec![crate::types::PortMapping {
                host: 8080,
                guest: 80,
                protocol: "tcp".into(),
            }],
            allow_hosts: vec!["example.com".into()],
            ..Default::default()
        };
        assert_eq!(live_category_count(&mixed), 4);
        let parts = split_live_patches(&mixed);
        assert_eq!(parts.len(), 4);
        let labels = &parts[0];
        assert!(!labels.add_labels.is_empty());
        assert!(labels.add_env.is_empty() && labels.add_ports.is_empty());
        let env = &parts[1];
        assert_eq!(env.add_env.len(), 1);
        assert!(env.add_labels.is_empty() && env.allow_hosts.is_empty());
        let ports = &parts[2];
        assert_eq!(ports.add_ports.len(), 1);
        assert!(ports.add_env.is_empty() && ports.allow_hosts.is_empty());
        let egress = &parts[3];
        assert_eq!(egress.allow_hosts, vec!["example.com".to_string()]);
        assert!(egress.add_labels.is_empty() && egress.add_env.is_empty());

        // `--no-net` (network: false) is stopped-only, not an egress change.
        let no_net = MachinePatch {
            network: Some(false),
            ..Default::default()
        };
        assert_eq!(live_category_count(&no_net), 0);
        // `--net` (network: true) is an egress change and applies live.
        let net = MachinePatch {
            network: Some(true),
            ..Default::default()
        };
        assert_eq!(live_category_count(&net), 1);
    }
}
