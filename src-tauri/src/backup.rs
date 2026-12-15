//! Respaldos locales: exportar (ZIP con BD + adjuntos bajo lock del store),
//! importar (validado por hashes y dejado EN STAGING: se aplica al próximo
//! arranque, jamás se reemplaza la BD viva) y aplicar el pendiente al inicio.
//!
//! Invioable en esta capa: ninguna validación abre la BD viva; la
//! importación solo escribe en `imports-staging/<id>` + marcador
//! `pending-import.json`.

use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::commands::{
    CommandError, error_store_para_frontend, forma_ruta_adjunto, resolver_adjunto,
    validar_ruta_relativa,
};
use crate::store::Store;

const MANIFEST_NOMBRE: &str = "manifest.json";
const DB_NOMBRE: &str = "licitaec.sqlite3";
const APP_ID: &str = "licitaec-escritorio";
const VERSION_SOPORTADA: u32 = 1;
/// Tope de bytes SIN comprimir sumados de todas las entradas del ZIP.
const MAX_ZIP_BYTES: u64 = 500_000_000;
/// Tope de entradas del ZIP (y de adjuntos listados en el manifiesto).
const MAX_ENTRADAS: usize = 10_000;
/// Tope de filas por tabla en la BD importada.
const MAX_FILAS_TABLA: i64 = 100_000;
/// Tope para leer el manifiesto en memoria (1 MB).
const MAX_MANIFIESTO_BYTES: usize = 1_000_000;
/// Tablas permitidas en la BD importada (las 6 de la app).
const TABLAS_PERMITIDAS: [&str; 6] = [
    "settings",
    "user_cpcs",
    "alerts",
    "pipeline_cards",
    "attachments",
    "search_cache",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DbEntry {
    pub archivo: String,
    pub sha256: String,
    pub tamano: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdjuntoEntry {
    pub ruta_relativa: String,
    pub nombre_local: String,
    pub tamano: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    pub creada_en: String,
    pub app: String,
    pub db: DbEntry,
    pub adjuntos: Vec<AdjuntoEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportOutcome {
    pub adjuntos_incluidos: usize,
    pub adjuntos_omitidos: usize,
    pub tamano_zip: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportOutcome {
    pub creado_en: String,
    pub adjuntos: usize,
    pub tarjetas: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingImport {
    pub staging: String,
    pub creado_en: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ApplyResult {
    Ninguno,
    Aplicado,
    Error(String),
}

fn error(codigo: &str, mensaje: &str) -> CommandError {
    CommandError {
        codigo: codigo.to_string(),
        mensaje: mensaje.to_string(),
    }
}

/// Error genérico de respaldo inválido (mensajes estáticos, sin ecos).
fn invalido() -> CommandError {
    error(
        "INVALID_BACKUP",
        "Este archivo no es un respaldo válido de LicitaEC Escritorio.",
    )
}

fn invalido_con_mensaje(mensaje: &str) -> CommandError {
    error("INVALID_BACKUP", mensaje)
}

fn error_local() -> CommandError {
    error("LOCAL_ERROR", "Error al guardar o leer los datos locales.")
}

fn nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// SHA-256 de un archivo en streaming (chunks de 64 KiB), hex en minúsculas.
fn sha256_archivo(ruta: &Path) -> Result<String, CommandError> {
    let mut archivo = fs::File::open(ruta).map_err(|_| error_local())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let leidos = archivo.read(&mut buf).map_err(|_| error_local())?;
        if leidos == 0 {
            break;
        }
        hasher.update(&buf[..leidos]);
    }
    Ok(hex_hasher(hasher))
}

fn hex_hasher(hasher: Sha256) -> String {
    let mut salida = String::with_capacity(64);
    for byte in hasher.finalize() {
        salida.push_str(&format!("{byte:02x}"));
    }
    salida
}

/// Guardia de limpieza: al salir del scope borra el directorio (best effort).
struct GuardDir(PathBuf);

impl Drop for GuardDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Escribe un archivo del staging como entrada del ZIP (nombre POSIX).
fn escribir_entrada_zip(
    writer: &mut ZipWriter<fs::File>,
    nombre_posix: &str,
    ruta_archivo: &Path,
) -> Result<(), CommandError> {
    let opciones = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer
        .start_file(nombre_posix, opciones)
        .map_err(|_| error_local())?;
    let mut origen = fs::File::open(ruta_archivo).map_err(|_| error_local())?;
    std::io::copy(&mut origen, writer).map_err(|_| error_local())?;
    Ok(())
}

/// Exporta un respaldo ZIP. EL LLAMADOR DEBE MANTENER el lock del store
/// durante toda la llamada (snapshot consistente vía `VACUUM INTO`).
pub fn exportar(
    store: &Store,
    app_data: &Path,
    destino_zip: &Path,
) -> Result<ExportOutcome, CommandError> {
    // (a) Directorio temporal único; la guardia lo borra en TODO retorno.
    let staging = std::env::temp_dir().join(format!(
        "licitaec-backup-{}-{}",
        std::process::id(),
        nanos()
    ));
    fs::create_dir_all(&staging).map_err(|_| error_local())?;
    let _guardia = GuardDir(staging.clone());

    // (b) Snapshot consistente de la BD (el lock lo mantiene el llamador).
    let staging_db = staging.join(DB_NOMBRE);
    store
        .vacuum_into(&staging_db)
        .map_err(error_store_para_frontend)?;

    // (c) Adjuntos: solo los que resuelve `resolver_adjunto` (forma estricta
    // + contención canónica); el resto se omite y se cuenta. Jamás se hace
    // glob del directorio: la fuente de verdad son las filas de la BD.
    let filas = store
        .list_all_attachments()
        .map_err(error_store_para_frontend)?;
    let mut omitidos: usize = 0;
    let mut adjuntos: Vec<AdjuntoEntry> = Vec::new();
    for fila in &filas {
        let abs = match resolver_adjunto(app_data, fila) {
            Ok(abs) => abs,
            Err(_) => {
                omitidos += 1;
                continue;
            }
        };
        let rel_path = match validar_ruta_relativa(&fila.ruta_relativa) {
            Ok(p) => p,
            Err(_) => {
                omitidos += 1;
                continue;
            }
        };
        let destino = staging.join(&rel_path);
        if let Some(padre) = destino.parent() {
            if fs::create_dir_all(padre).is_err() {
                omitidos += 1;
                continue;
            }
        }
        if fs::copy(&abs, &destino).is_err() {
            omitidos += 1;
            continue;
        }
        let (tamano, sha256) = match (
            fs::metadata(&destino).map(|m| m.len()),
            sha256_archivo(&destino),
        ) {
            (Ok(t), Ok(s)) => (t, s),
            _ => {
                omitidos += 1;
                continue;
            }
        };
        adjuntos.push(AdjuntoEntry {
            ruta_relativa: fila.ruta_relativa.clone(),
            nombre_local: fila.nombre_local.clone(),
            tamano,
            sha256,
        });
    }
    adjuntos.sort_by(|a, b| a.ruta_relativa.cmp(&b.ruta_relativa));

    // (d) Manifiesto con hashes del staging (la copia exacta que irá al ZIP).
    let manifiesto = Manifest {
        version: VERSION_SOPORTADA,
        creada_en: chrono::Utc::now().to_rfc3339(),
        app: APP_ID.to_string(),
        db: DbEntry {
            archivo: DB_NOMBRE.to_string(),
            sha256: sha256_archivo(&staging_db)?,
            tamano: fs::metadata(&staging_db).map_err(|_| error_local())?.len(),
        },
        adjuntos,
    };

    // (e) ZIP: BD primero, adjuntos después, manifiesto al final.
    if let Some(padre) = destino_zip.parent() {
        if !padre.as_os_str().is_empty() {
            fs::create_dir_all(padre).map_err(|_| error_local())?;
        }
    }
    let archivo_zip = fs::File::create(destino_zip).map_err(|_| error_local())?;
    let incluidos = manifiesto.adjuntos.len();
    {
        let mut writer = ZipWriter::new(archivo_zip);
        escribir_entrada_zip(&mut writer, DB_NOMBRE, &staging_db)?;
        for adjunto in &manifiesto.adjuntos {
            let rel_path =
                validar_ruta_relativa(&adjunto.ruta_relativa).map_err(|_| error_local())?;
            // Nombre de entrada POSIX (las rutas guardadas ya usan `/`).
            let nombre_posix = adjunto.ruta_relativa.replace('\\', "/");
            escribir_entrada_zip(&mut writer, &nombre_posix, &staging.join(rel_path))?;
        }
        let opciones = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        writer
            .start_file(MANIFEST_NOMBRE, opciones)
            .map_err(|_| error_local())?;
        let texto = serde_json::to_string_pretty(&manifiesto).map_err(|_| error_local())?;
        writer
            .write_all(texto.as_bytes())
            .map_err(|_| error_local())?;
        writer.finish().map_err(|_| error_local())?;
    }

    // (f) La guardia borra el staging al salir del scope.
    let tamano_zip = fs::metadata(destino_zip).map_err(|_| error_local())?.len();
    Ok(ExportOutcome {
        adjuntos_incluidos: incluidos,
        adjuntos_omitidos: omitidos,
        tamano_zip,
    })
}

/// Extrae UNA entrada del ZIP a `destino` en streaming, abortando si supera
/// `max_bytes`. Devuelve (bytes escritos, sha256 hex). Error → INVALID_BACKUP.
fn extraer_entrada_limitada(
    entrada: &mut impl Read,
    destino: &Path,
    max_bytes: u64,
) -> Result<(u64, String), CommandError> {
    if let Some(padre) = destino.parent() {
        fs::create_dir_all(padre).map_err(|_| invalido())?;
    }
    let mut salida = fs::File::create(destino).map_err(|_| invalido())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut escritos: u64 = 0;
    loop {
        let leidos = entrada.read(&mut buf).map_err(|_| invalido())?;
        if leidos == 0 {
            break;
        }
        escritos += leidos as u64;
        if escritos > max_bytes {
            return Err(invalido());
        }
        hasher.update(&buf[..leidos]);
        salida.write_all(&buf[..leidos]).map_err(|_| invalido())?;
    }
    Ok((escritos, hex_hasher(hasher)))
}

/// Lee el manifiesto desde la entrada `manifest.json` (en memoria, con tope).
fn leer_manifiesto(archive: &mut ZipArchive<fs::File>) -> Result<Manifest, CommandError> {
    let mut entrada = archive
        .by_name(MANIFEST_NOMBRE)
        .map_err(|_| invalido_con_mensaje("El respaldo no contiene el manifiesto."))?;
    let mut buf: Vec<u8> = Vec::new();
    // take(tope + 1): si hay un byte más, el manifiesto excede el tope.
    entrada
        .by_ref()
        .take((MAX_MANIFIESTO_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|_| invalido())?;
    if buf.len() > MAX_MANIFIESTO_BYTES {
        return Err(invalido());
    }
    serde_json::from_slice::<Manifest>(&buf).map_err(|_| invalido())
}

/// Validaciones de la BD ya extraída en staging (sin `Store::open_en`, que
/// enmascararía una BD ajena creando tablas): quick_check, objetos
/// permitidos, FKs, conteos y pareo estricto filas↔manifiesto.
/// Devuelve el conteo de tarjetas (`pipeline_cards`).
fn validar_bd_staged(ruta_db: &Path, manifiesto: &Manifest) -> Result<usize, CommandError> {
    let conn = rusqlite::Connection::open(ruta_db).map_err(|_| invalido())?;

    // quick_check: al menos una fila y TODAS deben ser "ok".
    {
        let mut stmt = conn.prepare("PRAGMA quick_check").map_err(|_| invalido())?;
        let mut filas = stmt.query([]).map_err(|_| invalido())?;
        let mut alguna = false;
        while let Some(fila) = filas.next().map_err(|_| invalido())? {
            alguna = true;
            let texto: String = fila.get(0).map_err(|_| invalido())?;
            if texto != "ok" {
                return Err(invalido());
            }
        }
        if !alguna {
            return Err(invalido());
        }
    }

    // Objetos del esquema: solo las 6 tablas (índices automáticos de
    // UNIQUE y sqlite_sequence se toleran). Vistas/triggers/otras tablas
    // o índices creados a mano → respaldo inválido.
    {
        let mut stmt = conn
            .prepare("SELECT type, name FROM sqlite_master")
            .map_err(|_| invalido())?;
        let mut filas = stmt.query([]).map_err(|_| invalido())?;
        while let Some(fila) = filas.next().map_err(|_| invalido())? {
            let tipo: String = fila.get(0).map_err(|_| invalido())?;
            let nombre: String = fila.get(1).map_err(|_| invalido())?;
            let permitido = match tipo.as_str() {
                "table" => {
                    TABLAS_PERMITIDAS.contains(&nombre.as_str()) || nombre == "sqlite_sequence"
                }
                "index" => nombre.starts_with("sqlite_autoindex_"),
                _ => false,
            };
            if !permitido {
                return Err(invalido());
            }
        }
    }

    // Integridad referencial: cero violaciones.
    {
        let mut stmt = conn
            .prepare("PRAGMA foreign_key_check")
            .map_err(|_| invalido())?;
        let mut filas = stmt.query([]).map_err(|_| invalido())?;
        if filas.next().map_err(|_| invalido())?.is_some() {
            return Err(invalido());
        }
    }

    // Conteos por tabla (nombres constantes, sin interpolación de entrada).
    let mut tarjetas: usize = 0;
    for tabla in TABLAS_PERMITIDAS {
        let conteo: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {tabla}"), [], |f| f.get(0))
            .map_err(|_| invalido())?;
        if conteo > MAX_FILAS_TABLA {
            return Err(invalido());
        }
        if tabla == "pipeline_cards" {
            tarjetas = conteo.max(0) as usize;
        }
    }

    // Tarjetas existentes (para juzgar filas de adjuntos).
    let ids_tarjetas: HashSet<i64> = {
        let mut stmt = conn
            .prepare("SELECT id FROM pipeline_cards")
            .map_err(|_| invalido())?;
        let mut filas = stmt.query([]).map_err(|_| invalido())?;
        let mut ids = HashSet::new();
        while let Some(fila) = filas.next().map_err(|_| invalido())? {
            ids.insert(fila.get::<_, i64>(0).map_err(|_| invalido())?);
        }
        ids
    };

    // Filas de adjuntos: las de forma estricta + tarjeta existente deben
    // tener su archivo en el manifiesto; las demás se aceptan como
    // omitidas de importación (el resolver fallará cerrado al abrirlas).
    // Y toda entrada del manifiesto debe tener su fila válida (pareo
    // estricto: un par manipulado se rechaza entero).
    let rutas_validas: HashSet<String> = {
        let mut stmt = conn
            .prepare("SELECT card_id, ruta_relativa FROM attachments")
            .map_err(|_| invalido())?;
        let mut filas = stmt.query([]).map_err(|_| invalido())?;
        let mut validas = HashSet::new();
        while let Some(fila) = filas.next().map_err(|_| invalido())? {
            let card_id: i64 = fila.get(0).map_err(|_| invalido())?;
            let ruta: String = fila.get(1).map_err(|_| invalido())?;
            if let Ok((card_ruta, _)) = forma_ruta_adjunto(&ruta) {
                if card_ruta == card_id && ids_tarjetas.contains(&card_id) {
                    validas.insert(ruta);
                }
            }
        }
        validas
    };
    let rutas_manifiesto: HashSet<&str> = manifiesto
        .adjuntos
        .iter()
        .map(|a| a.ruta_relativa.as_str())
        .collect();
    for ruta in &rutas_validas {
        if !rutas_manifiesto.contains(ruta.as_str()) {
            return Err(invalido());
        }
    }
    for ruta in &rutas_manifiesto {
        if !rutas_validas.contains(*ruta) {
            return Err(invalido());
        }
    }

    Ok(tarjetas)
}

/// Extrae BD + adjuntos a `staging_root` verificando hashes/tamaños contra
/// el manifiesto, y valida la BD extraída. Error → INVALID_BACKUP (el
/// llamador borra el staging).
fn extraer_y_validar(
    archive: &mut ZipArchive<fs::File>,
    manifiesto: &Manifest,
    staging_root: &Path,
) -> Result<ImportOutcome, CommandError> {
    // BD (tope: tamaño del manifiesto; +1 lo detecta extraer_* al exceder).
    let staging_db = staging_root.join(DB_NOMBRE);
    {
        let mut entrada = archive.by_name(DB_NOMBRE).map_err(|_| invalido())?;
        let (tamano, sha256) =
            extraer_entrada_limitada(&mut entrada, &staging_db, manifiesto.db.tamano)?;
        if tamano != manifiesto.db.tamano || sha256 != manifiesto.db.sha256 {
            return Err(invalido());
        }
    }

    // Adjuntos del manifiesto (pareo con el ZIP ya verificado por el llamador).
    for adjunto in &manifiesto.adjuntos {
        let rel_path = validar_ruta_relativa(&adjunto.ruta_relativa).map_err(|_| invalido())?;
        let destino = staging_root.join(&rel_path);
        let mut entrada = archive
            .by_name(&adjunto.ruta_relativa)
            .map_err(|_| invalido())?;
        let (tamano, sha256) = extraer_entrada_limitada(&mut entrada, &destino, adjunto.tamano)?;
        if tamano != adjunto.tamano || sha256 != adjunto.sha256 {
            return Err(invalido());
        }
    }

    let tarjetas = validar_bd_staged(&staging_db, manifiesto)?;
    Ok(ImportOutcome {
        creado_en: manifiesto.creada_en.clone(),
        adjuntos: manifiesto.adjuntos.len(),
        tarjetas,
    })
}

/// Valida un ZIP de respaldo e instala su contenido en staging (Fase A: la
/// BD viva NO se toca). En éxito deja `pending-import.json`; en cualquier
/// error elimina el staging creado y no escribe marcador.
pub fn validar_e_instalar_staging(
    zip_path: &Path,
    app_data: &Path,
) -> Result<ImportOutcome, CommandError> {
    let archivo = fs::File::open(zip_path).map_err(|_| invalido())?;
    let mut archive = ZipArchive::new(archivo).map_err(|_| invalido())?;

    // (a) Entradas: cantidad, tamaño total, traversal, symlinks y clase.
    let total = archive.len();
    if total > MAX_ENTRADAS {
        return Err(invalido());
    }
    let mut nombres: Vec<String> = Vec::with_capacity(total);
    let mut vistos: HashSet<String> = HashSet::new();
    let mut suma_sin_comprimir: u64 = 0;
    for i in 0..total {
        let entrada = archive.by_index(i).map_err(|_| invalido())?;
        if entrada.is_dir() {
            return Err(invalido());
        }
        let encerrado = entrada.enclosed_name().ok_or_else(invalido)?;
        // Symlink por modo Unix (redundante con is_symlink a propósito).
        if entrada.is_symlink() {
            return Err(invalido());
        }
        if let Some(modo) = entrada.unix_mode() {
            if modo & 0o170000 == 0o120000 {
                return Err(invalido());
            }
        }
        suma_sin_comprimir += entrada.size();
        if suma_sin_comprimir > MAX_ZIP_BYTES {
            return Err(invalido_con_mensaje(
                "El respaldo es demasiado grande para restaurarlo.",
            ));
        }
        // Nombre POSIX normalizado (en Windows enclosed_name usa `\`).
        let nombre = encerrado.to_string_lossy().replace('\\', "/");
        let clasifica =
            nombre == MANIFEST_NOMBRE || nombre == DB_NOMBRE || forma_ruta_adjunto(&nombre).is_ok();
        if !clasifica {
            return Err(invalido());
        }
        if !vistos.insert(nombre.clone()) {
            return Err(invalido());
        }
        nombres.push(nombre);
    }

    // (b) Manifiesto (en memoria, con tope) y sus invariantes.
    let manifiesto = leer_manifiesto(&mut archive)?;
    if manifiesto.version > VERSION_SOPORTADA {
        return Err(error(
            "INVALID_BACKUP_VERSION",
            "Este respaldo es de una versión más nueva y no se puede restaurar con esta app.",
        ));
    }
    if manifiesto.version != VERSION_SOPORTADA
        || manifiesto.app != APP_ID
        || manifiesto.db.archivo != DB_NOMBRE
        || manifiesto.adjuntos.len() > MAX_ENTRADAS
    {
        return Err(invalido());
    }
    let mut rutas_manifiesto: HashSet<String> = HashSet::new();
    for adjunto in &manifiesto.adjuntos {
        if forma_ruta_adjunto(&adjunto.ruta_relativa).is_err()
            || !rutas_manifiesto.insert(adjunto.ruta_relativa.clone())
        {
            return Err(invalido());
        }
    }
    // Pareo estricto ZIP↔manifiesto: mismos adjuntos, ni uno más ni uno menos.
    if !nombres.iter().any(|n| n == DB_NOMBRE) {
        return Err(invalido());
    }
    let rutas_zip: HashSet<String> = nombres
        .iter()
        .filter(|n| n.starts_with("attachments/"))
        .cloned()
        .collect();
    if rutas_zip != rutas_manifiesto {
        return Err(invalido());
    }

    // Pendiente anterior: SOLO se captura su id de staging. No se borra
    // nada todavía: si el ZIP nuevo falla en cualquier paso posterior
    // (hashes, validación de BD, escritura del marcador), el pendiente
    // previo —ya validado— debe sobrevivir intacto. Su staging se elimina
    // recién DESPUÉS de que el marcador nuevo quedó instalado (rename).
    let marcador = app_data.join("pending-import.json");
    let previo_staging: Option<String> = fs::read_to_string(&marcador)
        .ok()
        .and_then(|texto| serde_json::from_str::<PendingImport>(&texto).ok())
        .filter(|previo| es_componente_simple(&previo.staging))
        .map(|previo| previo.staging);

    // (c) Staging nuevo: extraer + verificar hashes + validar la BD.
    let id_staging = format!("{}", nanos());
    let staging_root = app_data.join("imports-staging").join(&id_staging);
    fs::create_dir_all(&staging_root).map_err(|_| error_local())?;
    let resultado = extraer_y_validar(&mut archive, &manifiesto, &staging_root);
    let outcome = match resultado {
        Ok(o) => o,
        Err(e) => {
            let _ = fs::remove_dir_all(&staging_root);
            return Err(e);
        }
    };

    // (e) Marcador atómico (tmp + rename): solo tras validar todo.
    let pendiente = PendingImport {
        staging: id_staging.clone(),
        creado_en: manifiesto.creada_en.clone(),
    };
    let tmp = app_data.join("pending-import.json.tmp");
    let tmp_ok = fs::write(
        &tmp,
        serde_json::to_string(&pendiente).map_err(|_| error_local())?,
    )
    .and_then(|()| fs::rename(&tmp, &marcador));
    if tmp_ok.is_err() {
        // Falla al instalar el marcador: se limpia SOLO lo nuevo (tmp y el
        // staging recién creado); el marcador y staging previos quedan
        // intactos (el rename no ocurrió o no reemplazó).
        let _ = fs::remove_file(&tmp);
        let _ = fs::remove_dir_all(&staging_root);
        return Err(error_local());
    }

    // Recién con el marcador nuevo EN SU LUGAR se retira el staging del
    // pendiente anterior (best effort: un huérfano aquí es inofensivo).
    if let Some(previo) = &previo_staging {
        if *previo != id_staging {
            let _ = fs::remove_dir_all(app_data.join("imports-staging").join(previo));
        }
    }
    Ok(outcome)
}

/// ¿Es un solo componente normal (sin separadores ni `..`)? Para nombres de
/// staging del marcador (jamás una ruta construida desde entrada externa).
fn es_componente_simple(nombre: &str) -> bool {
    if nombre.is_empty() || nombre.contains('/') || nombre.contains('\\') {
        return false;
    }
    let mut componentes = Path::new(nombre).components();
    matches!(componentes.next(), Some(Component::Normal(_))) && componentes.next().is_none()
}

/// Aplica la importación pendiente (si hay marcador) ANTES de abrir la BD
/// viva; lo invoca el setup de `lib.rs` antes de crear `AppState`. Devuelve
/// `Error` sin tocar nada si el marcador/staging no validan (el llamador
/// pone el marcador en cuarentena). No revalida hashes: se validaron al
/// importar y el staging es privado de la app.
///
/// Intercambio con rollback: la BD viva pasa a `licitaec-preimport-<n>.sqlite3`
/// y `attachments/` a `attachments-preimport-<n>` (copias conservadas); si un
/// rename falla a mitad, se intenta volver todo atrás.
pub fn aplicar_pendiente(app_data: &Path) -> ApplyResult {
    let marcador = app_data.join("pending-import.json");
    if !marcador.exists() {
        return ApplyResult::Ninguno;
    }
    let texto = match fs::read_to_string(&marcador) {
        Ok(t) => t,
        Err(_) => {
            return ApplyResult::Error(
                "No se pudo leer el marcador de la importación pendiente.".to_string(),
            );
        }
    };
    let pendiente: PendingImport = match serde_json::from_str(&texto) {
        Ok(p) => p,
        Err(_) => {
            return ApplyResult::Error(
                "El marcador de la importación pendiente no es válido; se conserva la información actual."
                    .to_string(),
            );
        }
    };
    if !es_componente_simple(&pendiente.staging) {
        return ApplyResult::Error(
            "El marcador de la importación pendiente no es válido; se conserva la información actual."
                .to_string(),
        );
    }
    let staging_dir = app_data.join("imports-staging").join(&pendiente.staging);
    let staged_db = staging_dir.join(DB_NOMBRE);
    if !staged_db.is_file() {
        return ApplyResult::Error(
            "No se encontró la copia de la importación pendiente; se conserva la información actual."
                .to_string(),
        );
    }
    let staged_atts = staging_dir.join("attachments");
    let live_db = app_data.join(DB_NOMBRE);
    let live_atts = app_data.join("attachments");
    let sufijo = nanos();
    let backup_db = app_data.join(format!("licitaec-preimport-{sufijo}.sqlite3"));
    let backup_atts = app_data.join(format!("attachments-preimport-{sufijo}"));

    let mut movio_db = false;
    let mut movio_atts = false;
    let mut puso_db = false;
    let mut puso_atts = false;

    let mut paso: Result<(), ()> = Ok(());
    if live_db.exists() && !movio_db {
        paso = fs::rename(&live_db, &backup_db).map_err(|_| ());
        if paso.is_ok() {
            movio_db = true;
        }
    }
    if paso.is_ok() && live_atts.exists() {
        paso = fs::rename(&live_atts, &backup_atts).map_err(|_| ());
        if paso.is_ok() {
            movio_atts = true;
        }
    }
    if paso.is_ok() {
        paso = fs::rename(&staged_db, &live_db).map_err(|_| ());
        if paso.is_ok() {
            puso_db = true;
        }
    }
    if paso.is_ok() && staged_atts.exists() {
        paso = fs::rename(&staged_atts, &live_atts).map_err(|_| ());
        if paso.is_ok() {
            puso_atts = true;
        }
    }

    if paso.is_err() {
        // Rollback best-effort: fuera lo nuevo, de vuelta las copias previas.
        if puso_db {
            let _ = fs::remove_file(&live_db);
        }
        if puso_atts {
            let _ = fs::remove_dir_all(&live_atts);
        }
        if movio_db {
            let _ = fs::rename(&backup_db, &live_db);
        }
        if movio_atts {
            let _ = fs::rename(&backup_atts, &live_atts);
        }
        return ApplyResult::Error(
            "No se pudo aplicar la importación pendiente; se conserva la información actual."
                .to_string(),
        );
    }

    let _ = fs::remove_dir_all(&staging_dir);
    let _ = fs::remove_file(&marcador);
    ApplyResult::Aplicado
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    use zip::write::SimpleFileOptions;
    use zip::{ZipArchive, ZipWriter};

    const CONTENIDO_ADJUNTO: &[u8] = b"contenido adjunto de prueba";

    /// Crea un app_data con BD (1 tarjeta) + archivo adjunto real + fila.
    /// Devuelve (app_data, card_id, ruta_relativa).
    fn crear_app_data(dir: &tempfile::TempDir, titulo: &str) -> (PathBuf, i64, String) {
        let app_data = dir.path().join("app-data");
        let store = Store::open_en(&app_data.join(DB_NOMBRE)).unwrap();
        let card = store
            .create_card("OCID-RESPALDO", titulo, None, "interesado", "", "")
            .unwrap();
        let ruta_relativa = format!("attachments/{}/123-doc.txt", card.id);
        let destino = app_data.join(&ruta_relativa);
        fs::create_dir_all(destino.parent().unwrap()).unwrap();
        fs::write(&destino, CONTENIDO_ADJUNTO).unwrap();
        store
            .add_attachment(
                card.id,
                "doc.txt",
                &ruta_relativa,
                CONTENIDO_ADJUNTO.len() as i64,
            )
            .unwrap();
        (app_data, card.id, ruta_relativa)
    }

    fn nombres_zip(ruta: &Path) -> Vec<String> {
        let file = fs::File::open(ruta).unwrap();
        let mut archive = ZipArchive::new(file).unwrap();
        let mut nombres = Vec::new();
        for i in 0..archive.len() {
            let entry = archive.by_index(i).unwrap();
            nombres.push(entry.name().to_string());
        }
        nombres
    }

    fn entrada_texto(ruta: &Path, nombre: &str) -> String {
        let file = fs::File::open(ruta).unwrap();
        let mut archive = ZipArchive::new(file).unwrap();
        let mut entry = archive.by_name(nombre).unwrap();
        let mut texto = String::new();
        std::io::Read::read_to_string(&mut entry, &mut texto).unwrap();
        texto
    }

    /// Escribe un ZIP con las entradas dadas. Devuelve Err si zip-rs rechaza
    /// algún nombre (p. ej. traversal) — el test de traversal lo contempla.
    fn escribir_zip(ruta: &Path, entradas: &[(&str, &[u8])]) -> Result<(), String> {
        let file = fs::File::create(ruta).map_err(|e| e.to_string())?;
        let mut writer = ZipWriter::new(file);
        let opciones = SimpleFileOptions::default();
        for (nombre, contenido) in entradas {
            writer
                .start_file(*nombre, opciones)
                .map_err(|e| e.to_string())?;
            writer.write_all(contenido).map_err(|e| e.to_string())?;
        }
        writer.finish().map_err(|e| e.to_string())?;
        Ok(())
    }

    fn manifest_json(version: u32, sha_db: &str, tamano_db: u64) -> String {
        serde_json::to_string(&Manifest {
            version,
            creada_en: "2026-12-15T00:00:00Z".to_string(),
            app: APP_ID.to_string(),
            db: DbEntry {
                archivo: DB_NOMBRE.to_string(),
                sha256: sha_db.to_string(),
                tamano: tamano_db,
            },
            adjuntos: Vec::new(),
        })
        .unwrap()
    }

    #[test]
    fn roundtrip_export_import_aplica_al_reiniciar() {
        let dir1 = tempfile::tempdir().unwrap();
        let (app_data1, _card1, ruta_relativa) = crear_app_data(&dir1, "Tarjeta original");
        let store1 = Store::open_en(&app_data1.join(DB_NOMBRE)).unwrap();
        let zip_path = dir1.path().join("respaldo.zip");

        let outcome = exportar(&store1, &app_data1, &zip_path).unwrap();
        assert_eq!(outcome.adjuntos_incluidos, 1);
        assert_eq!(outcome.adjuntos_omitidos, 0);
        assert!(outcome.tamano_zip > 0);

        let nombres = nombres_zip(&zip_path);
        assert!(
            nombres.contains(&MANIFEST_NOMBRE.to_string()),
            "{nombres:?}"
        );
        assert!(nombres.contains(&DB_NOMBRE.to_string()), "{nombres:?}");
        assert!(nombres.contains(&ruta_relativa), "{nombres:?}");
        let manifiesto: Manifest =
            serde_json::from_str(&entrada_texto(&zip_path, MANIFEST_NOMBRE)).unwrap();
        assert_eq!(manifiesto.version, 1);
        assert_eq!(manifiesto.app, APP_ID);
        assert_eq!(manifiesto.adjuntos.len(), 1);
        assert_eq!(manifiesto.adjuntos[0].ruta_relativa, ruta_relativa);

        // app_data2 con una tarjeta DISTINTA ya presente: importar solo deja
        // staged + marcador; la BD viva sigue intacta hasta aplicar.
        let dir2 = tempfile::tempdir().unwrap();
        let (app_data2, _card2, _rel2) = crear_app_data(&dir2, "Tarjeta previa distinta");
        let importado = validar_e_instalar_staging(&zip_path, &app_data2).unwrap();
        assert_eq!(importado.adjuntos, 1);
        assert_eq!(importado.tarjetas, 1);
        assert!(app_data2.join("pending-import.json").is_file());
        {
            let viva = Store::open_en(&app_data2.join(DB_NOMBRE)).unwrap();
            let cards = viva.list_cards().unwrap();
            assert_eq!(cards.len(), 1);
            assert_eq!(cards[0].titulo, "Tarjeta previa distinta");
        }

        // Aplicar (como en el arranque): la BD viva pasa a ser la importada.
        assert_eq!(aplicar_pendiente(&app_data2), ApplyResult::Aplicado);
        assert!(!app_data2.join("pending-import.json").exists());
        {
            let aplicada = Store::open_en(&app_data2.join(DB_NOMBRE)).unwrap();
            let cards = aplicada.list_cards().unwrap();
            assert_eq!(cards.len(), 1);
            assert_eq!(cards[0].titulo, "Tarjeta original");
        }
        // Copia previa conservada y abrible con la tarjeta anterior.
        let previas: Vec<PathBuf> = fs::read_dir(&app_data2)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                    n.starts_with("licitaec-preimport-") && n.ends_with(".sqlite3")
                })
            })
            .collect();
        assert_eq!(previas.len(), 1, "debe quedar la copia previa: {previas:?}");
        {
            let previa = Store::open_en(&previas[0]).unwrap();
            let cards = previa.list_cards().unwrap();
            assert_eq!(cards.len(), 1);
            assert_eq!(cards[0].titulo, "Tarjeta previa distinta");
        }
        // Adjunto restaurado con el contenido exacto.
        let restaurado = app_data2.join(&ruta_relativa);
        assert_eq!(fs::read(&restaurado).unwrap(), CONTENIDO_ADJUNTO);
    }

    #[test]
    fn export_omite_fila_con_ruta_manipulada() {
        let dir = tempfile::tempdir().unwrap();
        let (app_data, card_id, ruta_relativa) = crear_app_data(&dir, "Con fila mala");
        let store = Store::open_en(&app_data.join(DB_NOMBRE)).unwrap();
        store
            .add_attachment(card_id, "evil.txt", "../../evil.txt", 4)
            .unwrap();
        let zip_path = dir.path().join("respaldo.zip");

        let outcome = exportar(&store, &app_data, &zip_path).unwrap();
        assert_eq!(outcome.adjuntos_incluidos, 1);
        assert!(outcome.adjuntos_omitidos >= 1);
        let nombres = nombres_zip(&zip_path);
        assert!(nombres.contains(&ruta_relativa));
        assert!(
            !nombres.iter().any(|n| n.contains("evil")),
            "sin entrada evil: {nombres:?}"
        );
    }

    #[test]
    fn import_rechaza_texto_plano() {
        let dir = tempfile::tempdir().unwrap();
        let (app_data, _, _) = crear_app_data(&dir, "Destino");
        let falso = dir.path().join("falso.zip");
        fs::write(&falso, b"esto no es un zip").unwrap();
        let err = validar_e_instalar_staging(&falso, &app_data).unwrap_err();
        assert_eq!(err.codigo, "INVALID_BACKUP");
        assert!(!app_data.join("pending-import.json").exists());
    }

    #[test]
    fn import_rechaza_sin_manifiesto() {
        let dir = tempfile::tempdir().unwrap();
        let (app_data, _, _) = crear_app_data(&dir, "Destino");
        let zip_path = dir.path().join("sin-manifiesto.zip");
        escribir_zip(&zip_path, &[(DB_NOMBRE, b"bd-falsa")]).unwrap();
        let err = validar_e_instalar_staging(&zip_path, &app_data).unwrap_err();
        assert_eq!(err.codigo, "INVALID_BACKUP");
        assert!(!app_data.join("pending-import.json").exists());
    }

    #[test]
    fn import_rechaza_version_mas_nueva() {
        let dir = tempfile::tempdir().unwrap();
        let (app_data, _, _) = crear_app_data(&dir, "Destino");
        let zip_path = dir.path().join("version2.zip");
        let manifiesto = manifest_json(2, &"00".repeat(32), 9);
        escribir_zip(
            &zip_path,
            &[
                (DB_NOMBRE, b"123456789"),
                (MANIFEST_NOMBRE, manifiesto.as_bytes()),
            ],
        )
        .unwrap();
        let err = validar_e_instalar_staging(&zip_path, &app_data).unwrap_err();
        assert_eq!(err.codigo, "INVALID_BACKUP_VERSION");
        assert!(!app_data.join("pending-import.json").exists());
    }

    #[test]
    fn import_rechaza_sha_no_coincide() {
        let dir = tempfile::tempdir().unwrap();
        let (app_data, _, _) = crear_app_data(&dir, "Destino");
        let zip_path = dir.path().join("sha-mal.zip");
        let manifiesto = manifest_json(1, &"00".repeat(32), 9);
        escribir_zip(
            &zip_path,
            &[
                (DB_NOMBRE, b"123456789"),
                (MANIFEST_NOMBRE, manifiesto.as_bytes()),
            ],
        )
        .unwrap();
        let err = validar_e_instalar_staging(&zip_path, &app_data).unwrap_err();
        assert_eq!(err.codigo, "INVALID_BACKUP");
        assert!(!app_data.join("pending-import.json").exists());
    }

    /// Regresión: un import nuevo que FALLA (sha) no debe destruir un
    /// pendiente ya validado; y el siguiente import exitoso sí lo reemplaza
    /// (marcador nuevo + staging anterior eliminado, solo tras el rename).
    #[test]
    fn import_fallido_conserva_pendiente_previo_y_exito_lo_reemplaza() {
        // Fuente A → ZIP válido, validado en el destino.
        let dir_a = tempfile::tempdir().unwrap();
        let (app_data_a, _, _) = crear_app_data(&dir_a, "Origen A");
        let store_a = Store::open_en(&app_data_a.join(DB_NOMBRE)).unwrap();
        let zip_a = dir_a.path().join("a.zip");
        exportar(&store_a, &app_data_a, &zip_a).unwrap();

        let dir_dest = tempfile::tempdir().unwrap();
        let (app_dest, _, _) = crear_app_data(&dir_dest, "Destino");
        let marcador = app_dest.join("pending-import.json");
        let leer_marcador = |app: &Path| -> PendingImport {
            serde_json::from_str(&fs::read_to_string(app.join("pending-import.json")).unwrap())
                .unwrap()
        };

        validar_e_instalar_staging(&zip_a, &app_dest).unwrap();
        let texto_a = fs::read_to_string(&marcador).unwrap();
        let previo_a = leer_marcador(&app_dest);
        let staging_a = app_dest.join("imports-staging").join(&previo_a.staging);
        assert!(staging_a.is_dir(), "staging A recién validado debe existir");

        // ZIP B con sha corrupto (mismo crafting que el test de sha): debe
        // fallar SIN tocar el marcador ni el staging A.
        let zip_b = dir_dest.path().join("b.zip");
        let manifiesto_b = manifest_json(1, &"00".repeat(32), 9);
        escribir_zip(
            &zip_b,
            &[
                (DB_NOMBRE, b"123456789"),
                (MANIFEST_NOMBRE, manifiesto_b.as_bytes()),
            ],
        )
        .unwrap();
        let err = validar_e_instalar_staging(&zip_b, &app_dest).unwrap_err();
        assert_eq!(err.codigo, "INVALID_BACKUP");
        assert_eq!(
            fs::read_to_string(&marcador).unwrap(),
            texto_a,
            "el marcador previo debe quedar intacto tras un import fallido"
        );
        assert!(
            staging_a.is_dir(),
            "el staging previo debe sobrevivir a un import fallido"
        );

        // Fuente C (contenido distinto) → ZIP válido: reemplaza el
        // pendiente; el staging A se elimina solo tras instalar el nuevo.
        let dir_c = tempfile::tempdir().unwrap();
        let (app_data_c, _, _) = crear_app_data(&dir_c, "Origen C distinto");
        let store_c = Store::open_en(&app_data_c.join(DB_NOMBRE)).unwrap();
        let zip_c = dir_c.path().join("c.zip");
        exportar(&store_c, &app_data_c, &zip_c).unwrap();

        validar_e_instalar_staging(&zip_c, &app_dest).unwrap();
        let previo_c = leer_marcador(&app_dest);
        assert_ne!(previo_c.staging, previo_a.staging);
        let staging_c = app_dest.join("imports-staging").join(&previo_c.staging);
        assert!(staging_c.is_dir(), "staging C debe existir");
        assert!(
            !staging_a.exists(),
            "el staging A debe eliminarse tras reemplazar el pendiente"
        );
    }

    #[test]
    fn import_rechaza_entrada_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let (app_data, _, _) = crear_app_data(&dir, "Destino");
        let zip_path = dir.path().join("traversal.zip");
        // zip-rs puede aceptar el nombre tal cual al escribir; si el writer
        // lo rechaza, el zip no llega a construirse y se reporta aquí.
        match escribir_zip(&zip_path, &[("../evil.txt", b"malo")]) {
            Ok(()) => {
                let err = validar_e_instalar_staging(&zip_path, &app_data).unwrap_err();
                assert_eq!(err.codigo, "INVALID_BACKUP");
            }
            Err(e) => {
                eprintln!("zip-rs rechazó escribir traversal (aceptado por diseño): {e}");
            }
        }
        assert!(!dir.path().join("evil.txt").exists());
        assert!(!app_data.join("pending-import.json").exists());
    }

    #[test]
    fn aplicar_sin_marcador_es_ninguno() {
        let dir = tempfile::tempdir().unwrap();
        let (app_data, _, _) = crear_app_data(&dir, "Sin marcador");
        assert_eq!(aplicar_pendiente(&app_data), ApplyResult::Ninguno);
    }

    #[test]
    fn aplicar_marcador_corrupto_no_toca_la_bd() {
        let dir = tempfile::tempdir().unwrap();
        let (app_data, _, _) = crear_app_data(&dir, "Intacta");
        fs::write(app_data.join("pending-import.json"), b"esto no es json").unwrap();
        match aplicar_pendiente(&app_data) {
            ApplyResult::Error(_) => {}
            otro => panic!("se esperaba Error, llegó {otro:?}"),
        }
        let viva = Store::open_en(&app_data.join(DB_NOMBRE)).unwrap();
        let cards = viva.list_cards().unwrap();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].titulo, "Intacta");
    }

    #[test]
    fn aplicar_staging_ausente_no_toca_la_bd() {
        let dir = tempfile::tempdir().unwrap();
        let (app_data, _, _) = crear_app_data(&dir, "Intacta");
        let marcador = PendingImport {
            staging: "no-existe-123".to_string(),
            creado_en: "2026-12-15T00:00:00Z".to_string(),
        };
        fs::write(
            app_data.join("pending-import.json"),
            serde_json::to_string(&marcador).unwrap(),
        )
        .unwrap();
        match aplicar_pendiente(&app_data) {
            ApplyResult::Error(_) => {}
            otro => panic!("se esperaba Error, llegó {otro:?}"),
        }
        let viva = Store::open_en(&app_data.join(DB_NOMBRE)).unwrap();
        let cards = viva.list_cards().unwrap();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].titulo, "Intacta");
    }
}
