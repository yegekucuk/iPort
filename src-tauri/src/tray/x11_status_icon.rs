use std::cell::RefCell;
use std::ffi::CString;
use std::ptr;

use gdk_pixbuf::{Colorspace, Pixbuf};
use glib::object::{ObjectExt, ObjectType};
use glib::translate::{FromGlibPtrFull, ToGlibPtr};
use tauri::image::Image;
use tauri::AppHandle;

use super::popover::{self, PopoverAnchor, RectF};

thread_local! {
    /// Keeps the GTK3 `GtkStatusIcon` GObject alive exclusively on the GTK main thread.
    static STATUS_ICON: RefCell<Option<glib::Object>> = const { RefCell::new(None) };
}

/// Returns true when the current Linux session should use X11 `GtkStatusIcon` (which
/// `ubuntu-appindicators` embeds with `dontCreateMenu: true`, giving single left-click
/// activation and exact icon screen geometry). Pure Wayland sessions return `false` so
/// they keep the native `TrayIconBuilder` AppIndicator menu fallback.
pub fn should_use_x11_status_icon(
    xdg_session_type: Option<&str>,
    display: Option<&str>,
) -> bool {
    let session = xdg_session_type
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);

    match session.as_deref() {
        Some("wayland") => false,
        Some("x11") => true,
        _ => display.map(str::trim).is_some_and(|d| !d.is_empty()),
    }
}

pub fn is_x11_session() -> bool {
    let session = std::env::var("XDG_SESSION_TYPE").ok();
    let display = std::env::var("DISPLAY").ok();
    should_use_x11_status_icon(session.as_deref(), display.as_deref())
}

fn image_to_pixbuf(image: &Image<'_>) -> Option<Pixbuf> {
    let width = i32::try_from(image.width()).ok()?;
    let height = i32::try_from(image.height()).ok()?;
    if width <= 0 || height <= 0 {
        return None;
    }
    let rowstride = width.checked_mul(4)?;
    let expected_bytes = usize::try_from(rowstride).ok()?.checked_mul(usize::try_from(height).ok()?)?;
    let rgba = image.rgba();
    if rgba.len() < expected_bytes {
        return None;
    }

    let bytes = glib::Bytes::from(rgba);
    Some(Pixbuf::from_bytes(
        &bytes,
        Colorspace::Rgb,
        true,
        8,
        width,
        height,
        rowstride,
    ))
}

fn read_status_icon_anchor(raw: *mut gtk_sys::GtkStatusIcon) -> Option<PopoverAnchor> {
    if raw.is_null() {
        return None;
    }

    let mut area = gdk_sys::GdkRectangle {
        x: 0,
        y: 0,
        width: 0,
        height: 0,
    };

    let ok = unsafe {
        gtk_sys::gtk_status_icon_get_geometry(raw, ptr::null_mut(), &mut area, ptr::null_mut())
    };

    if ok != 0 && area.width > 0 && area.height > 0 {
        Some(PopoverAnchor::Logical(RectF {
            x: f64::from(area.x),
            y: f64::from(area.y),
            width: f64::from(area.width),
            height: f64::from(area.height),
        }))
    } else {
        None
    }
}

