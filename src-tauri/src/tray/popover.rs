use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Monitor, PhysicalPosition, Position,
    Rect, Size, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

pub const POPOVER_WINDOW_LABEL: &str = "tray-popover";
pub const POPOVER_SHOWN_EVENT: &str = "tray:popover-shown";

pub const POPOVER_WIDTH: f64 = 332.0;
pub const POPOVER_INITIAL_HEIGHT: f64 = 420.0;
pub const POPOVER_MIN_HEIGHT: f64 = 160.0;
pub const POPOVER_MAX_HEIGHT: f64 = 560.0;

pub const BLUR_DEBOUNCE: Duration = Duration::from_millis(250);
const POPOVER_EDGE_MARGIN: f64 = 8.0;
const POPOVER_ANCHOR_GAP: f64 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectF {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl RectF {
    pub fn center(self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    pub fn right(self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(self) -> f64 {
        self.y + self.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PopoverAnchor {
    /// Logical coordinates (e.g. Linux GDK `gtk_status_icon_get_geometry` or macOS Logical).
    Logical(RectF),
    /// Physical coordinates (e.g. Windows `TrayIconEvent` physical rect).
    Physical(RectF),
}

impl PopoverAnchor {
    pub fn from_tauri_rect(rect: Rect) -> Self {
        match (rect.position, rect.size) {
            (Position::Logical(pos), Size::Logical(size)) => Self::Logical(RectF {
                x: pos.x,
                y: pos.y,
                width: size.width,
                height: size.height,
            }),
            (Position::Physical(pos), Size::Physical(size)) => Self::Physical(RectF {
                x: f64::from(pos.x),
                y: f64::from(pos.y),
                width: f64::from(size.width),
                height: f64::from(size.height),
            }),
            (pos, size) => {
                let p = pos.to_physical::<f64>(1.0);
                let s = size.to_physical::<f64>(1.0);
                Self::Physical(RectF {
                    x: p.x,
                    y: p.y,
                    width: s.width,
                    height: s.height,
                })
            }
        }
    }

    fn monitor_lookup_point(self) -> (f64, f64) {
        match self {
            Self::Logical(rect) | Self::Physical(rect) => rect.center(),
        }
    }

    #[cfg(any(target_os = "linux", test))]
    fn to_logical(self, scale_factor: f64) -> RectF {
        let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        match self {
            Self::Logical(r) => r,
            Self::Physical(r) => RectF {
                x: r.x / scale,
                y: r.y / scale,
                width: r.width / scale,
                height: r.height / scale,
            },
        }
    }

    #[cfg(any(not(target_os = "linux"), test))]
    fn to_physical(self, scale_factor: f64) -> RectF {
        let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        match self {
            Self::Logical(r) => RectF {
                x: r.x * scale,
                y: r.y * scale,
                width: r.width * scale,
                height: r.height * scale,
            },
            Self::Physical(r) => r,
        }
    }
}

struct PopoverStateInner {
    last_hidden_at: Option<Instant>,
    last_anchor: Option<PopoverAnchor>,
    current_height: f64,
}

#[derive(Clone)]
pub struct PopoverState {
    inner: Arc<Mutex<PopoverStateInner>>,
}

impl Default for PopoverState {
    fn default() -> Self {
        Self::new()
    }
}

impl PopoverState {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(PopoverStateInner {
                last_hidden_at: None,
                last_anchor: None,
                current_height: POPOVER_INITIAL_HEIGHT,
            })),
        }
    }
}

pub fn clamp_popover_height(height: f64) -> f64 {
    if !height.is_finite() {
        return POPOVER_INITIAL_HEIGHT;
    }
    height.clamp(POPOVER_MIN_HEIGHT, POPOVER_MAX_HEIGHT)
}

pub fn is_within_blur_debounce(
    last_hidden_at: Option<Instant>,
    now: Instant,
    debounce: Duration,
) -> bool {
    match last_hidden_at {
        Some(hidden_at) => now.saturating_duration_since(hidden_at) < debounce,
        None => false,
    }
}

fn clamp_axis(value: f64, min: f64, max: f64, fallback: f64) -> f64 {
    if max < min {
        fallback
    } else {
        value.clamp(min, max)
    }
}

/// Computes the top-left `(x, y)` coordinates for the tray popover in a uniform coordinate space
/// (logical pixels on Linux, physical pixels on macOS/Windows), anchored below the tray icon
/// rect (or flipped above when near the bottom edge) and clamped to `work_area`.
pub fn compute_popover_position(
    anchor: Option<RectF>,
    popover_width: f64,
    popover_height: f64,
    work_area: RectF,
    margin: f64,
    gap: f64,
) -> (f64, f64) {
    let min_x = work_area.x + margin;
    let max_x = work_area.right() - popover_width - margin;
    let min_y = work_area.y + gap;
    let max_y = work_area.bottom() - popover_height - gap;

    let Some(anchor) = anchor else {
        let x = clamp_axis(max_x, min_x, max_x, work_area.x);
        let y = clamp_axis(work_area.y + margin, min_y, max_y, work_area.y);
        return (x, y);
    };

    let preferred_x = anchor.x + anchor.width / 2.0 - popover_width / 2.0;
    let x = clamp_axis(preferred_x, min_x, max_x, work_area.x);

    let below_y = (anchor.bottom() + gap).max(min_y);
    let above_y = anchor.y.min(work_area.bottom()) - popover_height - gap;

    let fits_below = below_y + popover_height <= work_area.bottom() - gap;
    let fits_above = above_y >= min_y;

    let preferred_y = if fits_below {
        below_y
    } else if fits_above {
        above_y
    } else {
        let space_below = work_area.bottom() - anchor.bottom().max(work_area.y);
        let space_above = anchor.y.min(work_area.bottom()) - work_area.y;
        if space_below >= space_above {
            below_y
        } else {
            above_y
        }
    };

    let y = clamp_axis(preferred_y, min_y, max_y, work_area.y);
    (x, y)
}

/// Creates the pre-warmed, initially hidden `"tray-popover"` window during `setup()` on the main
/// thread and registers `PopoverState`.
pub fn create_popover_window(app: &AppHandle) -> tauri::Result<()> {
    if app.try_state::<PopoverState>().is_none() {
        app.manage(PopoverState::new());
    }

    if app.get_webview_window(POPOVER_WINDOW_LABEL).is_some() {
        return Ok(());
    }

    let builder = WebviewWindowBuilder::new(
        app,
        POPOVER_WINDOW_LABEL,
        WebviewUrl::App("index.html".into()),
    )
    .title("iPort")
    .inner_size(POPOVER_WIDTH, POPOVER_INITIAL_HEIGHT)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false)
    .focused(false);

    // On Linux GTK3/tao, `.resizable(false)` calls `gtk_window_set_resizable(false)` on first
    // configure-event, after which `gtk_window_resize` becomes a silent no-op. Keep GTK
    // resizable=true while pinning equal min/max constraints so users cannot resize the
    // popover manually yet programmatic height updates work reliably up and down.
    #[cfg(target_os = "linux")]
    let builder = builder
        .resizable(true)
        .min_inner_size(POPOVER_WIDTH, POPOVER_INITIAL_HEIGHT)
        .max_inner_size(POPOVER_WIDTH, POPOVER_INITIAL_HEIGHT);

    #[cfg(not(target_os = "linux"))]
    let builder = builder.resizable(false).shadow(true);

    builder.build()?;
    Ok(())
}

/// Explicitly hides `"tray-popover"` (e.g. Escape, Open in Browser, Open iPort).
pub fn hide_popover(app: &AppHandle) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = app_handle.get_webview_window(POPOVER_WINDOW_LABEL) {
            let _ = window.hide();
        }
    });
}

