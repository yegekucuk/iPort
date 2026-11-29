#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
use std::io::Write;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::Path;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
use std::process::{Command, Stdio};

use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use crate::models::{ActionResult, SystemThemeInfo};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

enum SignalOutcome {
    Signaled(ActionResult),
    AlreadyExited(ActionResult),
    Failed(ActionResult),
}

impl SignalOutcome {
    fn into_result(self) -> ActionResult {
        match self {
            SignalOutcome::Signaled(r)
            | SignalOutcome::AlreadyExited(r)
            | SignalOutcome::Failed(r) => r,
        }
    }
}

pub fn stop_process(pid: u32) -> ActionResult {
    send_termination_signal(pid, false).into_result()
}

pub fn kill_process(pid: u32) -> ActionResult {
    send_termination_signal(pid, true).into_result()
}

pub fn stop_processes(pids: &[u32]) -> ActionResult {
    signal_multiple_processes(pids, false)
}

pub fn kill_processes(pids: &[u32]) -> ActionResult {
    signal_multiple_processes(pids, true)
}

fn format_multi_signal_action(force: bool) -> &'static str {
    #[cfg(windows)]
    {
        if force {
            "Force killed"
        } else {
            "Stopped"
        }
    }
    #[cfg(not(windows))]
    {
        if force {
            "Sent SIGKILL to"
        } else {
            "Sent SIGTERM to"
        }
    }
}

fn signal_multiple_processes(pids: &[u32], force: bool) -> ActionResult {
    let mut unique = Vec::new();
    for &pid in pids {
        if !unique.contains(&pid) {
            unique.push(pid);
        }
    }

    if unique.is_empty() {
        return ActionResult {
            ok: false,
            message: "No PID available to signal.".to_string(),
            requires_elevation: false,
        };
    }

    if unique.len() == 1 {
        return send_termination_signal(unique[0], force).into_result();
    }

    let mut succeeded = Vec::new();
    let mut already_exited = Vec::new();
    let mut failed_msgs = Vec::new();
    let mut requires_elevation = false;

    for pid in unique {
        match send_termination_signal(pid, force) {
            SignalOutcome::Signaled(_) => succeeded.push(pid),
            SignalOutcome::AlreadyExited(_) => already_exited.push(pid),
            SignalOutcome::Failed(res) => {
                requires_elevation |= res.requires_elevation;
                failed_msgs.push(res.message);
            }
        }
    }

    let action_desc = format_multi_signal_action(force);
    let join_pids = |list: &[u32]| {
        list.iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    };

    if failed_msgs.is_empty() {
        if succeeded.is_empty() {
            let exited_list = join_pids(&already_exited);
            ActionResult {
                ok: true,
                message: format!("Processes PIDs {exited_list} have already exited."),
                requires_elevation: false,
            }
        } else if already_exited.is_empty() {
            let pid_list = join_pids(&succeeded);
            ActionResult {
                ok: true,
                message: format!("{action_desc} PIDs {pid_list}."),
                requires_elevation: false,
            }
        } else {
            let pid_list = join_pids(&succeeded);
            let exited_list = join_pids(&already_exited);
            ActionResult {
                ok: true,
                message: format!(
                    "{action_desc} PID(s) {pid_list} (PID {exited_list} already exited)."
                ),
                requires_elevation: false,
            }
        }
    } else if succeeded.is_empty() {
        ActionResult {
            ok: false,
            message: failed_msgs.join(" "),
            requires_elevation,
        }
    } else {
        let pid_list = join_pids(&succeeded);
        ActionResult {
            ok: false,
            message: format!(
                "{action_desc} PID(s) {pid_list}, but some failed: {}",
                failed_msgs.join(" ")
            ),
            requires_elevation,
        }
    }
}

