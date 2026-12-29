//! Comandos Tauri expuestos al frontend.
//!
//! Seguridad (handoffs del plan):
//! - La ruta de la BD se construye internamente desde `app_data_dir` del SO
//!   con el nombre constante `compraspublicasec.sqlite3` (ver [`ruta_bd`]); jamás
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

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::State;
use tauri_plugin_opener::OpenerExt;

use crate::alerts::{
    ConfigRevision, OutcomeRevision, SETTING_INTERVALO, SETTING_MAX_PAGINAS, SETTING_ULTIMA,
};
use crate::analisis::{
    AnalisisIA, DestinoAnalisis, DocEntrada, DocumentoCotejo, IaRemotaConfig, InfoIA,
};
use crate::sercop::{ErrorSercop, RecordOutcome, SearchOutcome, SearchParams, SercopClient};
use crate::pac::{BusquedaPacEjecutado, PacEjecutadoRespuesta};
use crate::soce::{
    BusquedaInfimaSoce, BusquedaNecesidadSoce, DocumentoSorce, FichaSoce, InfimaSoce,
    NecesidadSoce, PreguntaRespuesta, ProductoSoce, VistaPrevia,
};
use crate::store::{Alert, Attachment, Favorite, NuevoFavorite, PipelineCard, Store, StoreError};

/// Nombre constante del archivo de BD local (nunca viene del frontend).
const NOMBRE_BD: &str = "compraspublicasec.sqlite3";

/// Estado compartido de la app: store SQLite serializado por un mutex y el
/// cliente SERCOP construido una sola vez sobre ese mismo store.
pub struct AppState {
    pub store: Arc<Mutex<Store>>,
    pub client: Arc<SercopClient>,
    /// Directorio de datos de la app (padre de la BD): raíz de
    /// `attachments/` para los archivos adjuntos del pipeline.
    pub app_data: PathBuf,
}

impl AppState {
    /// Abre el store en `ruta_bd` y construye el cliente SERCOP compartiendo
    /// el mismo `Arc<Mutex<Store>>`. Los errores se mapean a
    /// [`CommandError`] genérico (sin detalles sensibles).
    pub fn desde_ruta_bd(ruta_bd: &Path) -> Result<Self, CommandError> {
        // app_data = padre de la BD; si no hay padre utilizable (p. ej. la
        // ruta es solo el nombre del archivo), se usa "." (directorio
        // actual). En la app real la ruta siempre lleva el app_data del SO.
        let app_data = ruta_bd
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let store = Store::open_en(ruta_bd).map_err(error_store_para_frontend)?;
        let store = Arc::new(Mutex::new(store));
        let client = SercopClient::new(Arc::clone(&store)).map_err(error_sercop_para_frontend)?;
        Ok(AppState {
            store,
            client: Arc::new(client),
            app_data,
        })
    }
}

/// Ruta de la BD: `app_data` (del SO) + nombre constante `compraspublicasec.sqlite3`.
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

/// Tamaño máximo de un archivo adjunto: 25 MiB.
const MAX_ADJUNTO_BYTES: u64 = 25 * 1024 * 1024;

/// Valida un monto opcional: `None` → `None`; finito y >= 0 → `Some`;
/// cualquier otro valor (negativo, NaN, infinito) → `INVALID_AMOUNT`.
pub fn validar_monto(monto: Option<f64>) -> Result<Option<f64>, CommandError> {
    match monto {
        None => Ok(None),
        Some(m) if m.is_finite() && m >= 0.0 => Ok(Some(m)),
        Some(_) => Err(CommandError::nuevo(
            "INVALID_AMOUNT",
            "El monto debe ser un número mayor o igual a 0.",
        )),
    }
}

/// ¿Ya existe una tarjeta con este OCID exacto? Lo usa `create_card` como
/// guarda de duplicados ANTES de insertar (update_card no cambia el OCID).
pub fn contiene_ocid(cards: &[PipelineCard], ocid: &str) -> bool {
    cards.iter().any(|c| c.ocid == ocid)
}

/// Nombre de archivo seguro para guardar en disco: solo el componente
/// final (sin directorios, con `/` o `\`), caracteres fuera de
/// `[A-Za-z0-9._-]` reemplazados por `_`, sin puntos iniciales, máximo
/// 100 caracteres (conservando la extensión si cabe). Vacío, `.` o `..`
/// → `"archivo"`.
pub fn nombre_saneado(nombre_original: &str) -> String {
    let base = nombre_original
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default();
    let saneado: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let sin_puntos = saneado.trim_start_matches('.');
    let recortado: String = if sin_puntos.chars().count() > 100 {
        match sin_puntos.rfind('.') {
            Some(pos) => {
                let (stem, ext) = sin_puntos.split_at(pos);
                let len_ext = ext.chars().count();
                if len_ext > 1 && len_ext < 20 {
                    let stem_corto: String = stem.chars().take(100 - len_ext).collect();
                    format!("{stem_corto}{ext}")
                } else {
                    sin_puntos.chars().take(100).collect()
                }
            }
            None => sin_puntos.chars().take(100).collect(),
        }
    } else {
        sin_puntos.to_string()
    };
    let limpio = recortado.trim_start_matches('.');
    if limpio.is_empty() || limpio == "." || limpio == ".." {
        "archivo".to_string()
    } else {
        limpio.to_string()
    }
}

/// Ruta relativa (estilo POSIX, con `/`) que se guarda en la BD:
/// `attachments/<card_id>/<timestamp_hex>-<nombre_saneado>`.
pub fn ruta_relativa_adjunto(card_id: i64, nombre_saneado: &str, timestamp_nanos: u128) -> String {
    format!("attachments/{card_id}/{timestamp_nanos:x}-{nombre_saneado}")
}

/// Error genérico de ruta de adjunto (sin eco de la ruta recibida).
fn error_ruta_adjunto() -> CommandError {
    CommandError::nuevo(
        "INVALID_ATTACHMENT",
        "La ruta del archivo guardado no es válida.",
    )
}

/// Valida una ruta RELATIVA de adjunto y la devuelve como `PathBuf` con
/// separadores normales. Rechaza: vacía, absoluta (raíz, prefijo o
/// `X:`), y cualquier componente `..`/`/` raíz/prefijo.
pub fn validar_ruta_relativa(ruta: &str) -> Result<PathBuf, CommandError> {
    if ruta.trim().is_empty() {
        return Err(error_ruta_adjunto());
    }
    let bytes = ruta.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return Err(error_ruta_adjunto());
    }
    let path = Path::new(ruta);
    if path.is_absolute() {
        return Err(error_ruta_adjunto());
    }
    let mut salida = PathBuf::new();
    let mut normales = 0usize;
    for comp in path.components() {
        match comp {
            Component::Normal(os) => {
                salida.push(os);
                normales += 1;
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(error_ruta_adjunto());
            }
        }
    }
    if normales == 0 {
        return Err(error_ruta_adjunto());
    }
    Ok(salida)
}

/// Error genérico de archivo no legible (sin eco de rutas del usuario).
fn error_archivo_invalido() -> CommandError {
    CommandError::nuevo("INVALID_FILE", "No se pudo leer el archivo seleccionado.")
}

/// Error genérico de tipo de archivo no permitido (sin eco de ruta ni
/// extensión recibidas). La allowlist es la segunda barrera tras el
/// filtro del selector: un invoke directo no puede adjuntar ejecutables.
fn error_tipo_no_permitido() -> CommandError {
    CommandError::nuevo(
        "INVALID_FILE_TYPE",
        "Tipo de archivo no permitido. Usa PDF, Word, Excel, imágenes o texto.",
    )
}

/// Error genérico de tamaño excedido (25 MiB).
fn error_muy_grande() -> CommandError {
    CommandError::nuevo("TOO_LARGE_FILE", "El archivo supera el máximo de 25 MB.")
}

/// Extensiones adjuntables permitidas (minúsculas, sin punto).
const EXTENSIONES_PERMITIDAS: [&str; 9] = [
    "pdf", "doc", "docx", "xls", "xlsx", "png", "jpg", "jpeg", "txt",
];

/// ¿La extensión de `ruta` está en la allowlist? Sin extensión u otra
/// → false. Comparación sin distinción de mayúsculas.
pub fn extension_permitida(ruta: &Path) -> bool {
    let Some(ext) = ruta.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    EXTENSIONES_PERMITIDAS
        .iter()
        .any(|permitida| permitida.eq_ignore_ascii_case(ext))
}

/// ¿La ruta de origen es remota (red) o de dispositivo? Sí si la forma
/// en texto empieza con `\\` — cubre UNC (`\\server\share`), verbatim
/// (`\\?\...`, `\\?\UNC\...`) y dispositivos (`\\.\...`) en cualquier
/// plataforma — o si el primer componente es un prefijo UNC/verbatim.
/// Las rutas de disco locales (`C:\...`) y las relativas → false.
pub fn origen_es_remoto_o_dispositivo(ruta: &Path) -> bool {
    if ruta.to_string_lossy().starts_with("\\\\") {
        return true;
    }
    #[cfg(windows)]
    {
        // Belt-and-suspenders por componentes (p. ej. "//server/share"):
        // el enum de kind no es nombrable en este toolchain y sus
        // variantes llevan payload (UNC(..), VerbatimUNC(..)), así que se
        // compara el Debug del kind. En rustc 1.100: \\server → UNC(..),
        // \\?\UNC\… → VerbatimUNC(..), \\.\C: → DeviceNS(..),
        // \\?\C: → VerbatimDisk(..), C: → Disk(..) (permitido).
        if let Some(Component::Prefix(prefijo)) = ruta.components().next() {
            let kind = format!("{:?}", prefijo.kind());
            return kind.starts_with("UNC(")
                || kind.starts_with("VerbatimUNC(")
                || kind.starts_with("DeviceNS(")
                || kind.starts_with("VerbatimDisk(")
                || kind == "Verbatim";
        }
    }
    false
}

