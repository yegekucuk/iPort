pub mod single_instance;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
#[cfg(target_os = "linux")]
use std::time::Instant;

use serde::Serialize;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager};

use crate::actions;
use crate::models::{ActionResult, AppCategory, PortEntry, PortSnapshot, Protocol};
use crate::monitor::{self, AppState};

pub use single_instance::{acquire_single_instance, SingleInstance, SingleInstanceGuard};

pub const TRAY_ID: &str = "iport-tray";
pub const MAX_TRAY_ENTRIES: usize = 15;
pub const TRAY_FEEDBACK_EVENT: &str = "tray:feedback";

#[cfg(target_os = "linux")]
const THEME_CHECK_INTERVAL: Duration = Duration::from_secs(30);

const MENU_ID_HEADER: &str = "tray:header";
const MENU_ID_SHOW_ALL: &str = "tray:show-all";
const MENU_ID_OPEN_APP: &str = "tray:open-app";
const MENU_ID_REFRESH: &str = "tray:refresh";
const MENU_ID_QUIT: &str = "tray:quit";

const MAX_PRIMARY_CHARS: usize = 24;
const MAX_SUFFIX_CHARS: usize = 18;
const MAX_LABEL_CHARS: usize = 48;

#[cfg(not(target_os = "macos"))]
const TRAY_ICON_LIGHT: Image<'static> = tauri::include_image!("icons/tray-light.png");
const TRAY_ICON_DARK: Image<'static> = tauri::include_image!("icons/tray-dark.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelTheme {
    Dark,
    Light,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayFeedbackPayload {
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayPortItem {
    pub id: String,
    pub port: u16,
    pub protocol: Protocol,
    pub bind_address: String,
    pub pid: Option<u32>,
    pub cwd: Option<String>,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayMenuFingerprint {
    pub total_visible: usize,
    pub items: Vec<TrayPortItem>,
}

#[derive(Debug, Clone)]
enum TrayMenuAction {
    ShowWindow,
    Refresh,
    Quit,
    OpenBrowser { port: u16, bind_address: String },
    CopyUrl { port: u16, bind_address: String },
    RevealFolder { path: String },
    StopProcess { pid: u32 },
    ForceKillProcess { pid: u32 },
}

struct TrayInner {
    last_fingerprint: Option<TrayMenuFingerprint>,
    actions: HashMap<String, TrayMenuAction>,
    #[cfg(target_os = "linux")]
    panel_theme: PanelTheme,
    #[cfg(target_os = "linux")]
    last_theme_check: Instant,
}

#[derive(Clone)]
pub struct TrayController {
    inner: Arc<Mutex<TrayInner>>,
}

impl TrayController {
    fn new(panel_theme: PanelTheme) -> Self {
        #[cfg(not(target_os = "linux"))]
        let _ = panel_theme;

        Self {
            inner: Arc::new(Mutex::new(TrayInner {
                last_fingerprint: None,
                actions: HashMap::new(),
                #[cfg(target_os = "linux")]
                panel_theme,
                #[cfg(target_os = "linux")]
                last_theme_check: Instant::now(),
            })),
        }
    }
}

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let initial_theme = detect_panel_theme();
    let controller = TrayController::new(initial_theme);

    let empty_snapshot = PortSnapshot::default();
    let initial_fp = build_fingerprint(&empty_snapshot);
    let (menu, actions) = build_menu(app, &initial_fp)?;

    {
        let mut guard = controller
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.last_fingerprint = Some(initial_fp.clone());
        guard.actions = actions;
    }

    app.manage(controller);

    let icon = load_tray_icon(initial_theme);

    let builder = TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip(format_tooltip(initial_fp.total_visible))
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app_handle, event| {
            handle_menu_event(app_handle, event.id().as_ref());
        });

    #[cfg(target_os = "macos")]
    let builder = builder.icon_as_template(true);

    builder.build(app)?;
    Ok(())
}

