#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "windows")]
pub mod windows;

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

use crate::classifier::{classify_process, current_os, ClassificationInput};
use crate::enrichers::docker::DockerSnapshot;
use crate::enrichers::framework::FrameworkEnricher;
use crate::models::{
    compute_favorite_key, AppCategory, DockerMeta, ManagedAction, PortEntry, PortSnapshot,
    Protocol, ServiceManager, SnapshotCounts, SourceType,
};

#[cfg(target_os = "linux")]
use linux::{collect_raw_sockets, parse_docker_proxy_cmdline};
#[cfg(target_os = "macos")]
use macos::collect_raw_sockets;
#[cfg(target_os = "windows")]
use windows::collect_raw_sockets;

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
struct RawSocketFallback {
    protocol: Protocol,
    port: u16,
    bind_address: String,
    state: String,
    pid: Option<u32>,
    uid: Option<u32>,
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn collect_raw_sockets() -> Vec<RawSocketFallback> {
    Vec::new()
}

#[derive(Debug, Clone)]
pub struct ProcSnapshot {
    pub pid: u32,
    pub ppid: Option<u32>,
    pub uid: Option<u32>,
    pub name: String,
    pub exe_path: Option<String>,
    pub command_line: String,
    pub cwd: Option<String>,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    pub uptime_secs: Option<u64>,
}

enum ResolvedProc<'a> {
    Matched(&'a ProcSnapshot),
    Synthetic {
        name: &'static str,
        command_line: &'static str,
    },
    Unresolved,
}

pub struct PortScanner {
    sys: System,
    enricher: FrameworkEnricher,
}

impl Default for PortScanner {
    fn default() -> Self {
        Self::new()
    }
}

impl PortScanner {
    pub fn new() -> Self {
        Self {
            sys: System::new(),
            enricher: FrameworkEnricher::new(),
        }
    }

    pub fn scan(&mut self) -> PortSnapshot {
        self.scan_with_docker(&DockerSnapshot::default())
    }

