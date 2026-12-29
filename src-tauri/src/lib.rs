pub mod alerts;
pub mod analisis;
pub mod backup;
pub mod captcha_ocr;
pub mod catalogo;
pub mod commands;
pub mod cpc;
pub mod explorador;
pub mod firma;
pub mod pac;
pub mod sercop;
pub mod soce;
pub mod store;

use commands::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // Instancia única (solo escritorio; en Android no aplica y la
    // dependencia ni se compila para ese target): una segunda apertura
    // solo enfoca la ventana existente (evita procesos duplicados
    // peleando por la misma BD).
    #[cfg(not(target_os = "android"))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
        if let Some(ventana) = app.get_webview_window("main") {
            let _ = ventana.show();
            let _ = ventana.unminimize();
            let _ = ventana.set_focus();
        }
    }));
    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Modelo OCR del CAPTCHA del catálogo: en escritorio se lee de
            // los recursos en disco; en Android los recursos viven dentro
            // del APK y se leen con el resolvedor de assets (sin modelo
            // queda el modo manual del CAPTCHA).
            if let Ok(dir) = app.path().resource_dir() {
                let dir = dir.join("ocr");
                if dir.join("common.onnx").is_file() {
                    crate::captcha_ocr::configurar_dir_modelo(dir);
                } else {
                    let resolver = app.asset_resolver();
                    if let (Some(onnx), Some(charset)) = (
                        resolver.get("ocr/common.onnx".to_string()),
                        resolver.get("ocr/charset_beta.json".to_string()),
                    ) {
                        crate::captcha_ocr::configurar_modelo_en_memoria(
                            onnx.bytes,
                            charset.bytes,
                        );
                    }
                }
            }
            // La ruta de la BD se construye internamente: app_data_dir del SO
            // + nombre constante (ver commands::ruta_bd). Jamás proviene del
            // frontend ni de entrada remota.
            let dir = app.path().app_data_dir()?;
            // Importación pendiente (Task 9): se aplica ANTES de abrir la
            // BD — jamás bajo un AppState vivo (locks de archivo en
            // Windows). Un marcador corrupto se pone en cuarentena y el
            // arranque continúa con la información actual: una mala
            // importación nunca impide abrir la app.
            match backup::aplicar_pendiente(&dir) {
                backup::ApplyResult::Aplicado => {
                    eprintln!("[compraspublicasec] Importación pendiente aplicada al arrancar.");
                }
                backup::ApplyResult::Error(mensaje) => {
                    eprintln!(
                        "[compraspublicasec] Importación pendiente omitida: {mensaje} Se conserva la información actual."
                    );
                    let nanos = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or(0);
                    let cuarentena =
                        dir.join(format!("pending-import.json.failed-{nanos}"));
                    let _ = std::fs::rename(dir.join("pending-import.json"), &cuarentena);
                }
                backup::ApplyResult::Ninguno => {}
            }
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
            commands::documentos_proceso,
            commands::preguntas_respuestas,
            commands::buscar_necesidades_soce,
            commands::buscar_infimas_soce,
            commands::buscar_pac_ejecutado_por_ente,
            commands::url_soce_directa,
            commands::productos_soce,
            commands::ficha_soce,
            commands::previsualizar_documento,
            commands::analizar_documento_remoto,
            commands::probar_ia_remota,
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
            commands::list_favorites,
            commands::toggle_favorite,
            commands::attach_file,
            commands::list_attachments,
            commands::open_attachment,
            commands::delete_attachment,
            commands::agregar_documentos_analisis,
            commands::listar_documentos_analisis,
            commands::eliminar_documento_analisis,
            commands::ver_texto_documento,
            commands::verificar_integridad,
            commands::firmar_documento_p12,
            commands::verificar_firma_p12,
            commands::guardar_texto_archivo,
            commands::consultar_proveedor_sri,
            commands::generar_perfil_integridad,
            commands::desempaquetar_ushay,
            commands::desempaquetar_ushay_rutas,
            commands::checklist_ushay,
            commands::iniciar_captcha_catalogo,
            commands::buscar_ordenes_catalogo,
            commands::buscar_ordenes_catalogo_auto,
            commands::buscar_entidades_ce,
            commands::buscar_ordenes_catalogo_complementarias,
            commands::detalle_orden_catalogo,
            commands::explorar_archivo,
            commands::extraer_entrada_archivo,
            commands::documentos_necesidad,
            commands::guardar_documento_soce,
            commands::agregar_documentos_legales,
            commands::listar_documentos_legales,
            commands::eliminar_documento_legal,
            commands::ver_texto_documento_legal,
            commands::detectar_ia,
            commands::analizar_documento,
            commands::analizar_pliego,
            commands::cotejar_documentos,
            commands::export_backup,
            commands::import_backup,
            commands::get_info_local,
            commands::reiniciar_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