/// Elige un destino libre bajo `app_data` para el adjunto: hasta 5
/// intentos con timestamp nuevo (la colisión entre nombre y timestamp es
/// improbable, pero jamás se sobrescribe un adjunto previo). Devuelve
/// (ruta_relativa, ruta absoluta) elegidas o `None` si las 5 colisionan.
fn destino_libre(
    app_data: &Path,
    card_id: i64,
    nombre_saneado: &str,
    existe: impl Fn(&Path) -> bool,
) -> Option<(String, PathBuf)> {
    for _ in 0..5 {
        let nanos = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0) as u128;
        let rel = ruta_relativa_adjunto(card_id, nombre_saneado, nanos);
        let rel_path = validar_ruta_relativa(&rel).ok()?;
        let abs = app_data.join(&rel_path);
        if !existe(&abs) {
            return Some((rel, abs));
        }
    }
    None
}

/// Adjunta `ruta_origen` a una tarjeta: valida tarjeta, tamaño y origen;
/// copia el archivo a `app_data/attachments/<card_id>/...` y registra la
/// fila. Si el registro falla, borra la copia (sin huérfanos) y devuelve
/// el error del store. Testeable sin Tauri `State`.
pub fn adjuntar_archivo(
    store: &Store,
    app_data: &Path,
    card_id: i64,
    ruta_origen: &Path,
) -> Result<Attachment, CommandError> {
    // (1) La tarjeta debe existir.
    let existe = store.get_card(card_id).map_err(error_store_para_frontend)?;
    if existe.is_none() {
        return Err(CommandError::nuevo(
            "NOT_FOUND",
            "No se encontró la tarjeta.",
        ));
    }
    // (2) Origen remoto/de dispositivo (UNC, \\?\, \\.\): rechazado antes
    // de tocar el disco (el selector solo entrega rutas locales).
    if origen_es_remoto_o_dispositivo(ruta_origen) {
        return Err(error_tipo_no_permitido());
    }
    // (3) Origen: debe existir, ser archivo y no superar el máximo.
    let meta = fs::metadata(ruta_origen).map_err(|_| error_archivo_invalido())?;
    if !meta.is_file() {
        return Err(error_archivo_invalido());
    }
    if meta.len() > MAX_ADJUNTO_BYTES {
        return Err(error_muy_grande());
    }
    // (4) Canónico del origen (error genérico: sin rutas en el mensaje).
    let canonical = fs::canonicalize(ruta_origen).map_err(|_| error_archivo_invalido())?;
    // (5) Allowlist por la extensión del CANÓNICO (un enlace x.pdf→y.exe
    // se juzga por su destino), antes de crear directorio o copia alguna.
    if !extension_permitida(&canonical) {
        return Err(error_tipo_no_permitido());
    }
    // (6) Nombre saneado y nombre visible (el destino se elige en el paso 8).
    let nombre_original = canonical
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let saneado = nombre_saneado(&nombre_original);
    let nombre_display: String = nombre_original.chars().take(200).collect();
    let nombre_display = if nombre_display.is_empty() {
        "archivo".to_string()
    } else {
        nombre_display
    };
    // (8) Destino libre (hasta 5 timestamps; jamás sobrescribir).
    let (dest_rel, dest_abs) = destino_libre(app_data, card_id, &saneado, |p| p.exists())
        .ok_or_else(error_archivo_invalido)?;
    // (9) Directorio destino.
    if let Some(padre) = dest_abs.parent() {
        fs::create_dir_all(padre).map_err(|_| {
            CommandError::nuevo("LOCAL_ERROR", "Error al guardar o leer los datos locales.")
        })?;
    }
    // (10) Copia (canónico → destino).
    let copiado = fs::copy(&canonical, &dest_abs).map_err(|_| error_archivo_invalido())?;
    // (11) Cota posterior a la copia: si el origen creció entre el chequeo
    // de metadata y la copia, se borra lo copiado y se rechaza.
    if copiado > MAX_ADJUNTO_BYTES {
        let _ = fs::remove_file(&dest_abs);
        return Err(error_muy_grande());
    }
    // (12) Fila; si falla, se borra la copia para no dejar huérfanos.
    match store.add_attachment(card_id, &nombre_display, &dest_rel, copiado as i64) {
        Ok(att) => Ok(att),
        Err(e) => {
            let _ = fs::remove_file(&dest_abs);
            Err(error_store_para_frontend(e))
        }
    }
}

/// Forma estricta de ruta de adjunto: EXACTAMENTE
/// `attachments/<card_id numérico>/<nombre de archivo>` (3 componentes
/// normales, sin `..`, raíz ni prefijo). Devuelve `(card_id, nombre)`.
/// La comparten [`resolver_adjunto`] y la validación de respaldos
/// (`backup`), para que ambas juzguen las rutas con la misma regla.
pub(crate) fn forma_ruta_adjunto(ruta: &str) -> Result<(i64, String), CommandError> {
    let rel = validar_ruta_relativa(ruta)?;
    let mut partes: Vec<String> = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(os) => partes.push(os.to_string_lossy().into_owned()),
            _ => return Err(error_ruta_adjunto()),
        }
    }
    if partes.len() != 3 || partes[0] != "attachments" || partes[2].is_empty() {
        return Err(error_ruta_adjunto());
    }
    let card_id: i64 = partes[1].parse().map_err(|_| error_ruta_adjunto())?;
    Ok((card_id, partes[2].clone()))
}

