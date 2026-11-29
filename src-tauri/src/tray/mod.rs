pub mod popover;
pub mod single_instance;
#[cfg(target_os = "linux")]
pub mod x11_status_icon;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;
#[cfg(target_os = "linux")]
use std::time::Instant;

use serde::Serialize;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
#[cfg(target_os = "linux")]
use tauri::menu::Submenu;
#[cfg(not(target_os = "linux"))]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager};

use crate::actions;
use crate::models::{ActionResult, AppCategory, PortEntry, PortSnapshot, Protocol};
use crate::monitor::{self, AppState};

pub use popover::{
    hide_popover, hide_popover_on_blur, resize_popover, POPOVER_SHOWN_EVENT, POPOVER_WINDOW_LABEL,
};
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
    pub favorite_key: String,
    pub is_favorite: bool,
    pub port: u16,
    pub protocol: Protocol,
    pub bind_address: String,
    pub pid: Option<u32>,
    pub pids: Vec<u32>,
    pub cwd: Option<String>,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayMenuFingerprint {
    pub total_visible: usize,
    pub items: Vec<TrayPortItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
enum TrayMenuAction {
    ShowWindow,
    Refresh,
    Quit,
    ToggleFavorite { favorite_key: String },
    OpenBrowser { port: u16, bind_address: String },
    CopyUrl { port: u16, bind_address: String },
    RevealFolder { path: String },
    StopProcess { pids: Vec<u32> },
    ForceKillProcess { pids: Vec<u32> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrayBackend {
    #[cfg(target_os = "linux")]
    X11StatusIcon,
    #[cfg(target_os = "linux")]
    NativeMenu,
    #[cfg(not(target_os = "linux"))]
    PopoverWithNativeTray,
}

#[cfg(target_os = "linux")]
struct NativeMenuState {
    menu: Menu<tauri::Wry>,
    header: MenuItem<tauri::Wry>,
    dynamic_count: usize,
}

struct TrayInner {
    backend: TrayBackend,
    #[cfg(target_os = "linux")]
    native_menu: Option<NativeMenuState>,
    last_fingerprint: Option<TrayMenuFingerprint>,
    pending_fingerprint: Option<TrayMenuFingerprint>,
    sync_scheduled: bool,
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
    #[cfg(target_os = "linux")]
    fn new_x11_status_icon(initial_fp: TrayMenuFingerprint, panel_theme: PanelTheme) -> Self {
        Self {
            inner: Arc::new(Mutex::new(TrayInner {
                backend: TrayBackend::X11StatusIcon,
                native_menu: None,
                last_fingerprint: Some(initial_fp),
                pending_fingerprint: None,
                sync_scheduled: false,
                actions: HashMap::new(),
                panel_theme,
                last_theme_check: Instant::now(),
            })),
        }
    }

    #[cfg(target_os = "linux")]
    fn new_native_menu(
        menu: Menu<tauri::Wry>,
        header: MenuItem<tauri::Wry>,
        initial_fp: TrayMenuFingerprint,
        panel_theme: PanelTheme,
    ) -> Self {
        Self {
            inner: Arc::new(Mutex::new(TrayInner {
                backend: TrayBackend::NativeMenu,
                native_menu: Some(NativeMenuState {
                    menu,
                    header,
                    dynamic_count: 0,
                }),
                last_fingerprint: Some(initial_fp),
                pending_fingerprint: None,
                sync_scheduled: false,
                actions: HashMap::new(),
                panel_theme,
                last_theme_check: Instant::now(),
            })),
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn new_popover_with_native_tray(initial_fp: TrayMenuFingerprint) -> Self {
        Self {
            inner: Arc::new(Mutex::new(TrayInner {
                backend: TrayBackend::PopoverWithNativeTray,
                last_fingerprint: Some(initial_fp),
                pending_fingerprint: None,
                sync_scheduled: false,
                actions: HashMap::new(),
            })),
        }
    }
}

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let initial_theme = detect_panel_theme();

    let empty_snapshot = PortSnapshot::default();
    let empty_favorites = HashSet::new();
    let initial_fp = build_fingerprint(&empty_snapshot, &empty_favorites);
    let icon = load_tray_icon(initial_theme);
    let tooltip = format_tooltip(initial_fp.total_visible);

    #[cfg(target_os = "linux")]
    {
        if x11_status_icon::is_x11_session()
            && x11_status_icon::setup_x11_status_icon(app, &icon, &tooltip).is_ok()
        {
            popover::create_popover_window(app)?;
            let controller = TrayController::new_x11_status_icon(initial_fp, initial_theme);
            app.manage(controller);
            return Ok(());
        }

        // Pure Wayland (or fallback if GtkStatusIcon is unavailable): keep native AppIndicator menu.
        let (menu, header) = build_base_menu(app, initial_fp.total_visible)?;
        let controller =
            TrayController::new_native_menu(menu.clone(), header, initial_fp, initial_theme);
        app.manage(controller);

        TrayIconBuilder::with_id(TRAY_ID)
            .icon(icon)
            .tooltip(tooltip)
            .menu(&menu)
            .show_menu_on_left_click(true)
            .on_menu_event(|app_handle, event| {
                handle_menu_event(app_handle, event.id().as_ref());
            })
            .build(app)?;
        Ok(())
    }

    #[cfg(not(target_os = "linux"))]
    {
        popover::create_popover_window(app)?;
        let menu = build_minimal_menu(app)?;
        let controller = TrayController::new_popover_with_native_tray(initial_fp);
        app.manage(controller);

        let builder = TrayIconBuilder::with_id(TRAY_ID)
            .icon(icon)
            .tooltip(tooltip)
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(|app_handle, event| {
                handle_menu_event(app_handle, event.id().as_ref());
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    rect,
                    ..
                } = event
                {
                    popover::toggle_popover(
                        tray.app_handle(),
                        Some(popover::PopoverAnchor::from_tauri_rect(rect)),
                    );
                }
            });

        #[cfg(target_os = "macos")]
        let builder = builder.icon_as_template(true);

        builder.build(app)?;
        Ok(())
    }
}

pub fn sync_from_snapshot(
    app: &AppHandle,
    snapshot: &PortSnapshot,
    favorites: &HashSet<String>,
) {
    let Some(controller) = app.try_state::<TrayController>() else {
        return;
    };

    let new_fp = build_fingerprint(snapshot, favorites);

    let should_schedule = {
        let mut guard = controller
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let unchanged = match guard.backend {
            #[cfg(target_os = "linux")]
            TrayBackend::NativeMenu => {
                guard.pending_fingerprint.is_none()
                    && guard.last_fingerprint.as_ref() == Some(&new_fp)
            }
            #[cfg(target_os = "linux")]
            TrayBackend::X11StatusIcon => {
                guard.pending_fingerprint.is_none()
                    && guard
                        .last_fingerprint
                        .as_ref()
                        .map(|fp| fp.total_visible)
                        == Some(new_fp.total_visible)
            }
            #[cfg(not(target_os = "linux"))]
            TrayBackend::PopoverWithNativeTray => {
                guard.pending_fingerprint.is_none()
                    && guard
                        .last_fingerprint
                        .as_ref()
                        .map(|fp| fp.total_visible)
                        == Some(new_fp.total_visible)
            }
        };
        if unchanged {
            return;
        }
        guard.pending_fingerprint = Some(new_fp);
        if guard.sync_scheduled {
            false
        } else {
            guard.sync_scheduled = true;
            true
        }
    };

    if should_schedule {
        let app_handle = app.clone();
        if app
            .run_on_main_thread(move || {
                apply_pending_sync(&app_handle);
            })
            .is_err()
        {
            let mut guard = controller
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.sync_scheduled = false;
        }
    }
}

fn apply_pending_sync(app: &AppHandle) {
    let Some(controller) = app.try_state::<TrayController>() else {
        return;
    };

    // Bounded loop so rapid updates coalesce cleanly without starving the GTK/UI event loop.
    for _ in 0..4 {
        let (backend, next_fp) = {
            let mut guard = controller
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(fp) = guard.pending_fingerprint.take() else {
                guard.sync_scheduled = false;
                return;
            };
            (guard.backend, fp)
        };

        match backend {
            #[cfg(target_os = "linux")]
            TrayBackend::X11StatusIcon => {
                x11_status_icon::update_tooltip_on_main_thread(&format_tooltip(
                    next_fp.total_visible,
                ));
                let mut guard = controller
                    .inner
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                guard.last_fingerprint = Some(next_fp);
                if guard.pending_fingerprint.is_none() {
                    guard.sync_scheduled = false;
                    return;
                }
            }
            #[cfg(target_os = "linux")]
            TrayBackend::NativeMenu => {
                let Some((menu, header, old_dynamic_count)) = ({
                    let guard = controller
                        .inner
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    if guard.last_fingerprint.as_ref() == Some(&next_fp) {
                        None
                    } else {
                        guard.native_menu.as_ref().map(|m| {
                            (m.menu.clone(), m.header.clone(), m.dynamic_count)
                        })
                    }
                }) else {
                    continue;
                };

                // Mutate the attached menu in place on the main thread with the controller lock
                // released. We never call `tray.set_menu` again after `setup_tray`, avoiding
                // Linux AppIndicator / libdbusmenu use-after-free crashes.
                let (new_dynamic_count, new_actions, ok) =
                    update_menu_in_place(app, &menu, &header, old_dynamic_count, &next_fp);

                if ok {
                    if let Some(tray) = app.tray_by_id(TRAY_ID) {
                        let _ = tray.set_tooltip(Some(format_tooltip(next_fp.total_visible)));
                    }
                }

                let mut guard = controller
                    .inner
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if let Some(native) = guard.native_menu.as_mut() {
                    native.dynamic_count = new_dynamic_count;
                }
                guard.actions = new_actions;
                guard.last_fingerprint = if ok { Some(next_fp) } else { None };
                if guard.pending_fingerprint.is_none() {
                    guard.sync_scheduled = false;
                    return;
                }
            }
            #[cfg(not(target_os = "linux"))]
            TrayBackend::PopoverWithNativeTray => {
                if let Some(tray) = app.tray_by_id(TRAY_ID) {
                    let _ = tray.set_tooltip(Some(format_tooltip(next_fp.total_visible)));
                }
                let mut guard = controller
                    .inner
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                guard.last_fingerprint = Some(next_fp);
                if guard.pending_fingerprint.is_none() {
                    guard.sync_scheduled = false;
                    return;
                }
            }
        }
    }

    let mut guard = controller
        .inner
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.sync_scheduled = false;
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

        let (changed, backend) = {
            let mut guard = controller
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.last_theme_check = Instant::now();
            let changed = if guard.panel_theme != detected {
                guard.panel_theme = detected;
                true
            } else {
                false
            };
            (changed, guard.backend)
        };

        if changed {
            let app_handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                let icon = load_tray_icon(detected);
                match backend {
                    TrayBackend::X11StatusIcon => {
                        x11_status_icon::update_icon_on_main_thread(&icon);
                    }
                    TrayBackend::NativeMenu => {
                        if let Some(tray) = app_handle.tray_by_id(TRAY_ID) {
                            let _ = tray.set_icon(Some(icon));
                        }
                    }
                }
            });
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (app, detected);
    }
}

pub fn show_main_window(app: &AppHandle) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = app_handle.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    });
}

