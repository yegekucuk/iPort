pub mod actions;
pub mod classifier;
pub mod commands;
pub mod enrichers;
pub mod models;
pub mod monitor;
pub mod scanner;
pub mod tray;

use tauri::{Manager, RunEvent, WindowEvent};

use crate::monitor::{start_polling, AppState};
use crate::tray::{acquire_single_instance, SingleInstance, SingleInstanceGuard};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let single_instance = match acquire_single_instance() {
        SingleInstance::Primary(guard) => guard,
        SingleInstance::SecondaryNotified => return,
    };

    let app_state = AppState::new();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(app_state)
        .setup(move |app| {
            let handle = app.handle().clone();
            single_instance.start_listener(handle.clone());
            app.manage(single_instance);

            tray::setup_tray(&handle)?;

            let state = app.state::<AppState>().inner().clone();
            start_polling(handle, state);
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_port_snapshot,
            commands::refresh_ports,
            commands::get_system_theme,
            commands::stop_process,
            commands::kill_process,
            commands::open_in_browser,
            commands::reveal_in_folder,
        ])
        .build(tauri::generate_context!())
        .expect("error while building iPort application");

    app.run(|app_handle, event| match event {
        #[cfg(target_os = "macos")]
        RunEvent::Reopen {
            has_visible_windows,
            ..
        } => {
            if !has_visible_windows {
                tray::show_main_window(app_handle);
            }
        }
        RunEvent::Exit => {
            if let Some(guard) = app_handle.try_state::<SingleInstanceGuard>() {
                guard.cleanup();
            }
        }
        _ => {}
    });
}