fn to_safe_cstring(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

/// Initializes a GTK3 `GtkStatusIcon` on the GTK main thread, sets its pixbuf/tooltip,
/// connects left-click (`"activate"`) and right-click (`"popup-menu"`) to toggle the
/// custom `tray-popover`, and stores it in main-thread-local storage.
pub fn setup_x11_status_icon(
    app: &AppHandle,
    icon: &Image<'_>,
    tooltip: &str,
) -> Result<(), String> {
    if unsafe { gdk_sys::gdk_display_get_default() }.is_null() {
        return Err("No active GDK display available for GtkStatusIcon.".to_string());
    }

    let pixbuf =
        image_to_pixbuf(icon).ok_or_else(|| "Failed to decode tray icon into GdkPixbuf.".to_string())?;

    let raw = unsafe { gtk_sys::gtk_status_icon_new_from_pixbuf(pixbuf.to_glib_none().0) };
    if raw.is_null() {
        return Err("gtk_status_icon_new_from_pixbuf returned null.".to_string());
    }

    // `GtkStatusIcon` inherits directly from `GObject` (not `GInitiallyUnowned`),
    // so `from_glib_full` takes ownership of the newly created full reference.
    let status_icon = unsafe { glib::Object::from_glib_full(raw.cast()) };

    let title = to_safe_cstring("iPort");
    let name = to_safe_cstring("iport-tray");
    let c_tooltip = to_safe_cstring(tooltip);
    unsafe {
        gtk_sys::gtk_status_icon_set_title(raw, title.as_ptr());
        gtk_sys::gtk_status_icon_set_name(raw, name.as_ptr());
        gtk_sys::gtk_status_icon_set_tooltip_text(raw, c_tooltip.as_ptr());
        gtk_sys::gtk_status_icon_set_visible(raw, 1);
    }

    let weak_activate = status_icon.downgrade();
    let app_activate = app.clone();
    status_icon.connect_local("activate", false, move |_| {
        if let Some(icon_obj) = weak_activate.upgrade() {
            let icon_ptr = icon_obj.as_ptr().cast::<gtk_sys::GtkStatusIcon>();
            let anchor = read_status_icon_anchor(icon_ptr);
            popover::toggle_popover(&app_activate, anchor);
        }
        None
    });

    let weak_popup = status_icon.downgrade();
    let app_popup = app.clone();
    status_icon.connect_local("popup-menu", false, move |_| {
        if let Some(icon_obj) = weak_popup.upgrade() {
            let icon_ptr = icon_obj.as_ptr().cast::<gtk_sys::GtkStatusIcon>();
            let anchor = read_status_icon_anchor(icon_ptr);
            popover::toggle_popover(&app_popup, anchor);
        }
        None
    });

    STATUS_ICON.with(|slot| {
        *slot.borrow_mut() = Some(status_icon);
    });

    Ok(())
}

/// Updates the `GtkStatusIcon` pixbuf. Must be called on the GTK main thread.
pub fn update_icon_on_main_thread(icon: &Image<'_>) {
    let Some(pixbuf) = image_to_pixbuf(icon) else {
        return;
    };

    STATUS_ICON.with(|slot| {
        if let Some(status_icon) = slot.borrow().as_ref() {
            let raw = status_icon.as_ptr().cast::<gtk_sys::GtkStatusIcon>();
            unsafe {
                gtk_sys::gtk_status_icon_set_from_pixbuf(raw, pixbuf.to_glib_none().0);
            }
        }
    });
}

/// Updates the `GtkStatusIcon` tooltip text. Must be called on the GTK main thread.
pub fn update_tooltip_on_main_thread(tooltip: &str) {
    let c_tooltip = to_safe_cstring(tooltip);

    STATUS_ICON.with(|slot| {
        if let Some(status_icon) = slot.borrow().as_ref() {
            let raw = status_icon.as_ptr().cast::<gtk_sys::GtkStatusIcon>();
            unsafe {
                gtk_sys::gtk_status_icon_set_tooltip_text(raw, c_tooltip.as_ptr());
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_x11_vs_wayland_sessions_accurately() {
        assert!(should_use_x11_status_icon(Some("x11"), Some(":0")));
        assert!(should_use_x11_status_icon(Some("X11"), None));
        assert!(should_use_x11_status_icon(None, Some(":0")));
        assert!(should_use_x11_status_icon(Some(""), Some(":1")));

        // Pure Wayland must fall back to native AppIndicator menu even when XWayland sets DISPLAY
        assert!(!should_use_x11_status_icon(Some("wayland"), Some(":0")));
        assert!(!should_use_x11_status_icon(Some("Wayland"), None));

        // Headless / unset display with no X11 session type
        assert!(!should_use_x11_status_icon(None, None));
        assert!(!should_use_x11_status_icon(Some(""), Some("")));
    }
}
