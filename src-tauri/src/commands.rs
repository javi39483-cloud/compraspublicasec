//! Comandos Tauri expuestos al frontend.
//!
//! Seguridad (handoffs del plan):
//! - La ruta de la BD se construye internamente desde `app_data_dir` del SO
//!   con el nombre constante `licitaec.sqlite3` (ver [`ruta_bd`]); jamás
//!   desde entrada del frontend o remota.
//! - Todos los errores del backend se mapean a mensajes genéricos en
//!   español POR VARIANTE ([`error_sercop_para_frontend`],
//!   [`error_store_para_frontend`]); nunca se reenvía el `Display` de errores
//!   de red/caché/SQLite, que puede contener URLs con términos buscados por
//!   el usuario o rutas de la BD local.
//! - El `Store` vive en un `Mutex` dentro de [`AppState`] y el
//!   `SercopClient` se construye UNA vez en el setup compartiendo el mismo
//!   `Arc<Mutex<Store>>`; el lock del store solo se mantiene durante la
//!   llamada síncrona, nunca a través de un `.await` al SERCOP.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::alerts::{
    ConfigRevision, OutcomeRevision, SETTING_INTERVALO, SETTING_MAX_PAGINAS, SETTING_ULTIMA,
};
use crate::sercop::{ErrorSercop, RecordOutcome, SearchOutcome, SearchParams, SercopClient};
use crate::store::{Alert, PipelineCard, Store, StoreError};

/// Nombre constante del archivo de BD local (nunca viene del frontend).
const NOMBRE_BD: &str = "licitaec.sqlite3";

/// Estado compartido de la app: store SQLite serializado por un mutex y el
/// cliente SERCOP construido una sola vez sobre ese mismo store.
pub struct AppState {
    pub store: Arc<Mutex<Store>>,
    pub client: Arc<SercopClient>,
}

impl AppState {
    /// Abre el store en `ruta_bd` y construye el cliente SERCOP compartiendo
    /// el mismo `Arc<Mutex<Store>>`. Los errores se mapean a
    /// [`CommandError`] genérico (sin detalles sensibles).
    pub fn desde_ruta_bd(ruta_bd: &Path) -> Result<Self, CommandError> {
        let store = Store::open_en(ruta_bd).map_err(error_store_para_frontend)?;
        let store = Arc::new(Mutex::new(store));
        let client = SercopClient::new(Arc::clone(&store)).map_err(error_sercop_para_frontend)?;
        Ok(AppState {
            store,
            client: Arc::new(client),
        })
    }
}

/// Ruta de la BD: `app_data` (del SO) + nombre constante `licitaec.sqlite3`.
/// Pura y testeable; nunca acepta rutas del frontend.
pub fn ruta_bd(app_data: &Path) -> PathBuf {
    app_data.join(NOMBRE_BD)
}

/// Error serializable hacia el frontend: código estable + mensaje genérico
/// en español. Nunca lleva detalles internos (URLs, rutas, textos crudos).
#[derive(Debug, Serialize)]
pub struct CommandError {
    pub codigo: String,
    pub mensaje: String,
}

impl CommandError {
    fn nuevo(codigo: &str, mensaje: &str) -> Self {
        CommandError {
            codigo: codigo.to_string(),
            mensaje: mensaje.to_string(),
        }
    }
}

/// Mapea un error del cliente SERCOP a un [`CommandError`] genérico POR
/// VARIANTE. Jamás se incluye el texto de `Network`/`Parse`/`Cliente`/
/// `Cache` (pueden contener URLs con términos de búsqueda o rutas locales).
/// El único dato variable incluido es el código HTTP numérico (`u16`),
/// que es seguro.
pub fn error_sercop_para_frontend(e: ErrorSercop) -> CommandError {
    match e {
        ErrorSercop::RateLimited => CommandError::nuevo(
            "RATE_LIMIT",
            "Demasiadas solicitudes al SERCOP. Espera unos minutos e inténtalo de nuevo.",
        ),
        ErrorSercop::HttpStatus(404) => {
            CommandError::nuevo("NOT_FOUND", "No se encontró ese proceso en el SERCOP.")
        }
        ErrorSercop::HttpStatus(n) => CommandError::nuevo(
            "HTTP_ERROR",
            &format!("El SERCOP respondió con un error (HTTP {n}). Inténtalo más tarde."),
        ),
        ErrorSercop::Network(_) => CommandError::nuevo(
            "OFFLINE",
            "Sin conexión con el SERCOP. Revisa tu conexión e inténtalo de nuevo.",
        ),
        ErrorSercop::TooLarge => CommandError::nuevo(
            "TOO_LARGE",
            "La respuesta del SERCOP es demasiado grande para mostrarla.",
        ),
        ErrorSercop::Parse(_) => CommandError::nuevo(
            "INVALID_RESPONSE",
            "No se pudo leer la respuesta del SERCOP.",
        ),
        ErrorSercop::Cliente(_) => CommandError::nuevo(
            "CLIENT_ERROR",
            "No se pudo iniciar la conexión con el SERCOP.",
        ),
        ErrorSercop::Cache(_) => {
            CommandError::nuevo("LOCAL_ERROR", "Error al guardar o leer los datos locales.")
        }
    }
}