pub fn quit_app(app: &AppHandle) {
    if let Some(guard) = app.try_state::<SingleInstanceGuard>() {
        guard.cleanup();
    }
    app.exit(0);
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

pub fn select_tray_entries(
    entries: &[PortEntry],
    favorites: &HashSet<String>,
) -> (usize, Vec<PortEntry>) {
    let mut visible: Vec<PortEntry> = entries
        .iter()
        .filter(|entry| !entry.is_core_os || favorites.contains(&entry.favorite_key))
        .cloned()
        .collect();

    let total = visible.len();

    visible.sort_by(|a, b| {
        let a_fav = favorites.contains(&a.favorite_key);
        let b_fav = favorites.contains(&b.favorite_key);
        b_fav
            .cmp(&a_fav)
            .then_with(|| a.port.cmp(&b.port))
            .then_with(|| a.protocol.cmp(&b.protocol))
            .then_with(|| a.pid.cmp(&b.pid))
            .then_with(|| a.id.cmp(&b.id))
    });

    visible.truncate(MAX_TRAY_ENTRIES);
    (total, visible)
}

pub fn build_fingerprint(
    snapshot: &PortSnapshot,
    favorites: &HashSet<String>,
) -> TrayMenuFingerprint {
    let (total_visible, selected) = select_tray_entries(&snapshot.entries, favorites);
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
            let pids = if entry.pids.is_empty() {
                entry.pid.into_iter().collect()
            } else {
                entry.pids.clone()
            };
            let is_favorite = favorites.contains(&entry.favorite_key);
            TrayPortItem {
                id: entry.id,
                favorite_key: entry.favorite_key,
                is_favorite,
                port: entry.port,
                protocol: entry.protocol,
                bind_address: entry.bind_address,
                pid: entry.pid,
                pids,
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

#[cfg(not(target_os = "linux"))]
fn build_minimal_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;
    let open_app = MenuItem::with_id(app, MENU_ID_OPEN_APP, "Open iPort", true, None::<&str>)?;
    menu.append(&open_app)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    let quit = MenuItem::with_id(app, MENU_ID_QUIT, "Quit iPort", true, None::<&str>)?;
    menu.append(&quit)?;
    Ok(menu)
}

#[cfg(target_os = "linux")]
fn build_base_menu(
    app: &AppHandle,
    total_visible: usize,
) -> tauri::Result<(Menu<tauri::Wry>, MenuItem<tauri::Wry>)> {
    let menu = Menu::new(app)?;

    let header = MenuItem::with_id(
        app,
        MENU_ID_HEADER,
        format_header(total_visible),
        false,
        None::<&str>,
    )?;
    menu.append(&header)?;

    // Dynamic port submenus (and optional "Show all...") are inserted/removed at indices
    // `1..=dynamic_count`. The static tail items below remain permanently mounted so they are
    // never destroyed or recreated while the user interacts with them (e.g. clicking Refresh).
    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let open_app = MenuItem::with_id(app, MENU_ID_OPEN_APP, "Open iPort", true, None::<&str>)?;
    menu.append(&open_app)?;

    let refresh = MenuItem::with_id(app, MENU_ID_REFRESH, "Refresh", true, None::<&str>)?;
    menu.append(&refresh)?;

    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let quit = MenuItem::with_id(app, MENU_ID_QUIT, "Quit iPort", true, None::<&str>)?;
    menu.append(&quit)?;

    Ok((menu, header))
}

#[cfg(target_os = "linux")]
fn build_port_submenu(
    app: &AppHandle,
    item: &TrayPortItem,
) -> tauri::Result<(Submenu<tauri::Wry>, HashMap<String, TrayMenuAction>)> {
    let submenu = Submenu::new(app, &item.label, true)?;
    let mut actions = HashMap::new();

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

    let fav_id = format!("port:favorite:{}", item.id);
    let fav_label = if item.is_favorite {
        "Remove from Favorites"
    } else {
        "Add to Favorites"
    };
    let fav_item = MenuItem::with_id(app, &fav_id, fav_label, true, None::<&str>)?;
    submenu.append(&fav_item)?;
    actions.insert(
        fav_id,
        TrayMenuAction::ToggleFavorite {
            favorite_key: item.favorite_key.clone(),
        },
    );

    if !item.pids.is_empty() {
        submenu.append(&PredefinedMenuItem::separator(app)?)?;

        let pid_display = item
            .pids
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        let pid_key = item
            .pids
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join("-");

        let stop_id = format!("port:stop:{pid_key}:{}", item.id);
        let stop_item = MenuItem::with_id(
            app,
            &stop_id,
            format!("Stop Process (PID {pid_display})"),
            true,
            None::<&str>,
        )?;
        submenu.append(&stop_item)?;
        actions.insert(
            stop_id,
            TrayMenuAction::StopProcess {
                pids: item.pids.clone(),
            },
        );

        let kill_id = format!("port:kill:{pid_key}:{}", item.id);
        let kill_item = MenuItem::with_id(
            app,
            &kill_id,
            format!("Force Kill (PID {pid_display})"),
            true,
            None::<&str>,
        )?;
        submenu.append(&kill_item)?;
        actions.insert(
            kill_id,
            TrayMenuAction::ForceKillProcess {
                pids: item.pids.clone(),
            },
        );
    }

    Ok((submenu, actions))
}

#[cfg(target_os = "linux")]
fn update_menu_in_place(
    app: &AppHandle,
    menu: &Menu<tauri::Wry>,
    header: &MenuItem<tauri::Wry>,
    old_dynamic_count: usize,
    fp: &TrayMenuFingerprint,
) -> (usize, HashMap<String, TrayMenuAction>, bool) {
    let mut ok = true;

    if header.set_text(format_header(fp.total_visible)).is_err() {
        ok = false;
    }

    let mut current_dynamic_count = old_dynamic_count;
    for pos in (1..=old_dynamic_count).rev() {
        match menu.remove_at(pos) {
            Ok(_) => {
                current_dynamic_count = current_dynamic_count.saturating_sub(1);
            }
            Err(_) => {
                return (current_dynamic_count, HashMap::new(), false);
            }
        }
    }

    let mut actions = HashMap::new();
    let mut insert_pos = 1usize;

    for item in &fp.items {
        let Ok((submenu, submenu_actions)) = build_port_submenu(app, item) else {
            return (current_dynamic_count, actions, false);
        };
        if menu.insert(&submenu, insert_pos).is_err() {
            return (current_dynamic_count, actions, false);
        }
        actions.extend(submenu_actions);
        insert_pos += 1;
        current_dynamic_count += 1;
    }

    if fp.total_visible > MAX_TRAY_ENTRIES {
        let Ok(show_all) = MenuItem::with_id(
            app,
            MENU_ID_SHOW_ALL,
            format!("Show all {} ports in iPort...", fp.total_visible),
            true,
            None::<&str>,
        ) else {
            return (current_dynamic_count, actions, false);
        };
        if menu.insert(&show_all, insert_pos).is_err() {
            return (current_dynamic_count, actions, false);
        }
        current_dynamic_count += 1;
    }

    (current_dynamic_count, actions, ok)
}

fn resolve_menu_action(
    actions: &HashMap<String, TrayMenuAction>,
    menu_id: &str,
) -> Option<TrayMenuAction> {
    match menu_id {
        MENU_ID_OPEN_APP | MENU_ID_SHOW_ALL => Some(TrayMenuAction::ShowWindow),
        MENU_ID_REFRESH => Some(TrayMenuAction::Refresh),
        MENU_ID_QUIT => Some(TrayMenuAction::Quit),
        MENU_ID_HEADER => None,
        _ => actions.get(menu_id).cloned(),
    }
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
        resolve_menu_action(&guard.actions, menu_id)
    };

    let Some(action) = action else {
        return;
    };

    match action {
        TrayMenuAction::ShowWindow => {
            hide_popover(app);
            show_main_window(app);
        }
        TrayMenuAction::Quit => {
            quit_app(app);
        }
        TrayMenuAction::Refresh => {
            let app_handle = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    let state_cloned = state.inner().clone();
                    let _ =
                        monitor::refresh_and_sync_with_theme(&app_handle, &state_cloned, true)
                            .await;
                }
            });
        }
        TrayMenuAction::ToggleFavorite { favorite_key } => {
            let app_handle = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    let state_cloned = state.inner().clone();
                    if let Err(err) = monitor::toggle_favorite_and_sync(
                        &app_handle,
                        &state_cloned,
                        &favorite_key,
                    )
                    .await
                    {
                        let res = ActionResult {
                            ok: false,
                            message: err,
                            requires_elevation: false,
                        };
                        let app_for_feedback = app_handle.clone();
                        let _ = tokio::task::spawn_blocking(move || {
                            report_action_feedback(&app_for_feedback, &res);
                        })
                        .await;
                    }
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
        TrayMenuAction::StopProcess { pids } => {
            spawn_signal_and_refresh(app.clone(), pids, false);
        }
        TrayMenuAction::ForceKillProcess { pids } => {
            spawn_signal_and_refresh(app.clone(), pids, true);
        }
    }
}

