use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Tcp,
    Udp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceType {
    Local,
    Docker,
    Service,
    Tunnel,
    ThirdParty,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppCategory {
    Dev,
    Docker,
    Service,
    Tunnel,
    ThirdParty,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceManager {
    None,
    Pm2,
    Brew,
    Systemd,
    Launchd,
    WindowsService,
    Docker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManagedAction {
    Stop,
    ForceKill,
    Restart,
    OpenBrowser,
    CopyUrl,
    CopyPort,
    RevealFolder,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerMeta {
    pub container_id: String,
    pub container_name: String,
    pub image: String,
    pub status: Option<String>,
    pub container_port: u16,
    pub compose_project: Option<String>,
    pub compose_service: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortEntry {
    pub id: String,
    pub favorite_key: String,
    pub port: u16,
    pub protocol: Protocol,
    pub bind_address: String,
    pub bind_addresses: Vec<String>,
    pub state: String,
    pub pid: Option<u32>,
    pub pids: Vec<u32>,
    pub ppid: Option<u32>,
    pub process_name: String,
    pub exe_path: Option<String>,
    pub command_line: String,
    pub cwd: Option<String>,
    pub project_name: Option<String>,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    pub uptime_secs: Option<u64>,
    pub source_type: SourceType,
    pub category: AppCategory,
    pub is_core_os: bool,
    pub framework: Option<String>,
    pub runtime: Option<String>,
    pub service_manager: ServiceManager,
    pub docker: Option<DockerMeta>,
    pub available_actions: Vec<ManagedAction>,
}

pub fn compute_favorite_key(
    protocol: Protocol,
    port: u16,
    process_name: &str,
    project_name: Option<&str>,
    docker: Option<&DockerMeta>,
) -> String {
    let proto = match protocol {
        Protocol::Tcp => "tcp",
        Protocol::Udp => "udp",
    };

    let identity = if let Some(container_name) = docker
        .map(|d| d.container_name.trim())
        .filter(|s| !s.is_empty())
    {
        format!("docker:{}", container_name.to_ascii_lowercase())
    } else if let Some(project) = project_name.map(str::trim).filter(|s| !s.is_empty()) {
        format!("project:{}", project.to_ascii_lowercase())
    } else {
        let proc_norm = process_name.trim().to_ascii_lowercase();
        let proc_key = if proc_norm.is_empty() {
            "unknown"
        } else {
            proc_norm.as_str()
        };
        format!("proc:{proc_key}")
    };

    format!("{proto}:{port}:{identity}")
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotCounts {
    pub total_visible: usize,
    pub dev: usize,
    pub docker: usize,
    pub services: usize,
    pub tunnels: usize,
    pub third_party: usize,
    pub system: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortSnapshot {
    pub timestamp_ms: u64,
    pub entries: Vec<PortEntry>,
    pub counts: SnapshotCounts,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionResult {
    pub ok: bool,
    pub message: String,
    pub requires_elevation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemThemeInfo {
    pub color_scheme: String,
    pub gtk_theme: String,
    pub accent_hex: String,
    pub accent_dark_hex: String,
}