/// Mapea un error de la capa de persistencia a un [`CommandError`] genérico
/// POR VARIANTE, sin hacer eco del texto del usuario (columna o id).
pub fn error_store_para_frontend(e: StoreError) -> CommandError {
    match e {
        StoreError::ColumnaInvalida(_) => CommandError::nuevo(
            "INVALID_COLUMN",
            "Columna no válida. Usa: interesado, preparando, enviada, ganado, perdido.",
        ),
        StoreError::NoEncontrada(_) => {
            CommandError::nuevo("NOT_FOUND", "No se encontró el elemento.")
        }
        StoreError::Sqlite(_) => {
            CommandError::nuevo("LOCAL_ERROR", "Error al guardar o leer los datos locales.")
        }
    }
}

/// Valida un código CPC: tras `trim`, debe tener 5 o 9 dígitos ASCII.
/// Devuelve el valor limpio (con trim); si no, `INVALID_CPC`.
pub fn validar_cpc(cpc: &str) -> Result<String, CommandError> {
    let limpio = cpc.trim();
    let valido =
        (limpio.len() == 5 || limpio.len() == 9) && limpio.bytes().all(|b| b.is_ascii_digit());
    if valido {
        Ok(limpio.to_string())
    } else {
        Err(CommandError::nuevo(
            "INVALID_CPC",
            "El código CPC debe tener 5 o 9 dígitos numéricos.",
        ))
    }
}

/// Ejecuta `f` con el store bloqueado (recuperando el mutex si un hilo
/// previo se envenenó) y mapea el error al formato del frontend. El lock
/// solo dura la llamada síncrona a `f`.
fn con_store<T>(
    state: &AppState,
    f: impl FnOnce(&Store) -> Result<T, StoreError>,
) -> Result<T, CommandError> {
    let store = state.store.lock().unwrap_or_else(|e| e.into_inner());
    f(&store).map_err(error_store_para_frontend)
}

// ---------------------------------------------------------------------------
// Comandos SERCOP (async: la llamada de red ocurre fuera del lock del store)
// ---------------------------------------------------------------------------

/// Busca procesos en el SERCOP (con caché SQLite vía `SercopClient`).
#[tauri::command]
pub async fn search_processes(
    state: State<'_, AppState>,
    params: SearchParams,
) -> Result<SearchOutcome, CommandError> {
    state
        .client
        .search(&params)
        .await
        .map_err(error_sercop_para_frontend)
}

/// Obtiene el detalle de un proceso por OCID.
#[tauri::command]
pub async fn get_process(
    state: State<'_, AppState>,
    ocid: String,
) -> Result<RecordOutcome, CommandError> {
    state
        .client
        .record(&ocid)
        .await
        .map_err(error_sercop_para_frontend)
}

// ---------------------------------------------------------------------------
// Comandos CPC del usuario
// ---------------------------------------------------------------------------

/// Lista los códigos CPC que sigue el usuario.
#[tauri::command]
pub fn list_cpcs(state: State<'_, AppState>) -> Result<Vec<String>, CommandError> {
    con_store(&state, |s| s.list_cpcs())
}

/// Agrega un CPC del usuario (se valida y se guarda el valor limpio).
#[tauri::command]
pub fn add_cpc(state: State<'_, AppState>, cpc: String) -> Result<(), CommandError> {
    let limpio = validar_cpc(&cpc)?;
    con_store(&state, |s| s.add_cpc(&limpio))
}

/// Quita un CPC del usuario.
#[tauri::command]
pub fn remove_cpc(state: State<'_, AppState>, cpc: String) -> Result<(), CommandError> {
    con_store(&state, |s| s.remove_cpc(&cpc))
}

// ---------------------------------------------------------------------------
// Comandos de alertas
// ---------------------------------------------------------------------------