fn spawn_signal_and_refresh(app: AppHandle, pids: Vec<u32>, force: bool) {
    tauri::async_runtime::spawn(async move {
        let fallback_label = pids
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        let res = tokio::task::spawn_blocking(move || {
            if force {
                actions::kill_processes(&pids)
            } else {
                actions::stop_processes(&pids)
            }
        })
        .await
        .unwrap_or(ActionResult {
            ok: false,
            message: format!("Failed to signal PID {fallback_label}."),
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
    use crate::models::{compute_favorite_key, DockerMeta, ServiceManager, SnapshotCounts, SourceType};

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
            favorite_key: compute_favorite_key(protocol, port, process_name, None, None),
            port,
            protocol,
            bind_address: "127.0.0.1".to_string(),
            bind_addresses: vec!["127.0.0.1".to_string()],
            state: "LISTEN".to_string(),
            pid,
            pids: pid.into_iter().collect(),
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

        let empty_favs = HashSet::new();
        let (total, selected) = select_tray_entries(&entries, &empty_favs);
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
    fn prioritizes_favorites_at_top_of_tray_within_cap() {
        let mut entries = vec![
            make_entry(53, Protocol::Udp, Some(10), "systemd-resolved", true),
            make_entry(8000, Protocol::Tcp, Some(500), "uvicorn", false),
            make_entry(9000, Protocol::Tcp, Some(600), "api", false),
        ];
        for port in 3000..3016 {
            entries.push(make_entry(port, Protocol::Tcp, Some(port as u32), "srv", false));
        }

        let mut favs = HashSet::new();
        favs.insert(entries[1].favorite_key.clone()); // 8000 uvicorn
        favs.insert(entries[2].favorite_key.clone()); // 9000 api

        let (total, selected) = select_tray_entries(&entries, &favs);
        assert_eq!(total, 18);
        assert_eq!(selected.len(), MAX_TRAY_ENTRIES);

        // Favorites appear first in deterministic port order, even though their ports exceed the top-15 cutoff
        assert_eq!(selected[0].port, 8000);
        assert_eq!(selected[1].port, 9000);
        assert_eq!(selected[2].port, 3000);

        // Labels stay clean without star prefix
        assert_eq!(format_row_label(&selected[0]), "8000 · uvicorn");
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

        let empty_favs = HashSet::new();
        assert_eq!(
            build_fingerprint(&snap_a, &empty_favs),
            build_fingerprint(&snap_same_menu, &empty_favs)
        );

        // Changing cwd changes Reveal Folder visibility -> fingerprint must change
        let mut e1_no_cwd = e1.clone();
        e1_no_cwd.cwd = None;
        let snap_diff_cwd = PortSnapshot {
            timestamp_ms: 5000,
            entries: vec![e1_no_cwd],
            counts: SnapshotCounts::default(),
        };
        assert_ne!(
            build_fingerprint(&snap_a, &empty_favs),
            build_fingerprint(&snap_diff_cwd, &empty_favs)
        );

        // Changing bind address changes Open/Copy URL -> fingerprint must change
        let mut e1_diff_bind = e1.clone();
        e1_diff_bind.bind_address = "0.0.0.0".to_string();
        let snap_diff_bind = PortSnapshot {
            timestamp_ms: 7000,
            entries: vec![e1_diff_bind],
            counts: SnapshotCounts::default(),
        };
        assert_ne!(
            build_fingerprint(&snap_a, &empty_favs),
            build_fingerprint(&snap_diff_bind, &empty_favs)
        );

        // Adding a core OS entry does NOT affect non-OS tray fingerprint
        let snap_with_os = PortSnapshot {
            timestamp_ms: 9000,
            entries: vec![
                e1.clone(),
                make_entry(53, Protocol::Udp, Some(10), "systemd-resolved", true),
            ],
            counts: SnapshotCounts::default(),
        };
        assert_eq!(
            build_fingerprint(&snap_a, &empty_favs),
            build_fingerprint(&snap_with_os, &empty_favs)
        );

        // Toggling favorite state changes fingerprint even for a single entry so submenu label updates
        let mut favs = HashSet::new();
        favs.insert(e1.favorite_key.clone());
        let fp_unfav = build_fingerprint(&snap_a, &empty_favs);
        let fp_fav = build_fingerprint(&snap_a, &favs);
        assert_ne!(fp_unfav, fp_fav);
        assert!(!fp_unfav.items[0].is_favorite);
        assert!(fp_fav.items[0].is_favorite);
        assert_eq!(fp_fav.items[0].favorite_key, e1.favorite_key);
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

    #[test]
    fn resolves_static_and_dynamic_menu_actions_reliably() {
        let mut dynamic = HashMap::new();
        dynamic.insert(
            "port:open:tcp:3000:127.0.0.1:42".to_string(),
            TrayMenuAction::OpenBrowser {
                port: 3000,
                bind_address: "127.0.0.1".to_string(),
            },
        );
        dynamic.insert(
            "port:favorite:tcp:3000:127.0.0.1:42".to_string(),
            TrayMenuAction::ToggleFavorite {
                favorite_key: "tcp:3000:proc:node".to_string(),
            },
        );

        // Static menu IDs always resolve even without being in the dynamic actions map
        assert_eq!(
            resolve_menu_action(&dynamic, MENU_ID_REFRESH),
            Some(TrayMenuAction::Refresh)
        );
        assert_eq!(
            resolve_menu_action(&dynamic, MENU_ID_QUIT),
            Some(TrayMenuAction::Quit)
        );
        assert_eq!(
            resolve_menu_action(&dynamic, MENU_ID_OPEN_APP),
            Some(TrayMenuAction::ShowWindow)
        );
        assert_eq!(
            resolve_menu_action(&dynamic, MENU_ID_SHOW_ALL),
            Some(TrayMenuAction::ShowWindow)
        );
        assert_eq!(resolve_menu_action(&dynamic, MENU_ID_HEADER), None);

        // Dynamic port actions resolve from the map
        assert_eq!(
            resolve_menu_action(&dynamic, "port:open:tcp:3000:127.0.0.1:42"),
            Some(TrayMenuAction::OpenBrowser {
                port: 3000,
                bind_address: "127.0.0.1".to_string(),
            })
        );
        assert_eq!(
            resolve_menu_action(&dynamic, "port:favorite:tcp:3000:127.0.0.1:42"),
            Some(TrayMenuAction::ToggleFavorite {
                favorite_key: "tcp:3000:proc:node".to_string(),
            })
        );
        assert_eq!(resolve_menu_action(&dynamic, "unknown:id"), None);
    }
}