    pub fn scan_with_docker(&mut self, docker: &DockerSnapshot) -> PortSnapshot {
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::everything(),
        );

        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let procs: Vec<ProcSnapshot> = self
            .sys
            .processes()
            .iter()
            .map(|(pid, proc_info)| {
                let name = proc_info.name().to_string_lossy().into_owned();
                let exe_path = proc_info
                    .exe()
                    .map(|p| p.to_string_lossy().into_owned())
                    .filter(|s| !s.is_empty());
                let cmd_joined = proc_info
                    .cmd()
                    .iter()
                    .map(|s| s.to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join(" ");
                let command_line = if cmd_joined.trim().is_empty() {
                    name.clone()
                } else {
                    cmd_joined
                };
                let cwd = proc_info
                    .cwd()
                    .map(|p| p.to_string_lossy().into_owned())
                    .filter(|s| !s.is_empty());
                let start = proc_info.start_time();
                let uptime_secs = if start > 0 && now_secs >= start {
                    Some(now_secs - start)
                } else {
                    None
                };

                #[cfg(unix)]
                let uid = proc_info.user_id().map(|u| **u);
                #[cfg(not(unix))]
                let uid = None;

                ProcSnapshot {
                    pid: pid.as_u32(),
                    ppid: proc_info.parent().map(|p| p.as_u32()),
                    uid,
                    name,
                    exe_path,
                    command_line,
                    cwd,
                    cpu_percent: proc_info.cpu_usage(),
                    memory_bytes: proc_info.memory(),
                    uptime_secs,
                }
            })
            .collect();

        let proc_by_pid: HashMap<u32, &ProcSnapshot> =
            procs.iter().map(|p| (p.pid, p)).collect();
        let current_uid = current_process_uid();

        let raw_sockets = collect_raw_sockets();
        let os = current_os();
        let mut seen_ids = HashSet::new();
        let mut seen_socket_ports: HashSet<(Protocol, u16)> = HashSet::new();
        let mut seen_docker_keys: HashSet<(Protocol, String, u16)> = HashSet::new();
        let mut entries = Vec::with_capacity(raw_sockets.len());

        for sock in raw_sockets {
            seen_socket_ports.insert((sock.protocol, sock.port));
            let docker_meta = docker
                .lookup(sock.protocol, &sock.bind_address, sock.port)
                .cloned();
            if docker_meta.is_some() {
                seen_docker_keys.insert((sock.protocol, sock.bind_address.clone(), sock.port));
            }

            let resolved = match sock.pid.and_then(|p| proc_by_pid.get(&p).copied()) {
                Some(p) => ResolvedProc::Matched(p),
                None => resolve_unprivileged_process(
                    &procs,
                    sock.protocol,
                    &sock.bind_address,
                    sock.port,
                    sock.uid,
                    current_uid,
                    docker_meta.is_some(),
                ),
            };

            let (
                resolved_pid,
                ppid,
                process_name,
                exe_path,
                command_line,
                cwd,
                cpu_percent,
                memory_bytes,
                uptime_secs,
            ) = match resolved {
                ResolvedProc::Matched(proc_info) => (
                    Some(proc_info.pid),
                    proc_info.ppid,
                    proc_info.name.clone(),
                    proc_info.exe_path.clone(),
                    proc_info.command_line.clone(),
                    proc_info.cwd.clone(),
                    proc_info.cpu_percent,
                    proc_info.memory_bytes,
                    proc_info.uptime_secs,
                ),
                ResolvedProc::Synthetic { name, command_line } => (
                    None,
                    None,
                    name.to_string(),
                    None,
                    command_line.to_string(),
                    None,
                    0.0,
                    0,
                    None,
                ),
                ResolvedProc::Unresolved => {
                    let fallback_name = if sock.pid.is_some() {
                        "unknown".to_string()
                    } else {
                        "system/root".to_string()
                    };
                    (
                        sock.pid,
                        None,
                        fallback_name,
                        None,
                        String::new(),
                        None,
                        0.0,
                        0,
                        None,
                    )
                }
            };

            let pid_key = resolved_pid
                .map(|p| p.to_string())
                .unwrap_or_else(|| "unknown".to_string());
            let proto_str = match sock.protocol {
                Protocol::Tcp => "tcp",
                Protocol::Udp => "udp",
            };
            let id = format!("{proto_str}:{}:{}:{pid_key}", sock.port, sock.bind_address);
            if !seen_ids.insert(id.clone()) {
                continue;
            }

            let enriched = self.enricher.enrich(
                &process_name,
                exe_path.as_deref(),
                &command_line,
                cwd.as_deref(),
            );

            let class_res = classify_process(
                &ClassificationInput {
                    process_name: &process_name,
                    exe_path: exe_path.as_deref(),
                    command_line: &command_line,
                    port: sock.port,
                    uid: sock.uid,
                    is_docker: docker_meta.is_some(),
                    framework: enriched.framework.as_deref(),
                    runtime: enriched.runtime.as_deref(),
                },
                os,
            );

            let project_name = enriched.project_name.or_else(|| {
                docker_meta
                    .as_ref()
                    .and_then(|d| d.compose_project.clone())
            });

            let mut available_actions = Vec::new();
            if sock.protocol == Protocol::Tcp {
                available_actions.push(ManagedAction::OpenBrowser);
            }
            available_actions.push(ManagedAction::CopyUrl);
            available_actions.push(ManagedAction::CopyPort);
            if cwd.is_some() {
                available_actions.push(ManagedAction::RevealFolder);
            }
            if resolved_pid.is_some() {
                available_actions.push(ManagedAction::Stop);
                available_actions.push(ManagedAction::ForceKill);
            }

            let favorite_key = compute_favorite_key(
                sock.protocol,
                sock.port,
                &process_name,
                project_name.as_deref(),
                docker_meta.as_ref(),
            );
            let bind_addresses = vec![sock.bind_address.clone()];
            let pids = resolved_pid.into_iter().collect();

            entries.push(PortEntry {
                id,
                favorite_key,
                port: sock.port,
                protocol: sock.protocol,
                bind_address: sock.bind_address,
                bind_addresses,
                state: sock.state,
                pid: resolved_pid,
                pids,
                ppid,
                process_name,
                exe_path,
                command_line,
                cwd,
                project_name,
                cpu_percent,
                memory_bytes,
                uptime_secs,
                source_type: class_res.source_type,
                category: class_res.category,
                is_core_os: class_res.is_core_os,
                framework: enriched.framework,
                runtime: enriched.runtime,
                service_manager: class_res.service_manager,
                docker: docker_meta,
                available_actions,
            });
        }

        // Synthesize Docker published ports not directly observed in host raw sockets
        for (protocol, host_ip, host_port, meta) in &docker.published {
            if seen_docker_keys.contains(&(*protocol, host_ip.clone(), *host_port))
                || seen_socket_ports.contains(&(*protocol, *host_port))
            {
                continue;
            }

            let proto_str = match protocol {
                Protocol::Tcp => "tcp",
                Protocol::Udp => "udp",
            };
            let id = format!("{proto_str}:{host_port}:{host_ip}:docker-{}", meta.container_id);
            if !seen_ids.insert(id.clone()) {
                continue;
            }

            let mut available_actions = Vec::new();
            if *protocol == Protocol::Tcp {
                available_actions.push(ManagedAction::OpenBrowser);
            }
            available_actions.push(ManagedAction::CopyUrl);
            available_actions.push(ManagedAction::CopyPort);

            entries.push(build_synthetic_docker_entry(
                id,
                *port_ref(host_port),
                *protocol,
                host_ip.clone(),
                meta.clone(),
                available_actions,
            ));
        }

        let mut entries = merge_dual_stack_entries(entries);

        entries.sort_by(|a, b| {
            a.port
                .cmp(&b.port)
                .then(a.protocol.cmp(&b.protocol))
                .then(a.bind_address.cmp(&b.bind_address))
                .then(a.pid.cmp(&b.pid))
                .then(a.id.cmp(&b.id))
        });

        let counts = compute_counts(&entries);

        PortSnapshot {
            timestamp_ms,
            entries,
            counts,
        }
    }
}

fn port_ref(p: &u16) -> &u16 {
    p
}

fn build_synthetic_docker_entry(
    id: String,
    port: u16,
    protocol: Protocol,
    bind_address: String,
    meta: DockerMeta,
    available_actions: Vec<ManagedAction>,
) -> PortEntry {
    let project_name = meta.compose_project.clone();
    let favorite_key = compute_favorite_key(
        protocol,
        port,
        &meta.container_name,
        project_name.as_deref(),
        Some(&meta),
    );
    let bind_addresses = vec![bind_address.clone()];
    PortEntry {
        id,
        favorite_key,
        port,
        protocol,
        bind_address,
        bind_addresses,
        state: "LISTEN".to_string(),
        pid: None,
        pids: Vec::new(),
        ppid: None,
        process_name: meta.container_name.clone(),
        exe_path: None,
        command_line: format!("docker container {} ({})", meta.container_name, meta.image),
        cwd: None,
        project_name,
        cpu_percent: 0.0,
        memory_bytes: 0,
        uptime_secs: None,
        source_type: SourceType::Docker,
        category: AppCategory::Docker,
        is_core_os: false,
        framework: None,
        runtime: None,
        service_manager: ServiceManager::Docker,
        docker: Some(meta),
        available_actions,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum MergeIdentity {
    Docker(String),
    Pid(u32),
    Unresolved(String, String),
}

fn is_ipv6_address(addr: &str) -> bool {
    addr.trim().contains(':')
}

fn is_wildcard_v4(addr: &str) -> bool {
    matches!(addr.trim(), "0.0.0.0" | "*")
}

fn is_wildcard_v6(addr: &str) -> bool {
    matches!(addr.trim(), "::" | "[::]")
}

fn is_loopback_v4(addr: &str) -> bool {
    addr.trim() == "127.0.0.1"
}

fn is_loopback_v6(addr: &str) -> bool {
    matches!(addr.trim(), "::1" | "[::1]")
}

fn merge_identity(entry: &PortEntry) -> MergeIdentity {
    if let Some(docker) = &entry.docker {
        let key = if !docker.container_id.trim().is_empty() {
            docker.container_id.trim().to_ascii_lowercase()
        } else {
            docker.container_name.trim().to_ascii_lowercase()
        };
        return MergeIdentity::Docker(key);
    }

    if let Some(pid) = entry.pid {
        return MergeIdentity::Pid(pid);
    }

    MergeIdentity::Unresolved(
        entry.process_name.trim().to_ascii_lowercase(),
        entry.command_line.trim().to_string(),
    )
}

fn merge_secondary_into_primary(primary: &mut PortEntry, secondary: PortEntry) {
    if primary.bind_addresses.is_empty() {
        primary.bind_addresses.push(primary.bind_address.clone());
    }

    let secondary_binds = if secondary.bind_addresses.is_empty() {
        vec![secondary.bind_address.clone()]
    } else {
        secondary.bind_addresses.clone()
    };
    for addr in secondary_binds {
        if !primary.bind_addresses.iter().any(|existing| existing == &addr) {
            primary.bind_addresses.push(addr);
        }
    }

    let primary_had_pid = primary.pid.is_some();

    if primary.pids.is_empty() {
        if let Some(pid) = primary.pid {
            primary.pids.push(pid);
        }
    }
    let secondary_pids: Vec<u32> = if secondary.pids.is_empty() {
        secondary.pid.into_iter().collect()
    } else {
        secondary.pids.clone()
    };
    let is_new_pid = secondary
        .pid
        .map(|pid| !primary.pids.contains(&pid))
        .unwrap_or(false);
    for pid in secondary_pids {
        if !primary.pids.contains(&pid) {
            primary.pids.push(pid);
        }
    }

    if !primary_had_pid && secondary.pid.is_some() {
        primary.pid = secondary.pid;
        primary.ppid = secondary.ppid;
        primary.process_name = secondary.process_name;
        primary.exe_path = secondary.exe_path;
        primary.command_line = secondary.command_line;
        primary.cwd = secondary.cwd;
        primary.cpu_percent = secondary.cpu_percent;
        primary.memory_bytes = secondary.memory_bytes;
        primary.uptime_secs = secondary.uptime_secs;
        if primary.framework.is_none() {
            primary.framework = secondary.framework;
        }
        if primary.runtime.is_none() {
            primary.runtime = secondary.runtime;
        }
        if primary.project_name.is_none() {
            primary.project_name = secondary.project_name;
        }
    } else if is_new_pid {
        primary.cpu_percent += secondary.cpu_percent;
        primary.memory_bytes = primary.memory_bytes.saturating_add(secondary.memory_bytes);
        primary.uptime_secs = match (primary.uptime_secs, secondary.uptime_secs) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
    }

    for action in secondary.available_actions {
        if !primary.available_actions.contains(&action) {
            primary.available_actions.push(action);
        }
    }

    primary.is_core_os = primary.is_core_os && secondary.is_core_os;
    primary.favorite_key = compute_favorite_key(
        primary.protocol,
        primary.port,
        &primary.process_name,
        primary.project_name.as_deref(),
        primary.docker.as_ref(),
    );
}

pub fn merge_dual_stack_entries(entries: Vec<PortEntry>) -> Vec<PortEntry> {
    let mut grouped: HashMap<(u16, Protocol, MergeIdentity), Vec<PortEntry>> = HashMap::new();

    for entry in entries {
        let key = (entry.port, entry.protocol, merge_identity(&entry));
        grouped.entry(key).or_default().push(entry);
    }

    let mut merged_all = Vec::new();

    for (_, group) in grouped {
        if group.len() <= 1 {
            merged_all.extend(group);
            continue;
        }

        let mut v4: Vec<PortEntry> = Vec::new();
        let mut v6: Vec<PortEntry> = Vec::new();
        for item in group {
            if is_ipv6_address(&item.bind_address) {
                v6.push(item);
            } else {
                v4.push(item);
            }
        }

        v4.sort_by(|a, b| {
            a.bind_address
                .cmp(&b.bind_address)
                .then(a.pid.cmp(&b.pid))
                .then(a.id.cmp(&b.id))
        });
        v6.sort_by(|a, b| {
            a.bind_address
                .cmp(&b.bind_address)
                .then(a.pid.cmp(&b.pid))
                .then(a.id.cmp(&b.id))
        });

        if v4.is_empty() || v6.is_empty() {
            merged_all.extend(v4);
            merged_all.extend(v6);
            continue;
        }

        let mut v6_used = vec![false; v6.len()];

        // Pass 1: exact semantic dual-stack pairs (0.0.0.0 <-> :: and 127.0.0.1 <-> ::1)
        for primary in &mut v4 {
            let want_wildcard = is_wildcard_v4(&primary.bind_address);
            let want_loopback = is_loopback_v4(&primary.bind_address);
            if !want_wildcard && !want_loopback {
                continue;
            }

            for (idx, candidate) in v6.iter().enumerate() {
                if v6_used[idx] {
                    continue;
                }
                let matched = (want_wildcard && is_wildcard_v6(&candidate.bind_address))
                    || (want_loopback && is_loopback_v6(&candidate.bind_address));
                if matched {
                    merge_secondary_into_primary(primary, candidate.clone());
                    v6_used[idx] = true;
                }
            }
        }

        // Pass 2: if there is a single IPv4 listener in this group, absorb any remaining IPv6 listeners
        if v4.len() == 1 {
            for (idx, candidate) in v6.iter().enumerate() {
                if !v6_used[idx] {
                    merge_secondary_into_primary(&mut v4[0], candidate.clone());
                    v6_used[idx] = true;
                }
            }
        }

        merged_all.extend(v4);
        for (idx, candidate) in v6.into_iter().enumerate() {
            if !v6_used[idx] {
                merged_all.push(candidate);
            }
        }
    }

    merged_all
}

fn current_process_uid() -> Option<u32> {
    #[cfg(unix)]
    {
        Some(unsafe { libc::getuid() as u32 })
    }
    #[cfg(not(unix))]
    {
        None
    }
}

fn resolve_unprivileged_process<'a>(
    procs: &'a [ProcSnapshot],
    protocol: Protocol,
    bind_address: &str,
    port: u16,
    socket_uid: Option<u32>,
    current_uid: Option<u32>,
    has_docker_meta: bool,
) -> ResolvedProc<'a> {
    // Tier A: Match root-owned docker-proxy directly from world-readable /proc/<pid>/cmdline
    #[cfg(target_os = "linux")]
    {
        let mut port_fallback: Option<&'a ProcSnapshot> = None;
        for proc_info in procs {
            if let Some((proxy_proto, proxy_ip, proxy_port)) =
                parse_docker_proxy_cmdline(&proc_info.command_line)
            {
                if proxy_proto == protocol && proxy_port == port {
                    if proxy_ip == bind_address {
                        return ResolvedProc::Matched(proc_info);
                    }
                    if port_fallback.is_none() {
                        port_fallback = Some(proc_info);
                    }
                }
            }
        }
        if let Some(matched) = port_fallback {
            return ResolvedProc::Matched(matched);
        }
    }

    // Avoid unused warning on non-Linux
    #[cfg(not(target_os = "linux"))]
    let _ = (protocol, bind_address);

    // Tier B: Dedicated non-root service UID (e.g., systemd-resolve=991, avahi=108, ollama=997)
    if let Some(uid) = socket_uid {
        if uid > 0 && Some(uid) != current_uid {
            let candidates: Vec<&ProcSnapshot> = procs
                .iter()
                .filter(|p| p.uid == Some(uid) && p.ppid != Some(2))
                .collect();
            if !candidates.is_empty() {
                let uid_pids: HashSet<u32> = candidates.iter().map(|p| p.pid).collect();
                let best = candidates
                    .into_iter()
                    .min_by_key(|p| {
                        let is_child_of_same_uid = p
                            .ppid
                            .map(|pp| uid_pids.contains(&pp))
                            .unwrap_or(false);
                        (is_child_of_same_uid, p.pid)
                    })
                    .unwrap();
                return ResolvedProc::Matched(best);
            }
        }
    }

    // Tier C: Well-known root daemon hints when socket UID is 0 and not a Docker proxy
    if socket_uid == Some(0) && !has_docker_meta {
        let hints = root_daemon_hints_for_port(port);
        if !hints.is_empty() {
            let matches: Vec<&ProcSnapshot> = procs
                .iter()
                .filter(|p| p.uid == Some(0) && matches_daemon_hint(p, hints))
                .collect();

            if !matches.is_empty() {
                let matched_pids: HashSet<u32> = matches.iter().map(|p| p.pid).collect();
                let best = matches
                    .into_iter()
                    .min_by_key(|p| {
                        let is_worker = p
                            .ppid
                            .map(|pp| matched_pids.contains(&pp))
                            .unwrap_or(false);
                        (is_worker, p.pid)
                    })
                    .unwrap();
                return ResolvedProc::Matched(best);
            }

            if port == 22 {
                return ResolvedProc::Synthetic {
                    name: "sshd (socket)",
                    command_line: "systemd socket activation (ssh.socket)",
                };
            }
        }
    }

    ResolvedProc::Unresolved
}

fn matches_daemon_hint(proc_info: &ProcSnapshot, hints: &[&str]) -> bool {
    let name_lower = proc_info.name.to_ascii_lowercase();
    let cmd_bin = proc_info
        .command_line
        .split_whitespace()
        .next()
        .and_then(|s| s.rsplit('/').next())
        .unwrap_or("")
        .to_ascii_lowercase();

    hints
        .iter()
        .any(|hint| name_lower == *hint || cmd_bin == *hint)
}

fn root_daemon_hints_for_port(port: u16) -> &'static [&'static str] {
    match port {
        22 => &["sshd"],
        53 => &[
            "systemd-resolved",
            "systemd-resolve",
            "dnsmasq",
            "named",
            "unbound",
        ],
        67 | 68 | 546 => &[
            "networkmanager",
            "systemd-networkd",
            "systemd-network",
            "dhclient",
            "dhcpcd",
        ],
        80 | 443 => &["apache2", "httpd", "nginx", "caddy", "traefik"],
        631 => &["cupsd", "cups-browsed"],
        3306 => &["mysqld", "mariadbd"],
        5353 => &["avahi-daemon"],
        5432 => &["postgres", "postmaster"],
        6379 => &["redis-server", "valkey-server"],
        11434 => &["ollama"],
        27017 => &["mongod"],
        _ => &[],
    }
}