/// Lista las alertas (más recientes primero, según el store).
#[tauri::command]
pub fn list_alerts(state: State<'_, AppState>) -> Result<Vec<Alert>, CommandError> {
    con_store(&state, |s| s.list_alerts())
}

/// Marca una alerta como leída.
#[tauri::command]
pub fn mark_alert_read(state: State<'_, AppState>, id: i64) -> Result<(), CommandError> {
    con_store(&state, |s| s.mark_alert_read(id))
}

/// Marca todas las alertas como leídas.
#[tauri::command]
pub fn mark_all_alerts_read(state: State<'_, AppState>) -> Result<(), CommandError> {
    con_store(&state, |s| s.mark_all_alerts_read())
}

// ---------------------------------------------------------------------------
// Revisión de novedades por CPC (Task 7)
// ---------------------------------------------------------------------------

/// Ajustes de la revisión automática/manual de novedades.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CpcSettings {
    pub max_paginas: u32,
    pub intervalo_minutos: u32,
    pub ultima_revision: Option<String>,
}

/// Parsea un setting numérico de forma tolerante: ausencia o texto no
/// numérico → `None` (luego `acotar_config` aplica el defecto).
fn parse_u32_leniente(valor: Option<String>) -> Option<u32> {
    valor.and_then(|v| v.trim().parse::<u32>().ok())
}

/// Lee los tres settings de revisión con UN lock breve (nunca sobre await)
/// y los acota a los rangos válidos.
fn settings_actuales(state: &AppState) -> Result<CpcSettings, CommandError> {
    let (max_crudo, intervalo_crudo, ultima) = con_store(state, |s| {
        Ok((
            s.get_setting(SETTING_MAX_PAGINAS)?,
            s.get_setting(SETTING_INTERVALO)?,
            s.get_setting(SETTING_ULTIMA)?,
        ))
    })?;
    let cfg = crate::alerts::acotar_config(
        parse_u32_leniente(max_crudo),
        parse_u32_leniente(intervalo_crudo),
    );
    Ok(CpcSettings {
        max_paginas: cfg.max_paginas,
        intervalo_minutos: cfg.intervalo_minutos,
        ultima_revision: ultima,
    })
}

/// Revisa el SERCOP en busca de novedades que calcen con los CPC del
/// usuario. Los fallos del SERCOP NO son `Err`: vuelven como
/// `Ok(OutcomeRevision { detenido_por: Some(..) })` parcial (ver
/// `alerts::revisar_novedades`); solo un fallo local de store es `Err`.
#[tauri::command]
pub async fn check_alerts(state: State<'_, AppState>) -> Result<OutcomeRevision, CommandError> {
    // Settings leídos con lock breve ANTES del await de red.
    let actuales = settings_actuales(&state)?;
    let cfg = ConfigRevision {
        max_paginas: actuales.max_paginas,
        intervalo_minutos: actuales.intervalo_minutos,
    };
    crate::alerts::revisar_novedades(&state.client, &state.store, &cfg, chrono::Utc::now())
        .await
        .map_err(error_store_para_frontend)
}

/// Devuelve los ajustes de revisión vigentes (acotados) y la marca de la
/// última revisión tal cual está guardada (`None` si nunca se revisó).
#[tauri::command]
pub fn get_cpc_settings(state: State<'_, AppState>) -> Result<CpcSettings, CommandError> {
    settings_actuales(&state)
}

/// Actualiza los ajustes de revisión: `Some` reemplaza, `None` conserva el
/// valor vigente. Persiste ambos valores ya acotados y devuelve el estado
/// resultante.
#[tauri::command]
pub fn set_cpc_settings(
    state: State<'_, AppState>,
    max_paginas: Option<u32>,
    intervalo_minutos: Option<u32>,
) -> Result<CpcSettings, CommandError> {
    let actuales = settings_actuales(&state)?;
    let cfg = crate::alerts::acotar_config(
        Some(max_paginas.unwrap_or(actuales.max_paginas)),
        Some(intervalo_minutos.unwrap_or(actuales.intervalo_minutos)),
    );
    con_store(&state, |s| {
        s.set_setting(SETTING_MAX_PAGINAS, &cfg.max_paginas.to_string())?;
        s.set_setting(SETTING_INTERVALO, &cfg.intervalo_minutos.to_string())
    })?;
    settings_actuales(&state)
}

// ---------------------------------------------------------------------------
// Comandos del pipeline (tarjetas kanban)
// ---------------------------------------------------------------------------