/// Handles `WindowEvent::Focused(false)` on `"tray-popover"`.
/// Only records `last_hidden_at` when the popover was actually visible so an explicit
/// `hide_tray_popover` (e.g. Escape) followed by GTK's async focus-out does not block an
/// immediate reopen click.
pub fn hide_popover_on_blur(app: &AppHandle) {
    let Some(window) = app.get_webview_window(POPOVER_WINDOW_LABEL) else {
        return;
    };
    if !window.is_visible().unwrap_or(false) {
        return;
    }

    let _ = window.hide();
    if let Some(state) = app.try_state::<PopoverState>() {
        let mut guard = state
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.last_hidden_at = Some(Instant::now());
    }
}

/// Toggles `"tray-popover"` on the main thread with blur-before-click debouncing.
pub fn toggle_popover(app: &AppHandle, anchor: Option<PopoverAnchor>) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        toggle_popover_on_main_thread(&app_handle, anchor);
    });
}

fn toggle_popover_on_main_thread(app: &AppHandle, anchor: Option<PopoverAnchor>) {
    let Some(window) = app.get_webview_window(POPOVER_WINDOW_LABEL) else {
        return;
    };

    let now = Instant::now();
    let visible = window.is_visible().unwrap_or(false);

    if visible {
        let _ = window.hide();
        if let Some(state) = app.try_state::<PopoverState>() {
            let mut guard = state
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.last_hidden_at = Some(now);
        }
        return;
    }

    let height = if let Some(state) = app.try_state::<PopoverState>() {
        let mut guard = state
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if is_within_blur_debounce(guard.last_hidden_at, now, BLUR_DEBOUNCE) {
            return;
        }
        if anchor.is_some() {
            guard.last_anchor = anchor;
        }
        guard.current_height
    } else {
        POPOVER_INITIAL_HEIGHT
    };

    let effective_anchor = anchor.or_else(|| {
        app.try_state::<PopoverState>().and_then(|state| {
            state
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .last_anchor
        })
    });

    let target_pos = position_popover_window(app, &window, effective_anchor, height);
    let _ = window.show();
    // Re-apply position right after show so X11 window managers (e.g. GNOME Mutter)
    // do not override initial placement when mapping an undecorated window.
    if let Some(pos) = target_pos {
        let _ = window.set_position(pos);
    }
    let _ = window.set_focus();
    let _ = app.emit(POPOVER_SHOWN_EVENT, ());
}

