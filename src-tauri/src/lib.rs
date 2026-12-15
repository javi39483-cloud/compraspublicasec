pub mod alerts;
pub mod commands;
pub mod cpc;
pub mod sercop;
pub mod store;

use commands::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // La ruta de la BD se construye internamente: app_data_dir del SO
            // + nombre constante (ver commands::ruta_bd). Jamás proviene del
            // frontend ni de entrada remota.
            let dir = app.path().app_data_dir()?;
            let state = match AppState::desde_ruta_bd(&commands::ruta_bd(&dir)) {
                Ok(s) => s,
                Err(e) => {
                    return Err(Box::<dyn std::error::Error + Send + Sync>::from(e.mensaje));
                }
            };
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::search_processes,
            commands::get_process,
            commands::list_cpcs,
            commands::add_cpc,
            commands::remove_cpc,
            commands::list_alerts,
            commands::mark_alert_read,
            commands::mark_all_alerts_read,
            commands::check_alerts,
            commands::get_cpc_settings,
            commands::set_cpc_settings,
            commands::create_card,
            commands::update_card,
            commands::move_card,
            commands::list_cards,
            commands::attach_file,
            commands::list_attachments,
            commands::open_attachment,
            commands::delete_attachment
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