pub fn sync_from_snapshot(app: &AppHandle, snapshot: &PortSnapshot) {
    let Some(controller) = app.try_state::<TrayController>() else {
        return;
    };
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };

    let new_fp = build_fingerprint(snapshot);

    {
        let guard = controller
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.last_fingerprint.as_ref() == Some(&new_fp) {
            return;
        }
    }

    let Ok((menu, new_actions)) = build_menu(app, &new_fp) else {
        return;
    };

    {
        let mut guard = controller
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.actions = new_actions;
        guard.last_fingerprint = Some(new_fp.clone());
    }

    if tray.set_menu(Some(menu)).is_err() {
        let mut guard = controller
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.last_fingerprint = None;
        return;
    }

    let _ = tray.set_tooltip(Some(format_tooltip(new_fp.total_visible)));
}

pub fn should_check_theme(app: &AppHandle) -> bool {
    #[cfg(target_os = "linux")]
    {
        let Some(controller) = app.try_state::<TrayController>() else {
            return false;
        };
        let guard = controller
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.last_theme_check.elapsed() >= THEME_CHECK_INTERVAL
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
        false
    }
}

pub fn apply_detected_theme(app: &AppHandle, detected: PanelTheme) {
    #[cfg(target_os = "linux")]
    {
        let Some(controller) = app.try_state::<TrayController>() else {
            return;
        };

        let changed = {
            let mut guard = controller
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.last_theme_check = Instant::now();
            if guard.panel_theme != detected {
                guard.panel_theme = detected;
                true
            } else {
                false
            }
        };

        if changed {
            if let Some(tray) = app.tray_by_id(TRAY_ID) {
                let _ = tray.set_icon(Some(load_tray_icon(detected)));
            }
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (app, detected);
    }
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn load_tray_icon(panel_theme: PanelTheme) -> Image<'static> {
    #[cfg(target_os = "macos")]
    {
        let _ = panel_theme;
        TRAY_ICON_DARK.clone()
    }

    #[cfg(not(target_os = "macos"))]
    {
        match panel_theme {
            PanelTheme::Dark => TRAY_ICON_LIGHT.clone(),
            PanelTheme::Light => TRAY_ICON_DARK.clone(),
        }
    }
}

pub fn detect_panel_theme() -> PanelTheme {
    #[cfg(target_os = "linux")]
    {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
        let shell_theme =
            actions::read_gsettings_key("org.gnome.shell.extensions.user-theme", "name");
        let gtk_theme =
            actions::read_gsettings_key("org.gnome.desktop.interface", "gtk-theme");
        let color_scheme =
            actions::read_gsettings_key("org.gnome.desktop.interface", "color-scheme");

        classify_linux_panel_theme(
            desktop.as_deref(),
            shell_theme.as_deref(),
            gtk_theme.as_deref(),
            color_scheme.as_deref(),
        )
    }

    #[cfg(not(target_os = "linux"))]
    {
        PanelTheme::Dark
    }
}

pub fn classify_linux_panel_theme(
    desktop: Option<&str>,
    shell_theme: Option<&str>,
    gtk_theme: Option<&str>,
    color_scheme: Option<&str>,
) -> PanelTheme {
    let desktop_lower = desktop.unwrap_or("").to_ascii_lowercase();
    let is_gnome = desktop_lower.contains("gnome") || desktop_lower.contains("ubuntu");

    if is_gnome {
        if let Some(theme) = shell_theme.map(str::trim).filter(|s| !s.is_empty()) {
            let lower = theme.to_ascii_lowercase();
            if lower.contains("light") && !lower.contains("dark") {
                return PanelTheme::Light;
            }
        }
        // Ubuntu / GNOME Shell renders a dark top bar by default even when
        // color-scheme is 'default' and gtk-theme is 'Yaru'.
        return PanelTheme::Dark;
    }

    if let Some(theme) = shell_theme.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = theme.to_ascii_lowercase();
        if lower.contains("dark") {
            return PanelTheme::Dark;
        }
        if lower.contains("light") {
            return PanelTheme::Light;
        }
    }

    if let Some(scheme) = color_scheme.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = scheme.to_ascii_lowercase();
        if lower.contains("dark") {
            return PanelTheme::Dark;
        }
        if lower.contains("light") {
            return PanelTheme::Light;
        }
    }

    if let Some(gtk) = gtk_theme.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = gtk.to_ascii_lowercase();
        if lower.contains("dark") {
            return PanelTheme::Dark;
        }
        if lower.contains("light") {
            return PanelTheme::Light;
        }
    }

    PanelTheme::Dark
}