fn send_termination_signal(pid: u32, force: bool) -> SignalOutcome {
    if pid == 0 {
        return SignalOutcome::Failed(ActionResult {
            ok: false,
            message: "Refusing to signal PID 0.".to_string(),
            requires_elevation: false,
        });
    }
    if pid == std::process::id() {
        return SignalOutcome::Failed(ActionResult {
            ok: false,
            message: "Refusing to terminate iPort itself.".to_string(),
            requires_elevation: false,
        });
    }

    #[cfg(unix)]
    {
        let Ok(pid_t) = libc::pid_t::try_from(pid) else {
            return SignalOutcome::Failed(ActionResult {
                ok: false,
                message: format!("Refusing to signal invalid PID {pid}."),
                requires_elevation: false,
            });
        };
        let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
        let sig_name = if force { "SIGKILL" } else { "SIGTERM" };
        let rc = unsafe { libc::kill(pid_t, sig) };
        if rc == 0 {
            return SignalOutcome::Signaled(ActionResult {
                ok: true,
                message: format!("Sent {sig_name} to PID {pid}."),
                requires_elevation: false,
            });
        }

        let err = std::io::Error::last_os_error();
        match err.raw_os_error() {
            Some(libc::EPERM) => SignalOutcome::Failed(ActionResult {
                ok: false,
                message: format!(
                    "Permission denied signaling PID {pid}. Elevated privileges are required."
                ),
                requires_elevation: true,
            }),
            Some(libc::ESRCH) => SignalOutcome::AlreadyExited(ActionResult {
                ok: false,
                message: format!("Process PID {pid} has already exited."),
                requires_elevation: false,
            }),
            _ => SignalOutcome::Failed(ActionResult {
                ok: false,
                message: format!("Failed to send {sig_name} to PID {pid}: {err}"),
                requires_elevation: false,
            }),
        }
    }

    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string()]);
        if force {
            cmd.arg("/F");
        }
        cmd.creation_flags(CREATE_NO_WINDOW);
        match cmd.output() {
            Ok(output) if output.status.success() => SignalOutcome::Signaled(ActionResult {
                ok: true,
                message: format!(
                    "{} PID {pid}.",
                    if force { "Force killed" } else { "Stopped" }
                ),
                requires_elevation: false,
            }),
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let lower = stderr.to_ascii_lowercase();
                if lower.contains("not found") {
                    return SignalOutcome::AlreadyExited(ActionResult {
                        ok: false,
                        message: format!("Process PID {pid} has already exited."),
                        requires_elevation: false,
                    });
                }
                let needs_admin = lower.contains("access is denied");
                SignalOutcome::Failed(ActionResult {
                    ok: false,
                    message: if stderr.is_empty() {
                        format!("taskkill failed for PID {pid}.")
                    } else {
                        stderr
                    },
                    requires_elevation: needs_admin,
                })
            }
            Err(err) => SignalOutcome::Failed(ActionResult {
                ok: false,
                message: format!("Failed to run taskkill for PID {pid}: {err}"),
                requires_elevation: false,
            }),
        }
    }

    #[cfg(all(not(unix), not(windows)))]
    {
        let _ = force;
        SignalOutcome::Failed(ActionResult {
            ok: false,
            message: "Process signaling is unsupported on this OS.".to_string(),
            requires_elevation: false,
        })
    }
}

pub fn build_browser_url(port: u16, bind_address: &str, use_https: Option<bool>) -> String {
    let is_https = use_https.unwrap_or(port == 443 || port == 8443);
    let scheme = if is_https { "https" } else { "http" };
    let trimmed = bind_address.trim();

    let host = if trimmed.is_empty() || matches!(trimmed, "0.0.0.0" | "::" | "*" | "[::]") {
        "localhost".to_string()
    } else if trimmed.contains(':') && !trimmed.starts_with('[') {
        format!("[{trimmed}]")
    } else {
        trimmed.to_string()
    };

    format!("{scheme}://{host}:{port}")
}

pub fn open_in_browser(
    app: &AppHandle,
    port: u16,
    bind_address: &str,
    use_https: Option<bool>,
) -> ActionResult {
    let url = build_browser_url(port, bind_address, use_https);
    match app.opener().open_url(url.clone(), None::<&str>) {
        Ok(()) => ActionResult {
            ok: true,
            message: format!("Opened {url}"),
            requires_elevation: false,
        },
        Err(err) => ActionResult {
            ok: false,
            message: format!("Could not open {url}: {err}"),
            requires_elevation: false,
        },
    }
}