/// Resizes `"tray-popover"` to `height` (clamped to `160.0..=560.0` logical px) on the main
/// thread and re-clamps its position to the monitor work area.
pub fn resize_popover(app: &AppHandle, height: f64) {
    let clamped = clamp_popover_height(height).round();
    let app_handle = app.clone();

    let _ = app.run_on_main_thread(move || {
        let Some(window) = app_handle.get_webview_window(POPOVER_WINDOW_LABEL) else {
            return;
        };

        let (changed, prev_height, last_anchor) =
            if let Some(state) = app_handle.try_state::<PopoverState>() {
                let mut guard = state
                    .inner
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let prev = guard.current_height;
                let changed = (prev - clamped).abs() >= 0.5;
                guard.current_height = clamped;
                (changed, prev, guard.last_anchor)
            } else {
                (true, POPOVER_INITIAL_HEIGHT, None)
            };

        if !changed {
            return;
        }

        let target_size = Size::Logical(LogicalSize::new(POPOVER_WIDTH, clamped));

        #[cfg(target_os = "linux")]
        {
            if clamped >= prev_height {
                let _ = window.set_max_size(Some(target_size));
                let _ = window.set_min_size(Some(target_size));
            } else {
                let _ = window.set_min_size(Some(target_size));
                let _ = window.set_max_size(Some(target_size));
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = prev_height;

        let _ = window.set_size(target_size);
        let _ = position_popover_window(&app_handle, &window, last_anchor, clamped);
    });
}

fn resolve_target_monitor(
    app: &AppHandle,
    window: &WebviewWindow,
    anchor: Option<PopoverAnchor>,
) -> Option<Monitor> {
    if let Some(anchor) = anchor {
        let (cx, cy) = anchor.monitor_lookup_point();
        if let Ok(Some(monitor)) = app.monitor_from_point(cx, cy) {
            return Some(monitor);
        }

        // Fallback matching directly against physical monitor bounds (e.g. macOS Retina where
        // `TrayIconEvent` rect is physical while `monitor_from_point` uses logical points).
        if let Ok(monitors) = app.available_monitors() {
            for monitor in monitors {
                let scale = monitor.scale_factor();
                let rect = match anchor {
                    PopoverAnchor::Physical(r) => r,
                    PopoverAnchor::Logical(r) => RectF {
                        x: r.x * scale,
                        y: r.y * scale,
                        width: r.width * scale,
                        height: r.height * scale,
                    },
                };
                let (px, py) = rect.center();
                let pos = monitor.position();
                let size = monitor.size();
                let left = f64::from(pos.x);
                let top = f64::from(pos.y);
                let right = left + f64::from(size.width);
                let bottom = top + f64::from(size.height);
                if px >= left && px < right && py >= top && py < bottom {
                    return Some(monitor);
                }
            }
        }
    }

    window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten())
}

fn position_popover_window(
    app: &AppHandle,
    window: &WebviewWindow,
    anchor: Option<PopoverAnchor>,
    popover_height_logical: f64,
) -> Option<Position> {
    let monitor = resolve_target_monitor(app, window, anchor)?;
    let scale = {
        let raw = monitor.scale_factor();
        if raw.is_finite() && raw > 0.0 {
            raw
        } else {
            1.0
        }
    };
    let work_area = monitor.work_area();

    #[cfg(target_os = "linux")]
    let target_pos = {
        // On Linux GTK/X11, `Monitor::work_area()` is scaled by `monitor.scale_factor()`,
        // while `gtk_window_move` expects GDK logical coordinates. Passing `Position::Logical`
        // avoids any stale `window.scale_factor()` on unmapped hidden windows.
        let work_logical = RectF {
            x: f64::from(work_area.position.x) / scale,
            y: f64::from(work_area.position.y) / scale,
            width: f64::from(work_area.size.width) / scale,
            height: f64::from(work_area.size.height) / scale,
        };
        let anchor_logical = anchor.map(|a| a.to_logical(scale));
        let (x, y) = compute_popover_position(
            anchor_logical,
            POPOVER_WIDTH,
            popover_height_logical,
            work_logical,
            POPOVER_EDGE_MARGIN,
            POPOVER_ANCHOR_GAP,
        );
        let _ = PhysicalPosition::new(0i32, 0i32);
        Position::Logical(LogicalPosition::new(x.round(), y.round()))
    };

    #[cfg(not(target_os = "linux"))]
    let target_pos = {
        let work_physical = RectF {
            x: f64::from(work_area.position.x),
            y: f64::from(work_area.position.y),
            width: f64::from(work_area.size.width),
            height: f64::from(work_area.size.height),
        };
        let anchor_physical = anchor.map(|a| a.to_physical(scale));
        let (x, y) = compute_popover_position(
            anchor_physical,
            POPOVER_WIDTH * scale,
            popover_height_logical * scale,
            work_physical,
            POPOVER_EDGE_MARGIN * scale,
            POPOVER_ANCHOR_GAP * scale,
        );
        let _ = LogicalPosition::new(0.0f64, 0.0f64);
        Position::Physical(PhysicalPosition::new(x.round() as i32, y.round() as i32))
    };

    let _ = window.set_position(target_pos);
    Some(target_pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors_below_top_bar_icon_and_clamps_right_edge() {
        // Ubuntu GNOME 1920x1080 with 32px top bar and 70px left dock
        let work_area = RectF {
            x: 70.0,
            y: 32.0,
            width: 1850.0,
            height: 1048.0,
        };
        // Tray icon near top-right corner
        let icon = RectF {
            x: 1840.0,
            y: 4.0,
            width: 24.0,
            height: 24.0,
        };

        let (x, y) = compute_popover_position(
            Some(icon),
            POPOVER_WIDTH,
            420.0,
            work_area,
            POPOVER_EDGE_MARGIN,
            POPOVER_ANCHOR_GAP,
        );

        // Centered would be 1852 - 166 = 1686, clamped to 1920 - 332 - 8 = 1580
        assert_eq!(x, 1580.0);
        // Directly below top bar work_area.y + gap (32 + 6 = 38)
        assert_eq!(y, 38.0);
    }

    #[test]
    fn centers_under_middle_top_bar_icon() {
        let work_area = RectF {
            x: 0.0,
            y: 28.0,
            width: 1920.0,
            height: 1052.0,
        };
        let icon = RectF {
            x: 1000.0,
            y: 2.0,
            width: 24.0,
            height: 24.0,
        };

        let (x, y) = compute_popover_position(
            Some(icon),
            POPOVER_WIDTH,
            300.0,
            work_area,
            POPOVER_EDGE_MARGIN,
            POPOVER_ANCHOR_GAP,
        );

        // Center = 1012, x = 1012 - 166 = 846
        assert_eq!(x, 846.0);
        assert_eq!(y, 34.0);
    }

    #[test]
    fn clamps_left_edge_against_left_dock() {
        let work_area = RectF {
            x: 70.0,
            y: 32.0,
            width: 1850.0,
            height: 1048.0,
        };
        let icon = RectF {
            x: 80.0,
            y: 4.0,
            width: 24.0,
            height: 24.0,
        };

        let (x, y) = compute_popover_position(
            Some(icon),
            POPOVER_WIDTH,
            300.0,
            work_area,
            POPOVER_EDGE_MARGIN,
            POPOVER_ANCHOR_GAP,
        );

        assert_eq!(x, 78.0);
        assert_eq!(y, 38.0);
    }

    #[test]
    fn flips_above_bottom_taskbar_and_stays_pinned_on_resize() {
        // Windows / bottom panel 1920x1080 with 48px bottom taskbar
        let work_area = RectF {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1032.0,
        };
        let icon = RectF {
            x: 1700.0,
            y: 1040.0,
            width: 32.0,
            height: 32.0,
        };

        let (x1, y1) = compute_popover_position(
            Some(icon),
            POPOVER_WIDTH,
            250.0,
            work_area,
            POPOVER_EDGE_MARGIN,
            POPOVER_ANCHOR_GAP,
        );
        assert_eq!(x1, 1550.0);
        // Bottom edge sits at work_area.bottom - gap (1032 - 6 = 1026), so top = 1026 - 250 = 776
        assert_eq!(y1, 776.0);

        // Growing popover to 420px shifts y upward to keep bottom pinned above taskbar
        let (x2, y2) = compute_popover_position(
            Some(icon),
            POPOVER_WIDTH,
            420.0,
            work_area,
            POPOVER_EDGE_MARGIN,
            POPOVER_ANCHOR_GAP,
        );
        assert_eq!(x2, 1550.0);
        assert_eq!(y2, 606.0);
        assert_eq!(y2 + 420.0, y1 + 250.0);
    }

    #[test]
    fn supports_secondary_monitor_with_negative_origin() {
        let work_area = RectF {
            x: -1920.0,
            y: 32.0,
            width: 1920.0,
            height: 1048.0,
        };
        let icon = RectF {
            x: -60.0,
            y: 4.0,
            width: 24.0,
            height: 24.0,
        };

        let (x, y) = compute_popover_position(
            Some(icon),
            POPOVER_WIDTH,
            320.0,
            work_area,
            POPOVER_EDGE_MARGIN,
            POPOVER_ANCHOR_GAP,
        );

        // Right edge is 0.0, clamped to 0 - 332 - 8 = -340
        assert_eq!(x, -340.0);
        assert_eq!(y, 38.0);
    }

    #[test]
    fn falls_back_to_top_right_when_anchor_is_missing() {
        let work_area = RectF {
            x: 0.0,
            y: 32.0,
            width: 1920.0,
            height: 1048.0,
        };
        let (x, y) = compute_popover_position(
            None,
            POPOVER_WIDTH,
            320.0,
            work_area,
            POPOVER_EDGE_MARGIN,
            POPOVER_ANCHOR_GAP,
        );

        assert_eq!(x, 1580.0);
        assert_eq!(y, 40.0);
    }

    #[test]
    fn handles_tiny_work_area_without_panicking() {
        let tiny = RectF {
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 200.0,
        };
        let icon = RectF {
            x: 100.0,
            y: 0.0,
            width: 20.0,
            height: 20.0,
        };
        let (x, y) = compute_popover_position(
            Some(icon),
            POPOVER_WIDTH,
            420.0,
            tiny,
            POPOVER_EDGE_MARGIN,
            POPOVER_ANCHOR_GAP,
        );
        assert_eq!(x, 0.0);
        assert_eq!(y, 0.0);
    }

    #[test]
    fn clamps_popover_height_safely() {
        assert_eq!(clamp_popover_height(100.0), POPOVER_MIN_HEIGHT);
        assert_eq!(clamp_popover_height(160.0), 160.0);
        assert_eq!(clamp_popover_height(340.0), 340.0);
        assert_eq!(clamp_popover_height(560.0), 560.0);
        assert_eq!(clamp_popover_height(999.0), POPOVER_MAX_HEIGHT);
        assert_eq!(clamp_popover_height(f64::NAN), POPOVER_INITIAL_HEIGHT);
        assert_eq!(clamp_popover_height(f64::INFINITY), POPOVER_INITIAL_HEIGHT);
    }

    #[test]
    fn blur_debounce_window_behaves_accurately() {
        let t0 = Instant::now();
        assert!(!is_within_blur_debounce(None, t0, BLUR_DEBOUNCE));
        assert!(is_within_blur_debounce(Some(t0), t0, BLUR_DEBOUNCE));
        assert!(is_within_blur_debounce(
            Some(t0),
            t0 + Duration::from_millis(120),
            BLUR_DEBOUNCE
        ));
        assert!(is_within_blur_debounce(
            Some(t0),
            t0 + Duration::from_millis(249),
            BLUR_DEBOUNCE
        ));
        assert!(!is_within_blur_debounce(
            Some(t0),
            t0 + Duration::from_millis(250),
            BLUR_DEBOUNCE
        ));
        assert!(!is_within_blur_debounce(
            Some(t0),
            t0 + Duration::from_millis(500),
            BLUR_DEBOUNCE
        ));
    }

    #[test]
    fn converts_tauri_rect_anchors_accurately() {
        let expected_logical = RectF {
            x: 100.0,
            y: 20.0,
            width: 24.0,
            height: 24.0,
        };
        let expected_physical = RectF {
            x: 200.0,
            y: 40.0,
            width: 48.0,
            height: 48.0,
        };

        let logical_rect = Rect {
            position: Position::Logical(LogicalPosition::new(100.0, 20.0)),
            size: Size::Logical(LogicalSize::new(24.0, 24.0)),
        };
        let logical_anchor = PopoverAnchor::from_tauri_rect(logical_rect);
        assert_eq!(logical_anchor, PopoverAnchor::Logical(expected_logical));
        assert_eq!(logical_anchor.to_logical(2.0), expected_logical);
        assert_eq!(logical_anchor.to_physical(2.0), expected_physical);

        let physical_rect = Rect {
            position: Position::Physical(PhysicalPosition::new(200, 40)),
            size: Size::Physical(tauri::PhysicalSize::new(48, 48)),
        };
        let physical_anchor = PopoverAnchor::from_tauri_rect(physical_rect);
        assert_eq!(physical_anchor, PopoverAnchor::Physical(expected_physical));
        assert_eq!(physical_anchor.to_logical(2.0), expected_logical);
        assert_eq!(physical_anchor.to_physical(2.0), expected_physical);
    }
}
