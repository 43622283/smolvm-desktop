mod commands;
mod smolvm;
mod tray;
mod types;

use tauri::{RunEvent, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        // Must be registered first: a second launch (desktop icon, start.sh,
        // .deb binary…) hands its argv to the running instance and exits, so
        // we just re-show the window — critical because closing the window
        // only hides it to the tray, and users then re-launch to get it back.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            tray::show_main_window(app);
        }))
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            tray::setup(app.handle())?;
            // Belt and braces: never start with the main window hidden.
            tray::show_main_window(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    let _ = window.hide();
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::machines::list_machines,
            commands::machines::start_machine,
            commands::machines::stop_machine,
            commands::machines::delete_machine,
            commands::machines::inspect_machine,
            commands::machines::create_machine,
            commands::machines::update_machine,
            commands::machines::run_machine,
            commands::exec::exec_start,
            commands::exec::exec_write,
            commands::exec::exec_resize,
            commands::exec::exec_stop,
            commands::supervisor::supervise_start,
            commands::supervisor::supervise_stop,
            commands::supervisor::supervise_status,
            commands::supervisor::list_supervised,
            commands::images::list_machine_images,
            commands::images::prune_machine_images,
            commands::stats::machine_stats,
            commands::stats::system_stats,
            commands::tasks::run_task,
            commands::tasks::stop_task,
            commands::files::list_files,
            commands::files::read_file,
            commands::files::write_file,
            commands::files::upload_file,
            commands::files::download_file,
            commands::logs::machine_data_dir,
            commands::logs::machine_log_snapshot,
            commands::logs::machine_log_follow,
            commands::logs::machine_log_stop,
            commands::system::smolvm_health,
            commands::system::system_info,
            commands::system::set_smolvm_binary,
            commands::system::get_smolvm_binary,
            commands::config::smolvm_config,
            commands::config::get_registries_path,
            commands::config::read_registries,
            commands::config::write_registries,
            commands::pack::list_packs,
            commands::pack::inspect_pack,
            commands::pack::inspect_registry_pack,
            commands::pack::create_pack,
            commands::pack::run_pack,
            commands::pack::push_pack,
            commands::pack::pull_pack,
            commands::pack::prune_packs,
            commands::smolfile::fetch_smolfile_from_url,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|_app_handle, event| {
        // Reap supervised `smolvm machine monitor` children on app exit so
        // we don't leak background processes. SIGINT first (lets smolvm's
        // user_stopped path run), SIGKILL the stragglers.
        if let RunEvent::ExitRequested { .. } | RunEvent::Exit = event {
            commands::supervisor::shutdown_all_blocking();
        }
    });
}