pub fn reveal_in_folder(app: &AppHandle, path: &str) -> ActionResult {
    let target = Path::new(path);
    if !target.exists() {
        return ActionResult {
            ok: false,
            message: format!("Directory does not exist: {path}"),
            requires_elevation: false,
        };
    }

    match app.opener().reveal_item_in_dir(target) {
        Ok(()) => ActionResult {
            ok: true,
            message: format!("Opened {path}"),
            requires_elevation: false,
        },
        Err(err) => ActionResult {
            ok: false,
            message: format!("Could not open folder {path}: {err}"),
            requires_elevation: false,
        },
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn pipe_to_clipboard_command(program: &str, args: &[&str], text: &str) -> Result<(), String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|err| format!("{program}: {err}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|err| format!("{program} stdin: {err}"))?;
    }

    let status = child
        .wait()
        .map_err(|err| format!("{program} wait: {err}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} exited with status {status}"))
    }
}

pub fn copy_to_clipboard(text: &str) -> ActionResult {
    #[cfg(target_os = "linux")]
    {
        let is_wayland = std::env::var("WAYLAND_DISPLAY")
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);

        let candidates: &[(&str, &[&str])] = if is_wayland {
            &[
                ("wl-copy", &[]),
                ("xclip", &["-selection", "clipboard"]),
                ("xsel", &["--clipboard", "--input"]),
            ]
        } else {
            &[
                ("xclip", &["-selection", "clipboard"]),
                ("xsel", &["--clipboard", "--input"]),
                ("wl-copy", &[]),
            ]
        };

        for (program, args) in candidates {
            if pipe_to_clipboard_command(program, args, text).is_ok() {
                return ActionResult {
                    ok: true,
                    message: format!("Copied {text}"),
                    requires_elevation: false,
                };
            }
        }

        ActionResult {
            ok: false,
            message: "Could not copy URL: install wl-copy, xclip, or xsel.".to_string(),
            requires_elevation: false,
        }
    }

    #[cfg(target_os = "macos")]
    {
        match pipe_to_clipboard_command("pbcopy", &[], text) {
            Ok(()) => ActionResult {
                ok: true,
                message: format!("Copied {text}"),
                requires_elevation: false,
            },
            Err(err) => ActionResult {
                ok: false,
                message: format!("Could not copy URL: {err}"),
                requires_elevation: false,
            },
        }
    }

    #[cfg(target_os = "windows")]
    {
        match pipe_to_clipboard_command("clip", &[], text) {
            Ok(()) => ActionResult {
                ok: true,
                message: format!("Copied {text}"),
                requires_elevation: false,
            },
            Err(err) => ActionResult {
                ok: false,
                message: format!("Could not copy URL: {err}"),
                requires_elevation: false,
            },
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = text;
        ActionResult {
            ok: false,
            message: "Clipboard copy is unsupported on this OS.".to_string(),
            requires_elevation: false,
        }
    }
}

pub fn send_desktop_notification(title: &str, body: &str) {
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("notify-send")
            .args(["--app-name=iPort", "--icon=iport", title, body])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("osascript")
            .args([
                "-e",
                "on run {t, b}",
                "-e",
                "display notification b with title t",
                "-e",
                "end run",
                "--",
                title,
                body,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (title, body);
    }
}

pub fn read_system_theme() -> SystemThemeInfo {
    #[cfg(target_os = "linux")]
    {
        let gtk_theme = read_gsettings("gtk-theme").unwrap_or_else(|| "Adwaita".to_string());
        let color_scheme = read_gsettings("color-scheme").unwrap_or_else(|| "default".to_string());
        let gnome_accent = read_gsettings("accent-color");

        let (accent_hex, accent_dark_hex) = if let Some(accent) = gnome_accent.as_deref() {
            resolve_gnome_accent_key(accent).unwrap_or_else(|| resolve_gnome_accent(&gtk_theme))
        } else {
            resolve_gnome_accent(&gtk_theme)
        };

        SystemThemeInfo {
            color_scheme,
            gtk_theme,
            accent_hex: accent_hex.to_string(),
            accent_dark_hex: accent_dark_hex.to_string(),
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        SystemThemeInfo {
            color_scheme: "default".to_string(),
            gtk_theme: "Adwaita".to_string(),
            accent_hex: "#3584E4".to_string(),
            accent_dark_hex: "#78AEED".to_string(),
        }
    }
}

#[cfg(target_os = "linux")]
fn read_gsettings(key: &str) -> Option<String> {
    read_gsettings_key("org.gnome.desktop.interface", key)
}

#[cfg(target_os = "linux")]
pub(crate) fn read_gsettings_key(schema: &str, key: &str) -> Option<String> {
    let output = Command::new("gsettings")
        .args(["get", schema, key])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    let cleaned = raw.trim().trim_matches('\'').trim();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_string())
    }
}