pub fn select_tray_entries(entries: &[PortEntry]) -> (usize, Vec<PortEntry>) {
    let mut visible: Vec<PortEntry> = entries
        .iter()
        .filter(|entry| !entry.is_core_os)
        .cloned()
        .collect();

    let total = visible.len();

    visible.sort_by(|a, b| {
        a.port
            .cmp(&b.port)
            .then_with(|| a.protocol.cmp(&b.protocol))
            .then_with(|| a.pid.cmp(&b.pid))
            .then_with(|| a.id.cmp(&b.id))
    });

    visible.truncate(MAX_TRAY_ENTRIES);
    (total, visible)
}

pub fn build_fingerprint(snapshot: &PortSnapshot) -> TrayMenuFingerprint {
    let (total_visible, selected) = select_tray_entries(&snapshot.entries);
    let items = selected
        .into_iter()
        .map(|entry| {
            let cwd = entry
                .cwd
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let label = format_row_label(&entry);
            TrayPortItem {
                id: entry.id,
                port: entry.port,
                protocol: entry.protocol,
                bind_address: entry.bind_address,
                pid: entry.pid,
                cwd,
                label,
            }
        })
        .collect();

    TrayMenuFingerprint {
        total_visible,
        items,
    }
}

pub fn format_tooltip(total_visible: usize) -> String {
    match total_visible {
        0 => "iPort — No active listening ports".to_string(),
        1 => "iPort — 1 active port".to_string(),
        n => format!("iPort — {n} active ports"),
    }
}

pub fn format_header(total_visible: usize) -> String {
    match total_visible {
        0 => "No active listening ports".to_string(),
        n => format!("Listening Processes ({n})"),
    }
}

pub fn format_row_label(entry: &PortEntry) -> String {
    let (raw_primary, raw_suffix) = if let Some(docker) = &entry.docker {
        let container = docker.container_name.trim();
        let primary = if container.is_empty() {
            entry.process_name.trim()
        } else {
            container
        };
        (primary, Some("Docker"))
    } else if let Some(framework) = entry.framework.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let project = entry
            .project_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case(framework));
        (framework, project)
    } else {
        let primary = entry.process_name.trim();
        let suffix = if entry.category == AppCategory::Docker {
            Some("Docker")
        } else {
            entry
                .project_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case(primary))
        };
        (primary, suffix)
    };

    let primary = if raw_primary.is_empty() {
        "unknown".to_string()
    } else {
        truncate_chars(raw_primary, MAX_PRIMARY_CHARS)
    };

    let full = match raw_suffix {
        Some(suffix) => {
            let truncated_suffix = truncate_chars(suffix, MAX_SUFFIX_CHARS);
            format!("{} · {} ({})", entry.port, primary, truncated_suffix)
        }
        None => format!("{} · {}", entry.port, primary),
    };

    truncate_chars(&full, MAX_LABEL_CHARS)
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    if max_chars <= 1 {
        return "…".to_string();
    }
    let mut out: String = input.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