/// Resuelve la ruta en disco de un adjunto YA guardado, verificando que
/// quede dentro de `app_data/attachments/` (la ruta relativa guardada no
/// se confía: una fila manipulada con `..`, de otra tarjeta, con forma
/// distinta a `attachments/<card_id>/<archivo>` o un enlace simbólico que
/// apunte fuera se rechaza). Devuelve la ruta canónica de un ARCHIVO.
pub fn resolver_adjunto(app_data: &Path, attachment: &Attachment) -> Result<PathBuf, CommandError> {
    let no_encontrado =
        || CommandError::nuevo("INVALID_ATTACHMENT", "No se encontró el archivo guardado.");
    let rel = validar_ruta_relativa(&attachment.ruta_relativa)?;
    // Forma estricta (misma regla que el respaldo): el card_id de la ruta
    // debe ser el de ESTE adjunto.
    let (card_de_la_ruta, nombre) = forma_ruta_adjunto(&attachment.ruta_relativa)?;
    if card_de_la_ruta != attachment.card_id {
        return Err(error_ruta_adjunto());
    }
    // Defensa en profundidad (SEC-1): la extensión del componente final
    // debe estar en la allowlist — una fila plantada con .exe se rechaza
    // aunque el archivo exista y quede contenido en attachments/. Las
    // filas legítimas (creadas por adjuntar_archivo) siempre pasan.
    if !extension_permitida(Path::new(&nombre)) {
        return Err(error_ruta_adjunto());
    }
    let base = app_data.join("attachments");
    let canon_base = fs::canonicalize(&base).map_err(|_| no_encontrado())?;
    let canon_target = fs::canonicalize(app_data.join(&rel)).map_err(|_| no_encontrado())?;
    if !canon_target.starts_with(&canon_base) || !canon_target.is_file() {
        return Err(no_encontrado());
    }
    Ok(canon_target)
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

/// Documentos anexos públicos del SOCE para un código de proceso
/// (p. ej. `SIE-HGLPS-2026-020-2038476`): el backend deriva el ID
/// numérico y lee la pestaña pública `tab.php?tab=6&id={id}%2C`.
/// No usa el store: `_state` solo por simetría de firma con el resto
/// de comandos; los errores ya vienen genéricos desde `soce`.
#[tauri::command]
pub async fn documentos_proceso(
    _state: State<'_, AppState>,
    codigo: String,
) -> Result<Vec<DocumentoSorce>, CommandError> {
    crate::soce::documentos_soce(&codigo).await
}

/// Preguntas/respuestas públicas del SOCE para un código de proceso: el
/// backend deriva el ID numérico, sigue las páginas tokenizadas y aplica
/// la guarda de pertenencia (un proceso ajeno jamás se muestra). No usa
/// el store, igual que `documentos_proceso`.
#[tauri::command]
pub async fn preguntas_respuestas(
    _state: State<'_, AppState>,
    codigo: String,
) -> Result<Vec<PreguntaRespuesta>, CommandError> {
    crate::soce::preguntas_respuestas(&codigo).await
}

/// Busca necesidades de contratación (NIC) en el listado público NCO del
/// SOCE con criterios combinados (texto/código, empresa, provincia,
/// cantón, estado) como en el portal. Sin ningún criterio ⇒ lista
/// vacía sin red. No usa el store.
#[tauri::command]
pub async fn buscar_necesidades_soce(
    _state: State<'_, AppState>,
    consulta: BusquedaNecesidadSoce,
) -> Result<Vec<NecesidadSoce>, CommandError> {
    crate::soce::buscar_necesidades(&consulta).await
}

/// Busca ínfimas cuantía registradas en el buscador público IC del SOCE
/// por factura/CPC/objeto/tipo de compra. Sin ningún criterio ⇒ lista
/// vacía sin red. No usa el store.
#[tauri::command]
pub async fn buscar_infimas_soce(
    _state: State<'_, AppState>,
    consulta: BusquedaInfimaSoce,
) -> Result<Vec<InfimaSoce>, CommandError> {
    crate::soce::buscar_infimas_soce(&consulta).await
}

/// Busca procesos ejecutados (adjudicados/contratados) de un ente en el
/// SERCOP y construye el formato PAC ejecutado: partida, CPC, tipo de
/// compra, régimen, fondo BID, tipo de presupuesto, tipo de producto,
/// catálogo electrónico, procedimiento, descripción, cantidad, unidad de
/// medida, costo unitario, valor total y período. Incluye apartado aparte
/// para Ínfima Cuantía. Filtra por rango de fechas y tipo de procedimiento.
/// Emite por `on_evento` el avance y los resultados parciales.
#[tauri::command]
pub async fn buscar_pac_ejecutado_por_ente(
    state: State<'_, AppState>,
    consulta: BusquedaPacEjecutado,
    on_evento: tauri::ipc::Channel<crate::pac::EventoPac>,
) -> Result<PacEjecutadoRespuesta, CommandError> {
    crate::pac::buscar_pac_ejecutado_por_ente(&state.client, &consulta, 10, |ev| {
        let _ = on_evento.send(ev);
    })
    .await
    .map_err(|_| {
        CommandError::nuevo(
            "PAC_ERROR",
            "No se pudo obtener el PAC ejecutado del SERCOP. Inténtalo de nuevo.",
        )
    })
}

/// URL directa de la ficha del proceso en el portal SOCE, resuelta por
/// código (sufijo verificado por guarda o token del buscador PC). CE y
/// códigos no ubicables ⇒ error genérico del SOCE.
#[tauri::command]
pub async fn url_soce_directa(
    _state: State<'_, AppState>,
    codigo: String,
) -> Result<String, CommandError> {
    crate::soce::url_soce_directa(&codigo).await
}

/// Vista previa de un documento del portal SOCE (URL https del host
/// oficial): texto extraído acotado y/o PDF/imagen en base64 para el
/// visor. No usa el store.
#[tauri::command]
pub async fn previsualizar_documento(
    _state: State<'_, AppState>,
    url: String,
    nombre: String,
) -> Result<VistaPrevia, CommandError> {
    crate::soce::previsualizar_documento(&url, &nombre).await
}

/// Analiza un documento remoto del SOCE (el de la vista previa) con IA
/// local contra el registro del proceso (`codigo`, opcional) y la base
/// legal local. El resultado no se persiste en el índice local.
#[tauri::command]
pub async fn analizar_documento_remoto(
    state: State<'_, AppState>,
    url: String,
    nombre: String,
    codigo: Option<String>,
    modelo: Option<String>,
    ia_remota: Option<IaRemotaConfig>,
) -> Result<AnalisisIA, CommandError> {
    crate::analisis::analizar_documento_remoto(
        &state.app_data,
        &url,
        &nombre,
        codigo.as_deref(),
        modelo.as_deref(),
        &state.client,
        ia_remota.as_ref(),
    )
    .await
}

/// Productos de la pestaña 3 del SOCE para un código (mismo flujo de
/// candidatos de token + guarda que documentos/preguntas).
#[tauri::command]
pub async fn productos_soce(
    _state: State<'_, AppState>,
    codigo: String,
) -> Result<Vec<ProductoSoce>, CommandError> {
    crate::soce::productos_soce(&codigo).await
}

/// Ficha mínima (estado/presupuesto) de la pestaña 1 del SOCE.
#[tauri::command]
pub async fn ficha_soce(
    _state: State<'_, AppState>,
    codigo: String,
) -> Result<FichaSoce, CommandError> {
    crate::soce::ficha_soce(&codigo).await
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
    let monto = validar_monto(monto_usd)?;
    // Lock único para la guarda de duplicado + insert (sin ventana de
    // carrera entre el chequeo y la inserción).
    let store = state.store.lock().unwrap_or_else(|e| e.into_inner());
    let existentes = store.list_cards().map_err(error_store_para_frontend)?;
    if contiene_ocid(&existentes, &ocid) {
        return Err(CommandError::nuevo(
            "DUPLICATE_CARD",
            "Este proceso ya está en tu pipeline.",
        ));
    }
    store
        .create_card(&ocid, &titulo, monto, &columna, &notas, &responsable)
        .map_err(error_store_para_frontend)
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
    let monto = validar_monto(monto_usd)?;
    con_store(&state, |s| {
        s.update_card(id, &titulo, monto, &columna, &notas, &responsable)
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

// ---------------------------------------------------------------------------
// Favoritos locales (vista Ínfimas; sin cuenta ni red)
// ---------------------------------------------------------------------------

/// Lista los favoritos guardados (más recientes primero, según el store).
#[tauri::command]
pub fn list_favorites(state: State<'_, AppState>) -> Result<Vec<Favorite>, CommandError> {
    con_store(&state, |s| s.list_favorites())
}

/// Alterna un favorito por OCID: si ya estaba, lo quita (`Ok(false)`); si
/// no, guarda el snapshot recibido (`Ok(true)`). El `creado_en` lo estampa
/// el store; el monto se valida como el de las tarjetas.
#[tauri::command]
pub fn toggle_favorite(
    state: State<'_, AppState>,
    ocid: String,
    titulo: Option<String>,
    entidad: Option<String>,
    monto_usd: Option<f64>,
    fecha: Option<String>,
    tipo_proceso: Option<String>,
) -> Result<bool, CommandError> {
    let monto = validar_monto(monto_usd)?;
    con_store(&state, |s| {
        s.toggle_favorite(&NuevoFavorite {
            ocid,
            titulo,
            entidad,
            monto_usd: monto,
            fecha,
            tipo_proceso,
        })
    })
}

// ---------------------------------------------------------------------------
// Adjuntos del pipeline (archivos locales copiados a app_data/attachments)
// ---------------------------------------------------------------------------

/// Adjunta un archivo del disco del usuario a una tarjeta. La copia y el
/// registro ocurren bajo el lock del store (disco local, ≤ 25 MB): así la
/// operación es atómica frente a otras operaciones sobre tarjetas.
#[tauri::command]
pub fn attach_file(
    state: State<'_, AppState>,
    card_id: i64,
    ruta_origen: String,
) -> Result<Attachment, CommandError> {
    let app_data = state.app_data.clone();
    let store = state.store.lock().unwrap_or_else(|e| e.into_inner());
    adjuntar_archivo(&store, &app_data, card_id, Path::new(&ruta_origen))
}

/// Lista los adjuntos de una tarjeta (orden del store).
#[tauri::command]
pub fn list_attachments(
    state: State<'_, AppState>,
    card_id: i64,
) -> Result<Vec<Attachment>, CommandError> {
    con_store(&state, |s| s.list_attachments(card_id))
}

/// Abre un adjunto guardado con la aplicación por defecto del sistema
/// (plugin opener, API Rust: la ruta ya validada por [`resolver_adjunto`]
/// nunca viene del frontend). La fila se lee con lock breve y se suelta
/// antes de abrir.
#[tauri::command]
pub fn open_attachment(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    attachment_id: i64,
) -> Result<(), CommandError> {
    let att = {
        let store = state.store.lock().unwrap_or_else(|e| e.into_inner());
        store
            .get_attachment(attachment_id)
            .map_err(error_store_para_frontend)?
    };
    let att =
        att.ok_or_else(|| CommandError::nuevo("NOT_FOUND", "No se encontró el archivo guardado."))?;
    let ruta = resolver_adjunto(&state.app_data, &att)?;
    app.opener()
        .open_path(ruta.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|_| CommandError::nuevo("OPEN_FAILED", "No se pudo abrir el archivo."))?;
    Ok(())
}

/// Quita un adjunto: borra el archivo guardado (si se puede resolver) y
/// luego la fila. Si la ruta guardada es inválida o el archivo ya no
/// está, la fila se borra igual (limpieza). Sin fila → `NOT_FOUND`.
#[tauri::command]
pub fn delete_attachment(
    state: State<'_, AppState>,
    attachment_id: i64,
) -> Result<(), CommandError> {
    let att = con_store(&state, |s| s.get_attachment(attachment_id))?;
    let att =
        att.ok_or_else(|| CommandError::nuevo("NOT_FOUND", "No se encontró el archivo guardado."))?;
    if let Ok(ruta) = resolver_adjunto(&state.app_data, &att) {
        // Se ignoran errores (p. ej. archivo ya ausente): manda la fila.
        let _ = fs::remove_file(&ruta);
    }
    con_store(&state, |s| s.delete_attachment(attachment_id))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Revisión de documentos (pliegos) + base legal + IA local (Ollama loopback)
// ---------------------------------------------------------------------------

/// Agrega documentos a revisar (rutas elegidas con el selector, ya en el
/// disco del usuario). Éxito parcial: devuelve las entradas agregadas.
#[tauri::command]
pub fn agregar_documentos_analisis(
    state: State<'_, AppState>,
    rutas: Vec<String>,
) -> Result<Vec<DocEntrada>, CommandError> {
    let paths: Vec<PathBuf> = rutas.iter().map(PathBuf::from).collect();
    crate::analisis::agregar_documentos(&state.app_data, &paths, DestinoAnalisis::Analisis)
}

/// Lista los documentos de revisión guardados en esta PC.
#[tauri::command]
pub fn listar_documentos_analisis(
    state: State<'_, AppState>,
) -> Result<Vec<DocEntrada>, CommandError> {
    Ok(crate::analisis::listar(
        &state.app_data,
        DestinoAnalisis::Analisis,
    ))
}

/// Elimina un documento de revisión (carpeta completa + entrada).
#[tauri::command]
pub fn eliminar_documento_analisis(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), CommandError> {
    crate::analisis::eliminar(&state.app_data, DestinoAnalisis::Analisis, &id)
}

/// Devuelve el texto extraído de un documento de revisión (acotado).
#[tauri::command]
pub fn ver_texto_documento(state: State<'_, AppState>, id: String) -> Result<String, CommandError> {
    crate::analisis::leer_texto(&state.app_data, DestinoAnalisis::Analisis, &id)
}

/// Revisa el perfil de integridad de un documento y devuelve el certificado
/// (aprobado u observado con lo que falta).
#[tauri::command]
pub fn verificar_integridad(
    state: State<'_, AppState>,
    id: String,
) -> Result<crate::analisis::CertificadoIntegridad, CommandError> {
    let texto = crate::analisis::leer_texto(&state.app_data, DestinoAnalisis::Analisis, &id)?;
    Ok(crate::analisis::revisar_perfil_integridad(&texto))
}

/// Firma un contenido con un certificado `.p12` (ruta y contraseña elegidas
/// por el usuario; no se guardan en ningún lado).
#[tauri::command]
pub fn firmar_documento_p12(
    ruta_p12: String,
    password: String,
    contenido: String,
) -> Result<crate::firma::ResultadoFirma, CommandError> {
    crate::firma::firmar_con_p12(&ruta_p12, &password, &contenido)
}

/// Verifica una firma contra su certificado (sin validar la cadena).
#[tauri::command]
pub fn verificar_firma_p12(
    contenido: String,
    firma_base64: String,
    certificado_base64: String,
) -> Result<bool, CommandError> {
    crate::firma::verificar_firma(&contenido, &firma_base64, &certificado_base64)
}

/// Genera el Perfil de Integridad (modelo LICO-2026-001) prellenado con los
/// datos del proceso (buscado por código/OCID/NIC en el SERCOP) y del
/// oferente. Devuelve el texto listo para revisar, guardar y firmar.
#[tauri::command]
pub async fn generar_perfil_integridad(
    state: State<'_, AppState>,
    codigo: String,
    oferente: String,
    ruc: String,
    calidad: String,
) -> Result<String, CommandError> {
    use chrono::Datelike as _;

    let codigo = codigo.trim().to_string();
    // Busca el proceso por el código indicado en el año actual.
    let (entidad, objeto, codigo_proceso) = if codigo.is_empty() {
        (None, None, None)
    } else {
        let params = crate::sercop::SearchParams {
            year: chrono::Utc::now().year().max(0) as u32,
            page: Some(1),
            search: Some(codigo.clone()),
            buyer: None,
            supplier: None,
            tipo: None,
            metodo: None,
        };
        match state.client.search(&params).await {
            Ok(outcome) => match outcome.pagina.procesos.into_iter().next() {
                Some(p) => {
                    let detalle = state.client.record(&p.ocid).await.ok().map(|r| r.detalle);
                    (
                        detalle
                            .as_ref()
                            .and_then(|d| d.entidad.clone())
                            .or(p.entidad.clone()),
                        detalle
                            .as_ref()
                            .and_then(|d| d.titulo.clone())
                            .or(p.titulo.clone()),
                        detalle.as_ref().and_then(|d| d.codigo_proceso.clone()),
                    )
                }
                None => (None, None, None),
            },
            Err(_) => (None, None, None),
        }
    };

    let entidad = entidad.unwrap_or_else(|| "[ENTIDAD CONTRATANTE]".to_string());
    let objeto = objeto.unwrap_or_else(|| "[OBJETO DE LA CONTRATACIÓN]".to_string());
    let codigo_proc = codigo_proceso
        .or_else(|| if codigo.is_empty() { None } else { Some(codigo.clone()) })
        .unwrap_or_else(|| "[CÓDIGO DEL PROCEDIMIENTO]".to_string());
    let oferente = if oferente.trim().is_empty() {
        "[NOMBRE COMPLETO O RAZÓN SOCIAL]".to_string()
    } else {
        oferente.trim().to_string()
    };
    let ruc = if ruc.trim().is_empty() {
        "[RUC]".to_string()
    } else {
        ruc.trim().to_string()
    };
    let calidad = if calidad.trim().is_empty() {
        "por mis propios derechos".to_string()
    } else {
        calidad.trim().to_string()
    };
    let hoy = chrono::Utc::now().format("%Y-%m-%d").to_string();

    Ok(format!(
        "Licitación de Obra - Versión Modelo LICO-2026-001\n\
         Entidad contratante: {entidad}\n\
         Código del procedimiento: {codigo_proc}\n\
         Objeto de la contratación: {objeto}\n\
         Oferente: {oferente}\n\
         Lugar y fecha: [LUGAR], {hoy}\n\n\
         PERFIL DE INTEGRIDAD\n\n\
         Yo, {oferente}, {calidad}, portador del RUC Nro. {ruc}, en atención a la convocatoria de {entidad} para la ejecución de {objeto}, código {codigo_proc}, declaro lo siguiente:\n\n\
         Declaración 1: Conozco la Política Nacional de Integridad Pública y actúo conforme a ella.\n\
         Declaración 2: No he ofrecido ni entregado dinero ni favores a servidores públicos para obtener esta contratación.\n\
         Declaración 3: No mantengo conflicto de intereses con quienes califican o evalúan mi oferta.\n\
         Declaración 4: Toda la información y documentación presentada es verdadera. La falsedad da lugar a rechazo del oferente, adjudicación fallida o incumplimiento, además de acciones administrativas, civiles y penales.\n\n\
         Me comprometo a denunciar ante la Fiscalía, la SGIP o la máxima autoridad de la entidad cualquier acto de corrupción del que tenga conocimiento.\n\n\
         Firma electrónica (FirmaEC): [FIRMA ELECTRÓNICA DEL OFERENTE]\n\
         Nombre: {oferente}\n\
         C.C./RUC: {ruc}\n\
         Lugar y fecha: [LUGAR], {hoy}\n"
    ))
}
/// Consulta los datos públicos del SRI de un proveedor por RUC (servicio de
/// ecuadorabierto.com sobre la consulta pública del SRI). Devuelve el JSON.
#[tauri::command]
pub async fn consultar_proveedor_sri(ruc: String) -> Result<serde_json::Value, CommandError> {
    let ruc = ruc.trim();
    if ruc.len() != 13 || !ruc.chars().all(|c| c.is_ascii_digit()) {
        return Err(CommandError::nuevo(
            "INVALID_RUC",
            "El RUC debe tener 13 dígitos.",
        ));
    }
    let cliente = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("COMPRASPUBLICASEC")
        .build()
        .map_err(|_| CommandError::nuevo("RED", "No se pudo preparar la consulta."))?;
    let url = format!("https://ecuadorabierto.com/api/sri/taxpayers/{ruc}");
    let respuesta = cliente
        .get(&url)
        .send()
        .await
        .map_err(|_| CommandError::nuevo("RED", "No se pudo consultar el SRI. Revisa tu conexión."))?;
    if !respuesta.status().is_success() {
        return Err(CommandError::nuevo(
            "SRI",
            "El SRI no devolvió datos para ese RUC.",
        ));
    }
    let cuerpo = respuesta
        .text()
        .await
        .map_err(|_| CommandError::nuevo("SRI", "Respuesta inválida del SRI."))?;
    serde_json::from_str(&cuerpo)
        .map_err(|_| CommandError::nuevo("SRI", "Respuesta inválida del SRI."))
}

/// Guarda texto (p. ej. el certificado firmado) en la ruta elegida.
#[tauri::command]
pub fn guardar_texto_archivo(ruta: String, contenido: String) -> Result<(), CommandError> {
    std::fs::write(&ruta, contenido).map_err(|_| {
        CommandError::nuevo(
            "LOCAL_ERROR",
            "No se pudo guardar el archivo en la ruta elegida.",
        )
    })
}

/// Desempaqueta un documento `.ushay` de revisión: cada entrada interna
/// (xml/docx con texto) se registra como documento independiente,
/// previsualizable y analizable por separado. Devuelve las entradas nuevas.
#[tauri::command]
pub fn desempaquetar_ushay(
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<Vec<DocEntrada>, CommandError> {
    crate::analisis::desempaquetar_ushay(&state.app_data, DestinoAnalisis::Analisis, &ids)
}

/// Desempaqueta un `.ushay` de una ruta local a textos temporales y devuelve
/// sus rutas (para cotejarlos como documentos de referencia).
#[tauri::command]
pub fn desempaquetar_ushay_rutas(
    state: State<'_, AppState>,
    ruta: String,
) -> Result<Vec<crate::analisis::DocumentoUshay>, CommandError> {
    crate::analisis::desempaquetar_ushay_rutas(&state.app_data, std::path::Path::new(&ruta))
}

/// Abre una consulta nueva al Catálogo Electrónico y devuelve el CAPTCHA
/// (imagen base64) que resuelve la persona usuaria. No usa el store.
#[tauri::command]
pub async fn iniciar_captcha_catalogo() -> Result<crate::catalogo::CaptchaCe, CommandError> {
    crate::catalogo::iniciar_captcha().await
}

/// Envía una búsqueda de órdenes de catálogo con el texto del CAPTCHA que
/// escribió la persona y devuelve las órdenes del período.
#[tauri::command]
pub async fn buscar_ordenes_catalogo(
    token: String,
    captcha: String,
    consulta: crate::catalogo::BusquedaOrdenesCe,
) -> Result<Vec<crate::catalogo::OrdenCompraCe>, CommandError> {
    crate::catalogo::buscar_ordenes_ce(&token, &captcha, &consulta).await
}

/// Busca órdenes de catálogo resolviendo el CAPTCHA con OCR local, sin
/// intervención de la persona. Si el OCR no está disponible, la interfaz
/// ofrece el modo manual.
#[tauri::command]
pub async fn buscar_ordenes_catalogo_auto(
    consulta: crate::catalogo::BusquedaOrdenesCe,
    max_intentos: Option<u32>,
) -> Result<Vec<crate::catalogo::OrdenCompraCe>, CommandError> {
    crate::catalogo::buscar_ordenes_ce_auto(&consulta, max_intentos.unwrap_or(5)).await
}

/// Busca entidades del catalogo electronico por nombre o RUC (autocompletado).
/// Devuelve coincidencias del portal; requiere al menos 3 caracteres.
#[tauri::command]
pub async fn buscar_entidades_ce(
    texto: String,
) -> Result<Vec<crate::catalogo::EntidadCe>, CommandError> {
    let limpio = texto.trim();
    if limpio.chars().count() < 3 {
        return Ok(Vec::new());
    }
    crate::catalogo::resolver_entidad_ce(limpio).await
}

/// Busca las órdenes de catálogo de una entidad en un año y devuelve solo las
/// que no aparecen ya en los resultados del API de compras públicas
/// (`codigos_api` = códigos CE listados por el API), con su objeto de
/// contratación. El CAPTCHA del portal se resuelve con OCR local.
#[tauri::command]
pub async fn buscar_ordenes_catalogo_complementarias(
    entidad: String,
    anio: i32,
    codigos_api: Vec<String>,
) -> Result<crate::catalogo::ComplementoCatalogoCe, CommandError> {
    let texto = entidad.trim();
    let es_ruc = texto.len() == 13 && texto.chars().all(|c| c.is_ascii_digit());
    let (ent, ruc) = if es_ruc { (String::new(), Some(texto.to_string())) } else { (texto.to_string(), None) };
    let ent_ref = if ent.is_empty() { texto } else { &ent };
    crate::catalogo::ordenes_complementarias(ent_ref, ruc.as_deref(), anio, &codigos_api).await
}

/// Detalle público de una orden de compra del catálogo (sin CAPTCHA).
#[tauri::command]
pub async fn detalle_orden_catalogo(
    oc_id: String,
    t_catalogo: String,
) -> Result<crate::catalogo::DetalleOrdenCe, CommandError> {
    crate::catalogo::detalle_orden(&oc_id, &t_catalogo).await
}

/// Tipos de documento del expediente que faltan entre los nombres dados
/// (p. ej. los internos de un USHAY desempaquetado), según la misma lista
/// que el checklist determinista del análisis.
#[tauri::command]
pub async fn checklist_ushay(nombres: Vec<String>) -> Result<Vec<String>, CommandError> {
    Ok(crate::analisis::checklist_ushay_faltantes(&nombres))
}

/// Lista el contenido de un archivo comprimido (RAR/ZIP/USHAY) descargado
/// del SOCE por sus URLs oficiales; si son varias, se unen en orden (partes).
#[tauri::command]
pub async fn explorar_archivo(
    state: State<'_, AppState>,
    urls: Vec<String>,
) -> Result<Vec<crate::explorador::EntradaArchivo>, CommandError> {
    let mut partes: Vec<Vec<u8>> = Vec::new();
    for url in &urls {
        partes.push(crate::soce::descargar_bytes(url).await?);
    }
    // RAR multiparte: los volúmenes no se concatenan; se parsea cada uno.
    if partes.len() > 1 && crate::explorador::es_rar(&partes[0]) {
        return crate::explorador::listar_entradas_volumenes(&partes);
    }
    let bytes = crate::analisis::unir_partes(&partes);
    crate::explorador::listar_entradas(&state.app_data, &bytes)
}

/// Extrae UNA entrada del archivo comprimido (uniendo sus partes) y la
/// prepara para la vista previa: PDF e imágenes renderizables, el resto texto.
#[tauri::command]
pub async fn extraer_entrada_archivo(
    state: State<'_, AppState>,
    urls: Vec<String>,
    nombre: String,
) -> Result<crate::explorador::EntradaExtraida, CommandError> {
    let mut partes: Vec<Vec<u8>> = Vec::new();
    for url in &urls {
        partes.push(crate::soce::descargar_bytes(url).await?);
    }
    let datos = if partes.len() > 1 && crate::explorador::es_rar(&partes[0]) {
        crate::explorador::extraer_entrada_volumenes(&state.app_data, &partes, &nombre)?
    } else {
        let bytes = crate::analisis::unir_partes(&partes);
        crate::explorador::extraer_entrada(&state.app_data, &bytes, &nombre)?
    };
    Ok(crate::explorador::preparar_entrada(&nombre, &datos))
}

/// Documentos anexos de una necesidad de contratación (NIC/NC) por su URL
/// pública de detalle del SOCE.
#[tauri::command]
pub async fn documentos_necesidad(url: String) -> Result<Vec<DocumentoSorce>, CommandError> {
    crate::soce::documentos_necesidad(&url).await
}

/// Descarga un documento oficial del SOCE y lo guarda en la ruta elegida.
/// Si la extensión del destino no coincide con el tipo real (el SERCOP
/// entrega nombres numéricos, p. ej. `8973862.rar`), se corrige. Devuelve
/// la ruta final del archivo guardado.
#[tauri::command]
pub async fn guardar_documento_soce(
    url: String,
    ruta_destino: String,
) -> Result<String, CommandError> {
    let bytes = crate::soce::descargar_bytes(&url).await?;
    let mut destino = std::path::PathBuf::from(&ruta_destino);
    if let Some(ext) = crate::explorador::extension_detectada(&bytes) {
        let actual = destino
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if actual != ext {
            destino.set_extension(ext);
        }
    }
    std::fs::write(&destino, &bytes).map_err(|_| {
        CommandError::nuevo(
            "LOCAL_ERROR",
            "No se pudo guardar el archivo en la ruta elegida.",
        )
    })?;
    Ok(destino.to_string_lossy().into_owned())
}

/// Agrega documentos normativos a la base legal local opcional.
#[tauri::command]
pub fn agregar_documentos_legales(
    state: State<'_, AppState>,
    rutas: Vec<String>,
) -> Result<Vec<DocEntrada>, CommandError> {
    let paths: Vec<PathBuf> = rutas.iter().map(PathBuf::from).collect();
    crate::analisis::agregar_documentos(&state.app_data, &paths, DestinoAnalisis::Legal)
}

/// Lista los documentos de la base legal local.
#[tauri::command]
pub fn listar_documentos_legales(
    state: State<'_, AppState>,
) -> Result<Vec<DocEntrada>, CommandError> {
    Ok(crate::analisis::listar(
        &state.app_data,
        DestinoAnalisis::Legal,
    ))
}

/// Elimina un documento de la base legal (carpeta completa + entrada).
#[tauri::command]
pub fn eliminar_documento_legal(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), CommandError> {
    crate::analisis::eliminar(&state.app_data, DestinoAnalisis::Legal, &id)
}

/// Devuelve el texto extraído de un documento de la base legal (acotado).
#[tauri::command]
pub fn ver_texto_documento_legal(
    state: State<'_, AppState>,
    id: String,
) -> Result<String, CommandError> {
    crate::analisis::leer_texto(&state.app_data, DestinoAnalisis::Legal, &id)
}

/// Detecta Ollama en loopback (nunca es `Err`: sin IA se informa en el
/// propio resultado para que la UI siga con el resumen básico).
#[tauri::command]
pub async fn detectar_ia(_state: State<'_, AppState>) -> Result<InfoIA, CommandError> {
    Ok(crate::analisis::detectar_ia().await)
}

/// Prueba la conexión con un proveedor de IA remoto configurado
/// (`GET /models` o chat mínimo ante 404). Errores genéricos sin eco de
/// la clave ni de la URL.
#[tauri::command]
pub async fn probar_ia_remota(
    _state: State<'_, AppState>,
    config: IaRemotaConfig,
) -> Result<String, CommandError> {
    crate::analisis::probar_ia_remota(&config).await
}

/// Analiza un documento con el modelo local (o resumen básico sin IA).
/// `modelo` omitido ⇒ se usa el Qwen detectado en Ollama. `ocid` (código
/// corto u OCID completo) es OPCIONAL: si viene y el registro oficial se
/// puede leer, el análisis contrasta además contra ese proceso.
#[tauri::command]
pub async fn analizar_documento(
    state: State<'_, AppState>,
    id: String,
    modelo: Option<String>,
    ocid: Option<String>,
    ia_remota: Option<IaRemotaConfig>,
) -> Result<AnalisisIA, CommandError> {
    crate::analisis::analizar(
        &state.app_data,
        &id,
        modelo.as_deref(),
        Some(&state.client),
        ocid.as_deref(),
        ia_remota.as_ref(),
    )
    .await
}

/// Coteja documentos LOCALES (pliego + Informe de Necesidad, Estudio de
/// Mercado, Especificaciones Técnicas y/o Términos de Referencia
/// elegidos por el usuario en disco) sin persistir el resultado. La
/// selección de archivos la hace el frontend con el diálogo del sistema.
#[tauri::command]
pub async fn cotejar_documentos(
    state: State<'_, AppState>,
    documentos: Vec<DocumentoCotejo>,
    modelo: Option<String>,
    ia_remota: Option<IaRemotaConfig>,
) -> Result<AnalisisIA, CommandError> {
    crate::analisis::cotejar_documentos(
        &state.app_data,
        &documentos,
        modelo.as_deref(),
        ia_remota.as_ref(),
    )
    .await
}

/// Analiza el pliego COMPLETO de un proceso: descarga los anexos públicos
/// del SOCE (pliegos/TDR), extrae su texto y lo analiza contra el registro
/// oficial del proceso y la base legal local. `modelo` omitido ⇒ Qwen
/// detectado en Ollama (o resumen extractivo sin IA). El resultado NO se
/// persiste en el índice de análisis (es efímero de la ficha).
#[tauri::command]
pub async fn analizar_pliego(
    state: State<'_, AppState>,
    codigo: String,
    modelo: Option<String>,
    ia_remota: Option<IaRemotaConfig>,
) -> Result<AnalisisIA, CommandError> {
    crate::analisis::analizar_pliego(
        &state.app_data,
        &codigo,
        modelo.as_deref(),
        &state.client,
        crate::soce::BASE_PROD,
        ia_remota.as_ref(),
    )
    .await
}

// ---------------------------------------------------------------------------
// Respaldos locales (Task 9): exportar / importar (staging) / info / reiniciar
// ---------------------------------------------------------------------------

/// Información local para la vista de ajustes (rutas y tamaños del disco del
/// usuario; nunca sale de la app: solo se muestra en la propia UI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InfoLocal {
    pub app_data: String,
    pub ruta_bd: String,
    pub tamano_bd_bytes: u64,
    pub tarjetas: usize,
    pub adjuntos: usize,
    pub tamano_adjuntos_bytes: u64,
}

/// Suma los tamaños de archivos regulares bajo `app_data/attachments/`
/// (recorrido iterativo; los enlaces simbólicos NO se siguen y no cuentan;
/// tope de 100k entradas visitadas por sanidad).
fn tamano_adjuntos(app_data: &Path) -> u64 {
    let raiz = app_data.join("attachments");
    let mut total: u64 = 0;
    let mut visitadas: usize = 0;
    let mut pila: Vec<PathBuf> = vec![raiz];
    while let Some(dir) = pila.pop() {
        let Ok(entradas) = fs::read_dir(&dir) else {
            continue;
        };
        for entrada in entradas.flatten() {
            visitadas += 1;
            if visitadas > 100_000 {
                return total;
            }
            let ruta = entrada.path();
            let Ok(meta) = fs::symlink_metadata(&ruta) else {
                continue;
            };
            let tipo = meta.file_type();
            if tipo.is_dir() {
                pila.push(ruta);
            } else if tipo.is_file() {
                total += meta.len();
            }
            // Symlinks y otros tipos: se ignoran (no se siguen).
        }
    }
    total
}

/// Error genérico de destino de respaldo (sin eco de la ruta recibida).
fn error_destino_export() -> CommandError {
    CommandError::nuevo(
        "INVALID_DESTINATION",
        "El destino del respaldo no es válido. Elige una carpeta existente y un nombre que termine en .zip.",
    )
}

/// Valida el destino elegido para el respaldo ZIP ANTES de tocar disco y
/// devuelve la ruta absoluta normalizada: extensión `.zip`, padre
/// existente (se canoniza, jamás se crea), nombre final normal, no un
/// enlace simbólico, y fuera de las rutas internas de la app (BD viva,
/// marcador, staging, adjuntos y copias preimportación).
pub fn validar_destino_export(destino: &Path, app_data: &Path) -> Result<PathBuf, CommandError> {
    // Extensión .zip (sin distinción de mayúsculas).
    match destino.extension().and_then(|e| e.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("zip") => {}
        _ => return Err(error_destino_export()),
    }
    // Componente final: nombre de archivo normal (file_name() es None para
    // ".", ".." o rutas que terminan en separador).
    let Some(nombre_archivo) = destino.file_name() else {
        return Err(error_destino_export());
    };
    if nombre_archivo.is_empty() {
        return Err(error_destino_export());
    }
    // Padre: presente, existente como directorio (NO se crea nada).
    let padre = destino
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(error_destino_export)?;
    let canon_padre = fs::canonicalize(padre).map_err(|_| error_destino_export())?;
    if !canon_padre.is_dir() {
        return Err(error_destino_export());
    }
    let dest_abs = canon_padre.join(nombre_archivo);

    // El destino final, si existe, no puede ser un enlace simbólico (un
    // symlink apuntaría el ZIP a un archivo arbitrario del usuario).
    if let Ok(meta) = fs::symlink_metadata(&dest_abs) {
        if meta.file_type().is_symlink() {
            return Err(error_destino_export());
        }
    }

    // Nunca dentro de la maquinaria interna de la app: comparación contra
    // app_data canonizado cuando exista (el real siempre existe).
    let canon_app = fs::canonicalize(app_data).unwrap_or_else(|_| app_data.to_path_buf());
    if dest_abs == canon_app.join(NOMBRE_BD)
        || dest_abs == canon_app.join("pending-import.json")
        || dest_abs.starts_with(canon_app.join("imports-staging"))
        || dest_abs.starts_with(canon_app.join("attachments"))
    {
        return Err(error_destino_export());
    }
    let nombre_txt = nombre_archivo.to_string_lossy();
    if nombre_txt.starts_with("compraspublicasec-preimport-")
        || nombre_txt.starts_with("attachments-preimport-")
    {
        return Err(error_destino_export());
    }
    Ok(dest_abs)
}

/// Exporta un respaldo ZIP completo. El destino se valida ANTES de tomar el
/// lock (sin crear directorios). El lock del store se mantiene durante TODO
/// el export (incluida la escritura del ZIP): el snapshot se toma con
/// `VACUUM INTO` dentro del lock, así ningún cambio concurrente se cuela.
#[tauri::command]
pub fn export_backup(
    state: State<'_, AppState>,
    destino: String,
) -> Result<crate::backup::ExportOutcome, CommandError> {
    let app_data = state.app_data.clone();
    let destino_zip = validar_destino_export(Path::new(&destino), &app_data)?;
    let store = state.store.lock().unwrap_or_else(|e| e.into_inner());
    crate::backup::exportar(&store, &app_data, &destino_zip)
}

/// Importa un respaldo ZIP: valida hashes/contenido y lo deja EN STAGING;
/// se aplica al próximo arranque (nunca se reemplaza la BD viva). Por eso
/// NO necesita el lock del store.
#[tauri::command]
pub fn import_backup(
    state: State<'_, AppState>,
    ruta_zip: String,
) -> Result<crate::backup::ImportOutcome, CommandError> {
    crate::backup::validar_e_instalar_staging(Path::new(&ruta_zip), &state.app_data)
}

/// Datos locales actuales (carpeta, BD, conteos y tamaños) para ajustes.
#[tauri::command]
pub fn get_info_local(state: State<'_, AppState>) -> Result<InfoLocal, CommandError> {
    let (tarjetas, adjuntos) = {
        let store = state.store.lock().unwrap_or_else(|e| e.into_inner());
        let tarjetas = store.list_cards().map_err(error_store_para_frontend)?.len();
        let adjuntos = store
            .list_all_attachments()
            .map_err(error_store_para_frontend)?
            .len();
        (tarjetas, adjuntos)
    };
    let ruta = ruta_bd(&state.app_data);
    let tamano_bd_bytes = fs::metadata(&ruta).map(|m| m.len()).unwrap_or(0);
    Ok(InfoLocal {
        app_data: state.app_data.to_string_lossy().into_owned(),
        ruta_bd: ruta.to_string_lossy().into_owned(),
        tamano_bd_bytes,
        tarjetas,
        adjuntos,
        tamano_adjuntos_bytes: tamano_adjuntos(&state.app_data),
    })
}

/// Reinicia la app (nunca retorna): al arrancar, el setup aplica la
/// importación pendiente si existe.
#[tauri::command]
pub fn reiniciar_app(app: tauri::AppHandle) {
    app.restart()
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
        assert_eq!(p, Path::new("datos-app").join("compraspublicasec.sqlite3"));
        assert_eq!(
            p.file_name().unwrap().to_str().unwrap(),
            "compraspublicasec.sqlite3"
        );
    }

    #[test]
    fn app_data_es_padre_de_la_bd() {
        let dir = tempfile::tempdir().unwrap();
        let ruta = dir.path().join("compraspublicasec.sqlite3");
        let state = AppState::desde_ruta_bd(&ruta).unwrap();
        assert_eq!(state.app_data, dir.path());
    }

    #[test]
    fn validar_monto_casos() {
        assert_eq!(validar_monto(None).unwrap(), None);
        assert_eq!(validar_monto(Some(0.0)).unwrap(), Some(0.0));
        assert_eq!(validar_monto(Some(12.5)).unwrap(), Some(12.5));
        for malo in [Some(-1.0), Some(f64::NAN), Some(f64::INFINITY)] {
            let err = validar_monto(malo).unwrap_err();
            assert_eq!(err.codigo, "INVALID_AMOUNT", "entrada: {malo:?}");
        }
    }

    fn tarjeta_fake(ocid: &str) -> PipelineCard {
        PipelineCard {
            id: 1,
            ocid: ocid.to_string(),
            titulo: "Titulo".to_string(),
            monto_usd: None,
            columna: "interesado".to_string(),
            notas: String::new(),
            responsable: String::new(),
            creada_en: "2026-01-01T00:00:00Z".to_string(),
            actualizada_en: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn contiene_ocid_exacto() {
        let cards = vec![tarjeta_fake("OCID-1"), tarjeta_fake("OCID-2")];
        assert!(contiene_ocid(&cards, "OCID-1"));
        assert!(contiene_ocid(&cards, "OCID-2"));
        assert!(!contiene_ocid(&cards, "OCID-3"));
        assert!(!contiene_ocid(&cards, "ocid-1"));
        assert!(!contiene_ocid(&[], "OCID-1"));
    }

    #[test]
    fn nombre_saneado_casos() {
        let s = nombre_saneado("Mi archivo (final).PDF");
        assert!(!s.contains(' '), "sin espacios: {s}");
        assert!(!s.contains('(') && !s.contains(')'), "sin paréntesis: {s}");
        assert_eq!(s, "Mi_archivo__final_.PDF");
        assert_eq!(nombre_saneado("../evil.sh"), "evil.sh");
        assert_eq!(nombre_saneado("..\\evil.sh"), "evil.sh");
        assert_eq!(nombre_saneado("C:\\carpeta\\doc.pdf"), "doc.pdf");
        assert_eq!(nombre_saneado(""), "archivo");
        assert_eq!(nombre_saneado(".."), "archivo");
        assert_eq!(nombre_saneado("."), "archivo");
        assert_eq!(nombre_saneado("..."), "archivo");

        let largo = format!("{}.pdf", "a".repeat(150));
        let s = nombre_saneado(&largo);
        assert!(s.chars().count() <= 100, "tope 100: {}", s.len());
        assert!(s.ends_with(".pdf"), "conserva extensión: {s}");

        let largo_sin_ext = "b".repeat(150);
        assert_eq!(nombre_saneado(&largo_sin_ext).chars().count(), 100);
    }

    #[test]
    fn ruta_relativa_formato() {
        let r = ruta_relativa_adjunto(7, "doc.pdf", 0xabc);
        assert!(r.starts_with("attachments/7/"), "{r}");
        assert!(!r.contains('\\'), "sin backslash: {r}");
        assert!(
            !Path::new(&r)
                .components()
                .any(|c| matches!(c, Component::ParentDir)),
            "sin componente ..: {r}"
        );
        assert_eq!(r, "attachments/7/abc-doc.pdf");
    }

    #[test]
    fn validar_ruta_relativa_casos() {
        for malo in [
            "../x",
            "/abs",
            "C:\\x",
            "C:/x",
            "attachments/../../x",
            "",
            "attachments/../fuera.pdf",
        ] {
            let err = validar_ruta_relativa(malo).unwrap_err();
            assert_eq!(err.codigo, "INVALID_ATTACHMENT", "entrada: {malo:?}");
        }
        let ok = validar_ruta_relativa("attachments/1/a.pdf").unwrap();
        assert_eq!(ok, Path::new("attachments/1/a.pdf"));
    }

    /// (store, app_data, card_id, dir temporal) para las pruebas de adjuntos.
    fn fixture_adjunto() -> (Store, PathBuf, i64, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let ruta_bd = dir.path().join("test.db");
        let store = Store::open_en(&ruta_bd).unwrap();
        let card = store
            .create_card("OCID-ADJ", "Tarjeta", None, "interesado", "", "")
            .unwrap();
        let app_data = dir.path().join("app");
        (store, app_data, card.id, dir)
    }

    #[test]
    fn adjuntar_archivo_exito() {
        let (store, app_data, card_id, dir) = fixture_adjunto();
        let origen = dir.path().join("Mi archivo (final).PDF");
        fs::write(&origen, b"%PDF-contenido").unwrap();

        let att = adjuntar_archivo(&store, &app_data, card_id, &origen).unwrap();
        // Nombre visible: el original (recortado a 200, con espacios).
        assert_eq!(att.nombre_local, "Mi archivo (final).PDF");
        assert_eq!(att.tamano, 14);
        // Ruta relativa POSIX bajo attachments/<card>/, sin `..`.
        let prefijo = format!("attachments/{card_id}/");
        assert!(
            att.ruta_relativa.starts_with(&prefijo),
            "{}",
            att.ruta_relativa
        );
        assert!(!att.ruta_relativa.contains('\\'));
        assert!(
            !Path::new(&att.ruta_relativa)
                .components()
                .any(|c| matches!(c, Component::ParentDir))
        );
        assert!(
            att.ruta_relativa.ends_with("-Mi_archivo__final_.PDF"),
            "{}",
            att.ruta_relativa
        );
        // El archivo existe en disco con el mismo contenido.
        let dest = app_data.join(&att.ruta_relativa);
        assert_eq!(fs::read(&dest).unwrap(), b"%PDF-contenido");
        // Y la fila quedó persistida.
        let filas = store.list_attachments(card_id).unwrap();
        assert_eq!(filas, vec![att]);
    }

    #[test]
    fn adjuntar_tarjeta_inexistente_no_crea_archivo() {
        let (store, app_data, _card_id, dir) = fixture_adjunto();
        let origen = dir.path().join("doc.pdf");
        fs::write(&origen, b"x").unwrap();

        let err = adjuntar_archivo(&store, &app_data, 99999, &origen).unwrap_err();
        assert_eq!(err.codigo, "NOT_FOUND");
        assert!(!app_data.join("attachments").exists());
    }

    #[test]
    fn adjuntar_origen_ausente_o_grande() {
        let (store, app_data, card_id, dir) = fixture_adjunto();

        let ausente = dir.path().join("no-existe.pdf");
        let err = adjuntar_archivo(&store, &app_data, card_id, &ausente).unwrap_err();
        assert_eq!(err.codigo, "INVALID_FILE");

        // Archivo > 25 MB (sparse vía set_len: no copia contenido).
        let grande = dir.path().join("grande.bin");
        let f = fs::File::create(&grande).unwrap();
        f.set_len(MAX_ADJUNTO_BYTES + 1).unwrap();
        drop(f);
        let err = adjuntar_archivo(&store, &app_data, card_id, &grande).unwrap_err();
        assert_eq!(err.codigo, "TOO_LARGE_FILE");
        assert!(store.list_attachments(card_id).unwrap().is_empty());
        assert!(!app_data.join("attachments").exists());
    }

    #[test]
    fn adjuntar_sin_tabla_borra_la_copia() {
        let (store, app_data, card_id, dir) = fixture_adjunto();
        // Se tumba la tabla de adjuntos por otra conexión: el INSERT
        // posterior falla y la copia no debe quedar huérfana.
        let ruta_bd = dir.path().join("test.db");
        let conn2 = rusqlite::Connection::open(&ruta_bd).unwrap();
        conn2.execute_batch("DROP TABLE attachments;").unwrap();
        drop(conn2);

        let origen = dir.path().join("doc.pdf");
        fs::write(&origen, b"contenido").unwrap();
        let err = adjuntar_archivo(&store, &app_data, card_id, &origen).unwrap_err();
        assert_eq!(err.codigo, "LOCAL_ERROR");

        let dir_card = app_data.join("attachments").join(card_id.to_string());
        let quedan = fs::read_dir(&dir_card).unwrap().count();
        assert_eq!(quedan, 0, "sin archivos huérfanos en {dir_card:?}");
    }

    #[test]
    fn resolver_adjunto_valido_y_manipulado() {
        let (store, app_data, card_id, dir) = fixture_adjunto();
        let origen = dir.path().join("doc.pdf");
        fs::write(&origen, b"contenido").unwrap();
        let att = adjuntar_archivo(&store, &app_data, card_id, &origen).unwrap();

        // Válido: resuelve al destino canónico.
        let resuelto = resolver_adjunto(&app_data, &att).unwrap();
        let esperado = fs::canonicalize(app_data.join(&att.ruta_relativa)).unwrap();
        assert_eq!(resuelto, esperado);

        // Manipulado: sale de attachments/ → error, sin filtrar rutas.
        let manipulado = Attachment {
            id: att.id,
            card_id,
            nombre_local: "x".to_string(),
            ruta_relativa: "../../etc/passwd".to_string(),
            tamano: 1,
        };
        let err = resolver_adjunto(&app_data, &manipulado).unwrap_err();
        assert_eq!(err.codigo, "INVALID_ATTACHMENT");

        // Manipulado con prefijo correcto pero escape con `..`.
        let escapado = Attachment {
            ruta_relativa: "attachments/../../fuera.pdf".to_string(),
            ..manipulado.clone()
        };
        let err = resolver_adjunto(&app_data, &escapado).unwrap_err();
        assert_eq!(err.codigo, "INVALID_ATTACHMENT");

        // Sin prefijo attachments/ → error.
        let sin_prefijo = Attachment {
            ruta_relativa: "otra/carpeta/archivo.pdf".to_string(),
            ..manipulado
        };
        assert!(resolver_adjunto(&app_data, &sin_prefijo).is_err());
    }

    #[test]
    fn extensiones_permitidas_casos() {
        for ok in [
            "a.pdf", "a.PDF", "a.PdF", "a.jpg", "a.JPEG", "a.docx", "a.xlsx", "a.txt",
        ] {
            assert!(extension_permitida(Path::new(ok)), "debe permitir: {ok}");
        }
        for malo in [
            "a.exe",
            "a.bat",
            "a.lnk",
            "a",
            "pdf.exe",
            "a.pdf.exe",
            "a.bin",
            ".pdf",
        ] {
            assert!(
                !extension_permitida(Path::new(malo)),
                "debe rechazar: {malo}"
            );
        }
        assert!(!extension_permitida(Path::new("")));
    }

    #[test]
    fn origen_remoto_o_dispositivo_casos() {
        // UNC y verbatim/dispositivo: true (forma texto "\\" y/o prefijo).
        assert!(origen_es_remoto_o_dispositivo(Path::new(
            r"\\server\share\f.pdf"
        )));
        assert!(origen_es_remoto_o_dispositivo(Path::new(
            r"\\?\UNC\server\share\f.pdf"
        )));
        assert!(origen_es_remoto_o_dispositivo(Path::new(r"\\.\C:\f.pdf")));
        assert!(origen_es_remoto_o_dispositivo(Path::new(r"\\?\C:\f.pdf")));
        // Disco local y relativas: false.
        assert!(!origen_es_remoto_o_dispositivo(Path::new(
            r"C:\Users\x\f.pdf"
        )));
        assert!(!origen_es_remoto_o_dispositivo(Path::new("f.pdf")));
        assert!(!origen_es_remoto_o_dispositivo(Path::new("carpeta/f.pdf")));
    }

    #[test]
    fn destino_libre_reintenta_y_agota() {
        let app_data = Path::new("app-fake");
        // Nada existe → elige a la primera, con la forma esperada.
        let (rel, abs) = destino_libre(app_data, 7, "doc.pdf", |_| false).unwrap();
        assert!(rel.starts_with("attachments/7/"), "{rel}");
        assert!(rel.ends_with("-doc.pdf"), "{rel}");
        assert_eq!(abs, app_data.join(&rel));

        // Todo colisiona → None tras los reintentos.
        assert!(destino_libre(app_data, 7, "doc.pdf", |_| true).is_none());
    }

    #[test]
    fn adjuntar_rechaza_exe_y_acepta_pdf_mayusculas() {
        let (store, app_data, card_id, dir) = fixture_adjunto();

        // .exe: rechazado por allowlist ANTES de crear nada en disco.
        let exe = dir.path().join("programa.exe");
        fs::write(&exe, b"MZ-falso").unwrap();
        let err = adjuntar_archivo(&store, &app_data, card_id, &exe).unwrap_err();
        assert_eq!(err.codigo, "INVALID_FILE_TYPE");
        assert!(store.list_attachments(card_id).unwrap().is_empty());
        assert!(
            !app_data.exists(),
            "sin directorios creados para tipos rechazados"
        );

        // Extensión en mayúsculas: permitida (case-insensitive).
        let pdf = dir.path().join("CONTRATO.PDF");
        fs::write(&pdf, b"%PDF-x").unwrap();
        let att = adjuntar_archivo(&store, &app_data, card_id, &pdf).unwrap();
        assert_eq!(att.nombre_local, "CONTRATO.PDF");
        assert_eq!(store.list_attachments(card_id).unwrap().len(), 1);
    }

    #[test]
    fn resolver_adjunto_forma_estricta() {
        let (store, app_data, card_id, dir) = fixture_adjunto();
        let otra = store
            .create_card("OCID-OTRA", "Otra", None, "interesado", "", "")
            .unwrap();
        let origen = dir.path().join("doc.pdf");
        fs::write(&origen, b"contenido").unwrap();
        let att = adjuntar_archivo(&store, &app_data, card_id, &origen).unwrap();
        assert!(resolver_adjunto(&app_data, &att).is_ok());

        let base = Attachment {
            id: att.id,
            card_id,
            nombre_local: "x.pdf".to_string(),
            ruta_relativa: String::new(),
            tamano: 1,
        };
        let con_ruta = |ruta: &str| Attachment {
            ruta_relativa: ruta.to_string(),
            ..base.clone()
        };
        let es_invalido = |a: &Attachment| {
            let err = resolver_adjunto(&app_data, a).unwrap_err();
            assert_eq!(err.codigo, "INVALID_ATTACHMENT");
        };

        // Archivo real bajo OTRA tarjeta: la forma no calza con card_id.
        let dir_otra = app_data.join("attachments").join(otra.id.to_string());
        fs::create_dir_all(&dir_otra).unwrap();
        fs::write(dir_otra.join("x.pdf"), b"ajeno").unwrap();
        es_invalido(&con_ruta(&format!("attachments/{}/x.pdf", otra.id)));

        // Solo "attachments" o "attachments/<card>" (directorios): forma inválida.
        es_invalido(&con_ruta("attachments"));
        es_invalido(&con_ruta(&format!("attachments/{card_id}")));

        // 4 componentes (subcarpeta): inválido aunque el archivo exista.
        let sub = app_data
            .join("attachments")
            .join(card_id.to_string())
            .join("sub");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("x.pdf"), b"anidado").unwrap();
        es_invalido(&con_ruta(&format!("attachments/{card_id}/sub/x.pdf")));

        // 3 componentes pero el tercero es un DIRECTORIO: no es archivo.
        let carpeta = app_data
            .join("attachments")
            .join(card_id.to_string())
            .join("carpeta");
        fs::create_dir_all(&carpeta).unwrap();
        es_invalido(&con_ruta(&format!("attachments/{card_id}/carpeta")));
    }

    #[test]
    fn resolver_adjunto_rechaza_exe_aunque_exista() {
        // SEC-1: una fila plantada con extensión ejecutable se rechaza en
        // el resolver aunque el archivo exista bajo attachments/<card>/.
        let (_store, app_data, card_id, _dir) = fixture_adjunto();
        let dir_card = app_data.join("attachments").join(card_id.to_string());
        fs::create_dir_all(&dir_card).unwrap();
        fs::write(dir_card.join("x.exe"), b"MZ-falso").unwrap();
        let plantado = Attachment {
            id: 99,
            card_id,
            nombre_local: "x.exe".to_string(),
            ruta_relativa: format!("attachments/{card_id}/x.exe"),
            tamano: 7,
        };
        let err = resolver_adjunto(&app_data, &plantado).unwrap_err();
        assert_eq!(err.codigo, "INVALID_ATTACHMENT");
    }

    #[test]
    fn validar_destino_export_casos() {
        let dir = tempfile::tempdir().unwrap();
        let app_data = dir.path().join("app");
        fs::create_dir_all(app_data.join("attachments")).unwrap();
        let salida = dir.path().join("salida");
        fs::create_dir_all(&salida).unwrap();
        let es_invalido = |destino: &Path| {
            let err = validar_destino_export(destino, &app_data).unwrap_err();
            assert_eq!(err.codigo, "INVALID_DESTINATION", "destino: {destino:?}");
        };

        // Extensión distinta de .zip.
        es_invalido(&salida.join("respaldo.txt"));
        // Padre inexistente (no se crea).
        es_invalido(&dir.path().join("no-existe").join("respaldo.zip"));
        // La BD viva y el marcador jamás son destino.
        es_invalido(&app_data.join("compraspublicasec.sqlite3"));
        es_invalido(&app_data.join("pending-import.json"));
        // Dentro de attachments/ o del staging de importación.
        es_invalido(&app_data.join("attachments").join("respaldo.zip"));
        es_invalido(
            &app_data
                .join("imports-staging")
                .join("123")
                .join("respaldo.zip"),
        );
        // Nombres de copias preimportación.
        es_invalido(&salida.join("compraspublicasec-preimport-123.zip"));
        es_invalido(&salida.join("attachments-preimport-123.zip"));

        // Destino válido: padre existente + .zip → ruta normalizada.
        let ok = validar_destino_export(&salida.join("respaldo.ZIP"), &app_data).unwrap();
        let esperado = fs::canonicalize(&salida).unwrap().join("respaldo.ZIP");
        assert_eq!(ok, esperado);

        // Symlink como componente final: rechazado si el SO permite
        // crearlo en el entorno de test (puede requerir privilegio).
        let real = salida.join("real.zip");
        fs::write(&real, b"zip-valido").unwrap();
        let enlace = salida.join("enlace.zip");
        #[cfg(windows)]
        let creado = std::os::windows::fs::symlink_file(&real, &enlace);
        #[cfg(not(windows))]
        let creado = std::os::unix::fs::symlink(&real, &enlace);
        match creado {
            Ok(()) => es_invalido(&enlace),
            Err(e) => {
                eprintln!("symlink no creable en este entorno (salto registrado): {e}");
            }
        }
    }
}