fn compute_counts(entries: &[PortEntry]) -> SnapshotCounts {
    let mut counts = SnapshotCounts::default();
    for entry in entries {
        if entry.is_core_os {
            counts.system += 1;
            continue;
        }
        counts.total_visible += 1;
        match entry.category {
            AppCategory::Dev => counts.dev += 1,
            AppCategory::Docker => counts.docker += 1,
            AppCategory::Service => counts.services += 1,
            AppCategory::Tunnel => counts.tunnels += 1,
            AppCategory::ThirdParty => counts.third_party += 1,
            AppCategory::System => counts.system += 1,
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    use std::net::TcpListener;

    fn fake_proc(pid: u32, ppid: u32, uid: u32, name: &str, cmd: &str) -> ProcSnapshot {
        ProcSnapshot {
            pid,
            ppid: Some(ppid),
            uid: Some(uid),
            name: name.to_string(),
            exe_path: None,
            command_line: cmd.to_string(),
            cwd: None,
            cpu_percent: 0.0,
            memory_bytes: 1024,
            uptime_secs: Some(60),
        }
    }

    #[test]
    fn resolves_unprivileged_service_uid_and_root_daemons() {
        let procs = vec![
            fake_proc(
                865,
                1,
                991,
                "systemd-resolve",
                "/usr/lib/systemd/systemd-resolved",
            ),
            fake_proc(969, 1, 108, "avahi-daemon", "avahi-daemon: running"),
            fake_proc(1037, 969, 108, "avahi-daemon", "avahi-daemon: chroot helper"),
            fake_proc(1475, 1, 0, "cupsd", "/usr/sbin/cupsd -l"),
            fake_proc(1524, 1, 0, "apache2", "/usr/sbin/apache2 -k start"),
            fake_proc(2312, 1, 997, "ollama", "/usr/local/bin/ollama serve"),
            fake_proc(
                3042,
                1,
                0,
                "docker-proxy",
                "/usr/bin/docker-proxy -proto tcp -host-ip 0.0.0.0 -host-port 8001 -container-ip 172.17.0.2 -container-port 11434 -use-listen-fd",
            ),
        ];

        // Docker proxy resolved by cmdline (Tier A is Linux-only)
        #[cfg(target_os = "linux")]
        match resolve_unprivileged_process(
            &procs,
            Protocol::Tcp,
            "0.0.0.0",
            8001,
            Some(0),
            Some(1000),
            true,
        ) {
            ResolvedProc::Matched(p) => assert_eq!(p.pid, 3042),
            _ => panic!("expected docker-proxy match"),
        }

        // Dedicated non-root service UID chooses parent process over child helper
        match resolve_unprivileged_process(
            &procs,
            Protocol::Udp,
            "0.0.0.0",
            5353,
            Some(108),
            Some(1000),
            false,
        ) {
            ResolvedProc::Matched(p) => assert_eq!(p.pid, 969),
            _ => panic!("expected avahi master match"),
        }

        match resolve_unprivileged_process(
            &procs,
            Protocol::Tcp,
            "127.0.0.1",
            11434,
            Some(997),
            Some(1000),
            false,
        ) {
            ResolvedProc::Matched(p) => assert_eq!(p.name, "ollama"),
            _ => panic!("expected ollama UID match"),
        }

        // Root daemon matched by port hint
        match resolve_unprivileged_process(
            &procs,
            Protocol::Tcp,
            "127.0.0.1",
            631,
            Some(0),
            Some(1000),
            false,
        ) {
            ResolvedProc::Matched(p) => assert_eq!(p.pid, 1475),
            _ => panic!("expected cupsd match"),
        }

        // Socket-activated sshd fallback when sshd process is absent
        match resolve_unprivileged_process(
            &procs,
            Protocol::Tcp,
            "0.0.0.0",
            22,
            Some(0),
            Some(1000),
            false,
        ) {
            ResolvedProc::Synthetic { name, .. } => assert_eq!(name, "sshd (socket)"),
            _ => panic!("expected sshd socket activation fallback"),
        }
    }

    #[test]
    fn merges_ipv4_and_ipv6_for_same_pid_and_docker_proxies_without_merging_distinct_ipv4() {
        let make_entry = |port: u16,
                          protocol: Protocol,
                          bind: &str,
                          pid: Option<u32>,
                          proc_name: &str,
                          docker: Option<DockerMeta>|
         -> PortEntry {
            let pid_key = pid.map(|p| p.to_string()).unwrap_or_else(|| "unknown".to_string());
            let proto_str = match protocol {
                Protocol::Tcp => "tcp",
                Protocol::Udp => "udp",
            };
            PortEntry {
                id: format!("{proto_str}:{port}:{bind}:{pid_key}"),
                favorite_key: compute_favorite_key(
                    protocol,
                    port,
                    proc_name,
                    None,
                    docker.as_ref(),
                ),
                port,
                protocol,
                bind_address: bind.to_string(),
                bind_addresses: vec![bind.to_string()],
                state: "LISTEN".to_string(),
                pid,
                pids: pid.into_iter().collect(),
                ppid: Some(1),
                process_name: proc_name.to_string(),
                exe_path: None,
                command_line: proc_name.to_string(),
                cwd: None,
                project_name: None,
                cpu_percent: 1.5,
                memory_bytes: 1024,
                uptime_secs: Some(60),
                source_type: SourceType::Local,
                category: AppCategory::Dev,
                is_core_os: false,
                framework: None,
                runtime: None,
                service_manager: ServiceManager::None,
                docker,
                available_actions: vec![ManagedAction::OpenBrowser, ManagedAction::Stop],
            }
        };

        let docker_meta = DockerMeta {
            container_id: "abcdef123456".to_string(),
            container_name: "hermes-searxng".to_string(),
            image: "searxng/searxng".to_string(),
            status: Some("Up 2 hours".to_string()),
            container_port: 8080,
            compose_project: Some("hermes".to_string()),
            compose_service: Some("searxng".to_string()),
        };

        let input = vec![
            // Same PID listening on 127.0.0.1 and ::1
            make_entry(3000, Protocol::Tcp, "127.0.0.1", Some(4120), "node", None),
            make_entry(3000, Protocol::Tcp, "::1", Some(4120), "node", None),
            // Docker container with two separate docker-proxy PIDs on 0.0.0.0 and ::
            make_entry(
                8888,
                Protocol::Tcp,
                "0.0.0.0",
                Some(3042),
                "docker-proxy",
                Some(docker_meta.clone()),
            ),
            make_entry(
                8888,
                Protocol::Tcp,
                "::",
                Some(3049),
                "docker-proxy",
                Some(docker_meta),
            ),
            // Distinct IPv4 interfaces on same PID should NOT merge
            make_entry(53, Protocol::Udp, "127.0.0.53", Some(865), "systemd-resolved", None),
            make_entry(53, Protocol::Udp, "127.0.0.54", Some(865), "systemd-resolved", None),
            // Unresolved/synthetic dual-stack listener
            make_entry(22, Protocol::Tcp, "0.0.0.0", None, "sshd (socket)", None),
            make_entry(22, Protocol::Tcp, "::", None, "sshd (socket)", None),
        ];

        let mut merged = merge_dual_stack_entries(input);
        merged.sort_by(|a, b| a.port.cmp(&b.port).then(a.bind_address.cmp(&b.bind_address)));

        assert_eq!(merged.len(), 5);

        // sshd (socket) merged
        assert_eq!(merged[0].port, 22);
        assert_eq!(merged[0].bind_address, "0.0.0.0");
        assert_eq!(merged[0].bind_addresses, vec!["0.0.0.0", "::"]);

        // Two distinct IPv4 sockets stayed separate
        assert_eq!(merged[1].port, 53);
        assert_eq!(merged[1].bind_address, "127.0.0.53");
        assert_eq!(merged[2].port, 53);
        assert_eq!(merged[2].bind_address, "127.0.0.54");

        // Node dual-stack merged without double-counting CPU/RAM
        assert_eq!(merged[3].port, 3000);
        assert_eq!(merged[3].bind_address, "127.0.0.1");
        assert_eq!(merged[3].bind_addresses, vec!["127.0.0.1", "::1"]);
        assert_eq!(merged[3].pids, vec![4120]);
        assert_eq!(merged[3].memory_bytes, 1024);
        assert!((merged[3].cpu_percent - 1.5).abs() < f32::EPSILON);

        // Docker dual-stack merged both proxy PIDs
        assert_eq!(merged[4].port, 8888);
        assert_eq!(merged[4].bind_address, "0.0.0.0");
        assert_eq!(merged[4].bind_addresses, vec!["0.0.0.0", "::"]);
        assert_eq!(merged[4].pid, Some(3042));
        assert_eq!(merged[4].pids, vec![3042, 3049]);
        assert_eq!(merged[4].memory_bytes, 2048);

        // Merging a 3rd socket whose PID matches an already-merged secondary PID must NOT double-count CPU/RAM
        let multi_docker = DockerMeta {
            container_id: "ffeeddccbbaa".to_string(),
            container_name: "tri-stack".to_string(),
            image: "nginx:latest".to_string(),
            status: Some("Up 1 hour".to_string()),
            container_port: 80,
            compose_project: None,
            compose_service: None,
        };
        let tri_input = vec![
            make_entry(
                9090,
                Protocol::Tcp,
                "0.0.0.0",
                Some(5001),
                "docker-proxy",
                Some(multi_docker.clone()),
            ),
            make_entry(
                9090,
                Protocol::Tcp,
                "::",
                Some(5002),
                "docker-proxy",
                Some(multi_docker.clone()),
            ),
            make_entry(
                9090,
                Protocol::Tcp,
                "::1",
                Some(5002),
                "docker-proxy",
                Some(multi_docker),
            ),
        ];
        let tri_merged = merge_dual_stack_entries(tri_input);
        assert_eq!(tri_merged.len(), 1);
        assert_eq!(tri_merged[0].pids, vec![5001, 5002]);
        assert_eq!(tri_merged[0].bind_addresses, vec!["0.0.0.0", "::", "::1"]);
        assert_eq!(tri_merged[0].memory_bytes, 2048);
        assert!((tri_merged[0].cpu_percent - 3.0).abs() < f32::EPSILON);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn scans_real_listening_tcp_socket() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let bound_port = listener.local_addr().expect("read local addr").port();
        let current_pid = std::process::id();

        let mut scanner = PortScanner::new();
        let snapshot = scanner.scan();

        let found = snapshot
            .entries
            .iter()
            .find(|e| e.port == bound_port && e.protocol == Protocol::Tcp);

        assert!(
            found.is_some(),
            "expected listening port {bound_port} to appear in scan snapshot"
        );
        let entry = found.unwrap();
        assert_eq!(entry.bind_address, "127.0.0.1");
        assert_eq!(entry.pid, Some(current_pid));
        assert!(!entry.is_core_os);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[ignore = "inspects live host sockets and Docker daemon"]
    async fn live_host_scan_diagnostic() {
        let docker = crate::enrichers::docker::fetch_docker_snapshot().await;
        let mut scanner = PortScanner::new();
        let snap = scanner.scan_with_docker(&docker);
        println!("COUNTS: {:?}", snap.counts);
        for e in &snap.entries {
            println!(
                ":{:<5} {:?} {:<15} cat={:?} os={} pid={:?} proc={} docker={:?} cmd={}",
                e.port,
                e.protocol,
                e.bind_address,
                e.category,
                e.is_core_os,
                e.pid,
                e.process_name,
                e.docker.as_ref().map(|d| (&d.container_name, d.container_port)),
                e.command_line
            );
        }
        assert!(snap.counts.system > 0, "expected system ports > 0");
    }
}