fn build_menu(
    app: &AppHandle,
    fp: &TrayMenuFingerprint,
) -> tauri::Result<(Menu<tauri::Wry>, HashMap<String, TrayMenuAction>)> {
    let menu = Menu::new(app)?;
    let mut actions = HashMap::new();

    let header = MenuItem::with_id(
        app,
        MENU_ID_HEADER,
        format_header(fp.total_visible),
        false,
        None::<&str>,
    )?;
    menu.append(&header)?;

    for item in &fp.items {
        let submenu = Submenu::new(app, &item.label, true)?;

        let open_id = format!("port:open:{}", item.id);
        let open_item = MenuItem::with_id(app, &open_id, "Open in Browser", true, None::<&str>)?;
        submenu.append(&open_item)?;
        actions.insert(
            open_id,
            TrayMenuAction::OpenBrowser {
                port: item.port,
                bind_address: item.bind_address.clone(),
            },
        );

        let copy_id = format!("port:copy:{}", item.id);
        let copy_item = MenuItem::with_id(app, &copy_id, "Copy URL", true, None::<&str>)?;
        submenu.append(&copy_item)?;
        actions.insert(
            copy_id,
            TrayMenuAction::CopyUrl {
                port: item.port,
                bind_address: item.bind_address.clone(),
            },
        );

        if let Some(path) = &item.cwd {
            let reveal_id = format!("port:reveal:{}", item.id);
            let reveal_item =
                MenuItem::with_id(app, &reveal_id, "Reveal Folder", true, None::<&str>)?;
            submenu.append(&reveal_item)?;
            actions.insert(
                reveal_id,
                TrayMenuAction::RevealFolder { path: path.clone() },
            );
        }

        if let Some(pid) = item.pid {
            submenu.append(&PredefinedMenuItem::separator(app)?)?;

            let stop_id = format!("port:stop:{pid}:{}", item.id);
            let stop_item = MenuItem::with_id(
                app,
                &stop_id,
                format!("Stop Process (PID {pid})"),
                true,
                None::<&str>,
            )?;
            submenu.append(&stop_item)?;
            actions.insert(stop_id, TrayMenuAction::StopProcess { pid });

            let kill_id = format!("port:kill:{pid}:{}", item.id);
            let kill_item = MenuItem::with_id(
                app,
                &kill_id,
                format!("Force Kill (PID {pid})"),
                true,
                None::<&str>,
            )?;
            submenu.append(&kill_item)?;
            actions.insert(kill_id, TrayMenuAction::ForceKillProcess { pid });
        }

        menu.append(&submenu)?;
    }

    if fp.total_visible > MAX_TRAY_ENTRIES {
        let show_all = MenuItem::with_id(
            app,
            MENU_ID_SHOW_ALL,
            format!("Show all {} ports in iPort...", fp.total_visible),
            true,
            None::<&str>,
        )?;
        menu.append(&show_all)?;
        actions.insert(MENU_ID_SHOW_ALL.to_string(), TrayMenuAction::ShowWindow);
    }

    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let open_app = MenuItem::with_id(app, MENU_ID_OPEN_APP, "Open iPort", true, None::<&str>)?;
    menu.append(&open_app)?;
    actions.insert(MENU_ID_OPEN_APP.to_string(), TrayMenuAction::ShowWindow);

    let refresh = MenuItem::with_id(app, MENU_ID_REFRESH, "Refresh", true, None::<&str>)?;
    menu.append(&refresh)?;
    actions.insert(MENU_ID_REFRESH.to_string(), TrayMenuAction::Refresh);

    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let quit = MenuItem::with_id(app, MENU_ID_QUIT, "Quit iPort", true, None::<&str>)?;
    menu.append(&quit)?;
    actions.insert(MENU_ID_QUIT.to_string(), TrayMenuAction::Quit);

    Ok((menu, actions))
}

fn handle_menu_event(app: &AppHandle, menu_id: &str) {
    let action = {
        let Some(controller) = app.try_state::<TrayController>() else {
            return;
        };
        let guard = controller
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.actions.get(menu_id).cloned()
    };

    let Some(action) = action else {
        return;
    };

    match action {
        TrayMenuAction::ShowWindow => {
            show_main_window(app);
        }
        TrayMenuAction::Quit => {
            if let Some(guard) = app.try_state::<SingleInstanceGuard>() {
                guard.cleanup();
            }
            app.exit(0);
        }
        TrayMenuAction::Refresh => {
            let app_handle = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    let state_cloned = state.inner().clone();
                    let _ = monitor::refresh_and_sync(&app_handle, &state_cloned).await;
                }
                #[cfg(target_os = "linux")]
                if let Ok(theme) = tokio::task::spawn_blocking(detect_panel_theme).await {
                    apply_detected_theme(&app_handle, theme);
                }
            });
        }
        TrayMenuAction::OpenBrowser { port, bind_address } => {
            let app_handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let res = actions::open_in_browser(&app_handle, port, &bind_address, None);
                if !res.ok || res.requires_elevation {
                    report_action_feedback(&app_handle, &res);
                }
            });
        }
        TrayMenuAction::CopyUrl { port, bind_address } => {
            let app_handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let url = actions::build_browser_url(port, &bind_address, None);
                let res = actions::copy_to_clipboard(&url);
                if !res.ok || res.requires_elevation {
                    report_action_feedback(&app_handle, &res);
                }
            });
        }
        TrayMenuAction::RevealFolder { path } => {
            let app_handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let res = actions::reveal_in_folder(&app_handle, &path);
                if !res.ok || res.requires_elevation {
                    report_action_feedback(&app_handle, &res);
                }
            });
        }
        TrayMenuAction::StopProcess { pid } => {
            spawn_signal_and_refresh(app.clone(), pid, false);
        }
        TrayMenuAction::ForceKillProcess { pid } => {
            spawn_signal_and_refresh(app.clone(), pid, true);
        }
    }
}