/// Crea una tarjeta del pipeline y devuelve la fila persistida.
#[tauri::command]
pub fn create_card(
    state: State<'_, AppState>,
    ocid: String,
    titulo: String,
    monto_usd: Option<f64>,
    columna: String,
    notas: String,
    responsable: String,
) -> Result<PipelineCard, CommandError> {
    con_store(&state, |s| {
        s.create_card(&ocid, &titulo, monto_usd, &columna, &notas, &responsable)
    })
}

/// Actualiza una tarjeta del pipeline y devuelve la fila actualizada.
#[tauri::command]
pub fn update_card(
    state: State<'_, AppState>,
    id: i64,
    titulo: String,
    monto_usd: Option<f64>,
    columna: String,
    notas: String,
    responsable: String,
) -> Result<PipelineCard, CommandError> {
    con_store(&state, |s| {
        s.update_card(id, &titulo, monto_usd, &columna, &notas, &responsable)
    })
}

/// Mueve una tarjeta a otra columna y devuelve la fila actualizada.
#[tauri::command]
pub fn move_card(
    state: State<'_, AppState>,
    id: i64,
    columna: String,
) -> Result<PipelineCard, CommandError> {
    con_store(&state, |s| s.move_card(id, &columna))
}

/// Lista las tarjetas del pipeline (orden del store).
#[tauri::command]
pub fn list_cards(state: State<'_, AppState>) -> Result<Vec<PipelineCard>, CommandError> {
    con_store(&state, |s| s.list_cards())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::StoreError;

    #[test]
    fn mapeo_sercop_todas_las_variantes() {
        let casos: Vec<(ErrorSercop, &str)> = vec![
            (ErrorSercop::RateLimited, "RATE_LIMIT"),
            (ErrorSercop::HttpStatus(404), "NOT_FOUND"),
            (ErrorSercop::HttpStatus(500), "HTTP_ERROR"),
            (
                ErrorSercop::Network("fallo con termino-distintivo".to_string()),
                "OFFLINE",
            ),
            (ErrorSercop::TooLarge, "TOO_LARGE"),
            (
                ErrorSercop::Parse("detalle-secreto".to_string()),
                "INVALID_RESPONSE",
            ),
            (
                ErrorSercop::Cliente("detalle-secreto".to_string()),
                "CLIENT_ERROR",
            ),
            (
                ErrorSercop::Cache(StoreError::ColumnaInvalida("x".to_string())),
                "LOCAL_ERROR",
            ),
        ];
        for (entrada, esperado) in casos {
            let mapped = error_sercop_para_frontend(entrada);
            assert_eq!(mapped.codigo, esperado);
            assert!(!mapped.mensaje.contains("termino-distintivo"));
            assert!(!mapped.mensaje.contains("detalle-secreto"));
        }
        // HTTP_ERROR incluye el código numérico (seguro).
        let e = error_sercop_para_frontend(ErrorSercop::HttpStatus(503));
        assert_eq!(e.codigo, "HTTP_ERROR");
        assert!(e.mensaje.contains("503"));
    }

    #[test]
    fn mapeo_store_sin_ecos() {
        let e = error_store_para_frontend(StoreError::ColumnaInvalida("col-secret".to_string()));
        assert_eq!(e.codigo, "INVALID_COLUMN");
        assert!(!e.mensaje.contains("col-secret"));

        let e = error_store_para_frontend(StoreError::NoEncontrada("que-secreto".to_string()));
        assert_eq!(e.codigo, "NOT_FOUND");
        assert!(!e.mensaje.contains("que-secreto"));
    }

    #[test]
    fn validar_cpc_validos_e_invalidos() {
        assert_eq!(validar_cpc("12345").unwrap(), "12345");
        assert_eq!(validar_cpc("123456789").unwrap(), "123456789");
        assert_eq!(validar_cpc(" 12345 ").unwrap(), "12345");
        assert_eq!(validar_cpc("\t123456789\n").unwrap(), "123456789");

        for malo in [
            "",
            "   ",
            "1234",
            "123456",
            "12345678",
            "1234567890",
            "1234a",
            "abcde",
            "12 345",
        ] {
            let err = validar_cpc(malo).unwrap_err();
            assert_eq!(err.codigo, "INVALID_CPC", "entrada: {malo:?}");
        }
    }

    #[test]
    fn ruta_bd_usa_nombre_constante() {
        let p = ruta_bd(Path::new("datos-app"));
        assert_eq!(p, Path::new("datos-app").join("licitaec.sqlite3"));
        assert_eq!(p.file_name().unwrap().to_str().unwrap(), "licitaec.sqlite3");
    }
}