#[cfg(target_os = "linux")]
fn resolve_gnome_accent_key(key: &str) -> Option<(&'static str, &'static str)> {
    match key.trim().to_ascii_lowercase().as_str() {
        "blue" => Some(("#3584E4", "#78AEED")),
        "teal" => Some(("#2190A4", "#56C2D6")),
        "green" => Some(("#26A269", "#57E389")),
        "yellow" => Some(("#CD9309", "#F8E45C")),
        "orange" => Some(("#E66100", "#FFA348")),
        "red" => Some(("#E01B24", "#FF7B63")),
        "pink" => Some(("#D56199", "#F38FB9")),
        "purple" => Some(("#9141AC", "#DC8ADD")),
        "slate" => Some(("#6F8396", "#9AAAB9")),
        _ => None,
    }
}

pub fn resolve_gnome_accent(gtk_theme: &str) -> (&'static str, &'static str) {
    let lower = gtk_theme.trim().to_ascii_lowercase();
    let base = lower
        .strip_suffix("-dark")
        .or_else(|| lower.strip_suffix("-light"))
        .unwrap_or(lower.as_str());

    match base {
        "yaru" => ("#E95420", "#F27447"),
        "yaru-blue" => ("#0073E5", "#5BA4F5"),
        "yaru-bark" => ("#787859", "#A5A585"),
        "yaru-sage" => ("#657B69", "#8FA893"),
        "yaru-olive" => ("#4B8501", "#78B82A"),
        "yaru-viridian" => ("#03875B", "#34B88A"),
        "yaru-prussiangreen" => ("#308280", "#5CB0AE"),
        "yaru-purple" => ("#7764D8", "#9D8DF0"),
        "yaru-magenta" => ("#B34CB3", "#D47AD4"),
        "yaru-red" => ("#DA3450", "#F2667D"),
        _ => ("#3584E4", "#78AEED"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_ubuntu_yaru_and_adwaita_accents() {
        assert_eq!(resolve_gnome_accent("Yaru"), ("#E95420", "#F27447"));
        assert_eq!(resolve_gnome_accent("Yaru-dark"), ("#E95420", "#F27447"));
        assert_eq!(resolve_gnome_accent("Yaru-blue-dark"), ("#0073E5", "#5BA4F5"));
        assert_eq!(resolve_gnome_accent("Yaru-sage"), ("#657B69", "#8FA893"));
        assert_eq!(resolve_gnome_accent("Adwaita"), ("#3584E4", "#78AEED"));
    }

    #[test]
    fn builds_browser_urls_cleanly() {
        assert_eq!(build_browser_url(3000, "0.0.0.0", None), "http://localhost:3000");
        assert_eq!(build_browser_url(8000, "::", None), "http://localhost:8000");
        assert_eq!(build_browser_url(5173, "127.0.0.1", None), "http://127.0.0.1:5173");
        assert_eq!(build_browser_url(8443, "::1", None), "https://[::1]:8443");
        assert_eq!(build_browser_url(3000, "127.0.0.1", Some(true)), "https://127.0.0.1:3000");
    }

    #[test]
    fn rejects_zero_self_and_overflowing_pids() {
        let zero = stop_process(0);
        assert!(!zero.ok);

        let self_res = stop_process(std::process::id());
        assert!(!self_res.ok);

        #[cfg(unix)]
        {
            let overflow = stop_process(u32::MAX);
            assert!(!overflow.ok);
            assert!(overflow.message.contains("invalid PID"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn multi_pid_signal_treats_already_exited_siblings_as_non_fatal() {
        // Spawn a real short-lived child so we get a live PID to stop alongside a non-existent sibling.
        let mut child = Command::new("sleep")
            .arg("5")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn sleep child");
        let live_pid = child.id();

        // Spawn and reap another child so its PID is guaranteed to have exited (ESRCH).
        let mut dead_child = Command::new("true").spawn().expect("spawn true child");
        let dead_pid = dead_child.id();
        let _ = dead_child.wait();

        let res = stop_processes(&[live_pid, dead_pid]);
        let _ = child.wait();
        assert!(
            res.ok,
            "expected multi-PID stop with an already-exited sibling to succeed, got: {}",
            res.message
        );
    }
}