fn spawn_signal_and_refresh(app: AppHandle, pid: u32, force: bool) {
    tauri::async_runtime::spawn(async move {
        let res = tokio::task::spawn_blocking(move || {
            if force {
                actions::kill_process(pid)
            } else {
                actions::stop_process(pid)
            }
        })
        .await
        .unwrap_or(ActionResult {
            ok: false,
            message: format!("Failed to signal PID {pid}."),
            requires_elevation: false,
        });

        if !res.ok || res.requires_elevation {
            let app_for_feedback = app.clone();
            let res_for_feedback = res.clone();
            let _ = tokio::task::spawn_blocking(move || {
                report_action_feedback(&app_for_feedback, &res_for_feedback);
            })
            .await;
        }

        if res.ok {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }

        if let Some(state) = app.try_state::<AppState>() {
            let state_cloned = state.inner().clone();
            let _ = monitor::refresh_and_sync(&app, &state_cloned).await;
        }
    });
}

fn report_action_feedback(app: &AppHandle, result: &ActionResult) {
    let window_visible = app
        .get_webview_window("main")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);

    if window_visible {
        let payload = TrayFeedbackPayload {
            kind: if result.requires_elevation {
                "warning".to_string()
            } else {
                "error".to_string()
            },
            message: result.message.clone(),
        };
        let _ = app.emit(TRAY_FEEDBACK_EVENT, payload);
    } else {
        let title = if result.requires_elevation {
            "iPort — Elevation Required"
        } else {
            "iPort — Action Failed"
        };
        actions::send_desktop_notification(title, &result.message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DockerMeta, ServiceManager, SnapshotCounts, SourceType};

    fn make_entry(
        port: u16,
        protocol: Protocol,
        pid: Option<u32>,
        process_name: &str,
        is_core_os: bool,
    ) -> PortEntry {
        let proto = match protocol {
            Protocol::Tcp => "tcp",
            Protocol::Udp => "udp",
        };
        let pid_key = pid
            .map(|p| p.to_string())
            .unwrap_or_else(|| "unknown".to_string());
        PortEntry {
            id: format!("{proto}:{port}:127.0.0.1:{pid_key}"),
            port,
            protocol,
            bind_address: "127.0.0.1".to_string(),
            state: "LISTEN".to_string(),
            pid,
            ppid: Some(1),
            process_name: process_name.to_string(),
            exe_path: None,
            command_line: process_name.to_string(),
            cwd: None,
            project_name: None,
            cpu_percent: 0.0,
            memory_bytes: 0,
            uptime_secs: None,
            source_type: if is_core_os {
                SourceType::System
            } else {
                SourceType::Local
            },
            category: if is_core_os {
                AppCategory::System
            } else {
                AppCategory::Dev
            },
            is_core_os,
            framework: None,
            runtime: None,
            service_manager: ServiceManager::None,
            docker: None,
            available_actions: vec![],
        }
    }

    #[test]
    fn filters_core_os_and_sorts_deterministically_with_cap() {
        let mut entries = vec![
            make_entry(53, Protocol::Udp, Some(10), "systemd-resolved", true),
            make_entry(631, Protocol::Tcp, Some(20), "cupsd", true),
            make_entry(8000, Protocol::Tcp, Some(500), "uvicorn", false),
            make_entry(3000, Protocol::Udp, Some(300), "node", false),
            make_entry(3000, Protocol::Tcp, Some(400), "node", false),
            make_entry(3000, Protocol::Tcp, Some(200), "vite", false),
        ];

        for port in 4000..4016 {
            entries.push(make_entry(port, Protocol::Tcp, Some(port as u32), "srv", false));
        }

        let (total, selected) = select_tray_entries(&entries);
        assert_eq!(total, 20);
        assert_eq!(selected.len(), MAX_TRAY_ENTRIES);
        assert!(selected.iter().all(|e| !e.is_core_os));

        // Deterministic sort: port asc -> protocol (Tcp before Udp) -> pid asc
        assert_eq!(selected[0].port, 3000);
        assert_eq!(selected[0].protocol, Protocol::Tcp);
        assert_eq!(selected[0].pid, Some(200));

        assert_eq!(selected[1].port, 3000);
        assert_eq!(selected[1].protocol, Protocol::Tcp);
        assert_eq!(selected[1].pid, Some(400));

        assert_eq!(selected[2].port, 3000);
        assert_eq!(selected[2].protocol, Protocol::Udp);
        assert_eq!(selected[2].pid, Some(300));

        assert_eq!(selected[3].port, 4000);
    }

    #[test]
    fn formats_row_labels_and_truncates_gracefully() {
        let mut vite = make_entry(3000, Protocol::Tcp, Some(101), "node", false);
        vite.framework = Some("Vite".to_string());
        vite.project_name = Some("my-app".to_string());
        assert_eq!(format_row_label(&vite), "3000 · Vite (my-app)");

        let mut pg = make_entry(5432, Protocol::Tcp, Some(102), "docker-proxy", false);
        pg.category = AppCategory::Docker;
        pg.docker = Some(DockerMeta {
            container_id: "abc".to_string(),
            container_name: "postgres".to_string(),
            image: "postgres:16".to_string(),
            status: None,
            container_port: 5432,
            compose_project: None,
            compose_service: None,
        });
        assert_eq!(format_row_label(&pg), "5432 · postgres (Docker)");

        let httpd = make_entry(8888, Protocol::Tcp, Some(103), "httpd", false);
        assert_eq!(format_row_label(&httpd), "8888 · httpd");

        // Duplicate project name matching framework should not repeat
        let mut dup = make_entry(5173, Protocol::Tcp, Some(104), "node", false);
        dup.framework = Some("Vite".to_string());
        dup.project_name = Some("vite".to_string());
        assert_eq!(format_row_label(&dup), "5173 · Vite");

        // Long names are truncated safely within MAX_LABEL_CHARS
        let mut long = make_entry(9999, Protocol::Tcp, Some(105), "very-long-service-name-here-exceeding-bounds", false);
        long.project_name = Some("super-extra-long-project-directory-name".to_string());
        let label = format_row_label(&long);
        assert!(label.chars().count() <= MAX_LABEL_CHARS);
        assert!(label.contains('…'));
    }

    #[test]
    fn formats_tooltip_and_header_counts() {
        assert_eq!(format_tooltip(0), "iPort — No active listening ports");
        assert_eq!(format_tooltip(1), "iPort — 1 active port");
        assert_eq!(format_tooltip(4), "iPort — 4 active ports");

        assert_eq!(format_header(0), "No active listening ports");
        assert_eq!(format_header(1), "Listening Processes (1)");
        assert_eq!(format_header(18), "Listening Processes (18)");
    }

    #[test]
    fn fingerprint_ignores_metrics_and_detects_menu_changes() {
        let mut e1 = make_entry(3000, Protocol::Tcp, Some(100), "node", false);
        e1.framework = Some("Vite".to_string());
        e1.project_name = Some("web".to_string());
        e1.cwd = Some("/home/dev/web".to_string());

        let snap_a = PortSnapshot {
            timestamp_ms: 1000,
            entries: vec![e1.clone()],
            counts: SnapshotCounts::default(),
        };

        // Volatile metrics (timestamp, cpu, memory, uptime) must NOT trigger menu rebuild
        let mut e1_updated_metrics = e1.clone();
        e1_updated_metrics.cpu_percent = 42.5;
        e1_updated_metrics.memory_bytes = 999_999;
        e1_updated_metrics.uptime_secs = Some(1200);
        let snap_same_menu = PortSnapshot {
            timestamp_ms: 3000,
            entries: vec![e1_updated_metrics],
            counts: SnapshotCounts::default(),
        };

        assert_eq!(build_fingerprint(&snap_a), build_fingerprint(&snap_same_menu));

        // Changing cwd changes Reveal Folder visibility -> fingerprint must change
        let mut e1_no_cwd = e1.clone();
        e1_no_cwd.cwd = None;
        let snap_diff_cwd = PortSnapshot {
            timestamp_ms: 5000,
            entries: vec![e1_no_cwd],
            counts: SnapshotCounts::default(),
        };
        assert_ne!(build_fingerprint(&snap_a), build_fingerprint(&snap_diff_cwd));

        // Changing bind address changes Open/Copy URL -> fingerprint must change
        let mut e1_diff_bind = e1.clone();
        e1_diff_bind.bind_address = "0.0.0.0".to_string();
        let snap_diff_bind = PortSnapshot {
            timestamp_ms: 7000,
            entries: vec![e1_diff_bind],
            counts: SnapshotCounts::default(),
        };
        assert_ne!(build_fingerprint(&snap_a), build_fingerprint(&snap_diff_bind));

        // Adding a core OS entry does NOT affect non-OS tray fingerprint
        let snap_with_os = PortSnapshot {
            timestamp_ms: 9000,
            entries: vec![
                e1,
                make_entry(53, Protocol::Udp, Some(10), "systemd-resolved", true),
            ],
            counts: SnapshotCounts::default(),
        };
        assert_eq!(build_fingerprint(&snap_a), build_fingerprint(&snap_with_os));
    }

    #[test]
    fn classifies_linux_panel_themes_accurately() {
        // Ubuntu GNOME default: dark top bar even with default color-scheme and Yaru gtk-theme
        assert_eq!(
            classify_linux_panel_theme(
                Some("ubuntu:GNOME"),
                None,
                Some("Yaru"),
                Some("default"),
            ),
            PanelTheme::Dark
        );

        // Ubuntu GNOME with prefer-light interface still has a dark shell panel unless user-theme is light
        assert_eq!(
            classify_linux_panel_theme(
                Some("ubuntu:GNOME"),
                None,
                Some("Yaru-light"),
                Some("prefer-light"),
            ),
            PanelTheme::Dark
        );

        // Ubuntu GNOME with explicit light shell user-theme -> Light panel (dark icon)
        assert_eq!(
            classify_linux_panel_theme(
                Some("ubuntu:GNOME"),
                Some("Orchis-Light"),
                Some("Yaru"),
                Some("default"),
            ),
            PanelTheme::Light
        );

        // Ubuntu GNOME with dark shell user-theme -> Dark panel (light icon)
        assert_eq!(
            classify_linux_panel_theme(
                Some("GNOME"),
                Some("Yaru-dark"),
                Some("Yaru-dark"),
                Some("prefer-dark"),
            ),
            PanelTheme::Dark
        );

        // Non-GNOME desktop with explicit light preference -> Light panel
        assert_eq!(
            classify_linux_panel_theme(
                Some("KDE"),
                None,
                Some("Breeze"),
                Some("prefer-light"),
            ),
            PanelTheme::Light
        );

        assert_eq!(
            classify_linux_panel_theme(
                Some("XFCE"),
                None,
                Some("Greybird-light"),
                Some("default"),
            ),
            PanelTheme::Light
        );

        // Non-GNOME desktop with dark preference -> Dark panel
        assert_eq!(
            classify_linux_panel_theme(
                Some("KDE"),
                None,
                Some("Breeze-Dark"),
                Some("prefer-dark"),
            ),
            PanelTheme::Dark
        );

        // Fallback when nothing is set -> Dark panel (light icon)
        assert_eq!(
            classify_linux_panel_theme(None, None, None, None),
            PanelTheme::Dark
        );
    }
}
