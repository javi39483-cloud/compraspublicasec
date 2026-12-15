//! Respaldos locales: exportar (ZIP con BD + adjuntos bajo lock del store),
//! importar (validado por hashes y dejado EN STAGING: se aplica al próximo
//! arranque, jamás se reemplaza la BD viva) y aplicar el pendiente al inicio.
//!
//! Invioable en esta capa: ninguna validación abre la BD viva; la
//! importación solo escribe en `imports-staging/<id>` + marcador
//! `pending-import.json`.

use std::collections::HashSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::commands::{
    CommandError, error_store_para_frontend, extension_permitida, forma_ruta_adjunto,
    resolver_adjunto, validar_ruta_relativa,
};
use crate::store::{COLUMNAS_VALIDAS, ESQUEMA, Store};

const MANIFEST_NOMBRE: &str = "manifest.json";
const DB_NOMBRE: &str = "compraspublicasec.sqlite3";
const APP_ID: &str = "compraspublicasec";
const VERSION_SOPORTADA: u32 = 1;
/// Tope de bytes SIN comprimir sumados de todas las entradas del ZIP.
const MAX_ZIP_BYTES: u64 = 500_000_000;
/// Tope de entradas del ZIP (y de adjuntos listados en el manifiesto).
const MAX_ENTRADAS: usize = 10_000;
/// Tope del archivo ZIP en disco antes de parsearlo (SEC-6).
const MAX_ARCHIVO_ZIP_BYTES: u64 = 600_000_000;

// --- SEC-2/SEC-5: topes por valor y presupuestos de texto por tabla ---
// (medidos con .len() sobre los valores ya materializados; generosos para
// datos legítimos de la app).
const MAX_VALOR_SETTINGS: usize = 4096;
const MAX_TEXTO_SETTINGS: u64 = 4_000_000;
const MAX_CPC: usize = 64;
const MAX_TEXTO_USER_CPCS: u64 = 1_000_000;
const MAX_OCID_ALERTA: usize = 300;
const MAX_TEXTO_ALERTS: u64 = 16_000_000;
const MAX_OCID_TARJETA: usize = 300;
const MAX_TITULO_TARJETA: usize = 500;
const MAX_NOTAS_TARJETA: usize = 10_000;
const MAX_RESPONSABLE_TARJETA: usize = 200;
const MAX_TEXTO_PIPELINE: u64 = 64_000_000;
const MAX_NOMBRE_LOCAL: usize = 200;
const MAX_RUTA_RELATIVA: usize = 500;
const MAX_TEXTO_ATTACHMENTS: u64 = 16_000_000;
const MAX_CLAVE_CACHE: usize = 500;
const MAX_RESPUESTA_CACHE: usize = 5_000_000;
const MAX_TEXTO_SEARCH_CACHE: u64 = 128_000_000;
const MAX_OCID_FAVORITO: usize = 300;
const MAX_TITULO_FAVORITO: usize = 500;
const MAX_ENTIDAD_FAVORITA: usize = 300;
const MAX_FECHA_FAVORITA: usize = 200;
const MAX_TIPO_FAVORITO: usize = 200;
const MAX_TEXTO_FAVORITES: u64 = 16_000_000;
/// Tope de filas por tabla en la BD importada.
const MAX_FILAS_TABLA: i64 = 100_000;
/// Tope para leer el manifiesto en memoria (1 MB).
const MAX_MANIFIESTO_BYTES: usize = 1_000_000;
/// Tablas base presentes desde la v0.1.0 (siempre exigidas).
const TABLAS_BASE: [&str; 6] = [
    "settings",
    "user_cpcs",
    "alerts",
    "pipeline_cards",
    "attachments",
    "search_cache",
];
/// Tablas permitidas en la BD importada: las 6 base + `favorites`.
/// `favorites` es OPCIONAL al importar (un respaldo v0.1.0/v0.1.1 no la
/// trae): si falta se compara solo la firma de las base; si está, su firma
/// debe ser exacta a la canónica. `Store::open_en` la crea vacía al aplicar.
const TABLAS_PERMITIDAS: [&str; 7] = [
    "settings",
    "user_cpcs",
    "alerts",
    "pipeline_cards",
    "attachments",
    "search_cache",
    "favorites",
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
        "Este archivo no es un respaldo válido de COMPRASPUBLICASEC.",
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
        "compraspublicasec-backup-{}-{}",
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

    // (e) ZIP: BD primero, adjuntos después, manifiesto al final. El padre
    // del destino YA EXISTE (lo garantiza validar_destino_export en la capa
    // de comandos): jamás se crean directorios arbitrarios aquí (SEC-4).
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

/// Firma estructural de una tabla vía PRAGMAs: `table_xinfo`
/// (cid, nombre, tipo normalizado, notnull, default, pk, hidden) en orden
/// + `index_list` (nombre, unique, origin, partial) con sus `index_info`
/// (seqno, cid, nombre). Igualdad exacta contra la firma canónica = el
/// esquema ES EL NUESTRO, columna a columna (orden incluido).
fn firma_tabla(conn: &rusqlite::Connection, tabla: &str) -> Result<String, CommandError> {
    let mut sig = String::new();
    {
        let mut stmt = conn
            .prepare(&format!("PRAGMA table_xinfo({tabla})"))
            .map_err(|_| invalido())?;
        let mut filas = stmt.query([]).map_err(|_| invalido())?;
        while let Some(fila) = filas.next().map_err(|_| invalido())? {
            let cid: i64 = fila.get(0).map_err(|_| invalido())?;
            let nombre: String = fila.get(1).map_err(|_| invalido())?;
            let tipo: String = fila.get(2).map_err(|_| invalido())?;
            let notnull: i64 = fila.get(3).map_err(|_| invalido())?;
            let dflt: rusqlite::types::Value = fila.get(4).map_err(|_| invalido())?;
            let pk: i64 = fila.get(5).map_err(|_| invalido())?;
            let hidden: i64 = fila.get(6).map_err(|_| invalido())?;
            sig.push_str(&format!(
                "col:{cid}:{nombre}:{}:{notnull}:{dflt:?}:{pk}:{hidden};",
                tipo.to_uppercase().trim()
            ));
        }
    }
    {
        let mut stmt = conn
            .prepare(&format!("PRAGMA index_list({tabla})"))
            .map_err(|_| invalido())?;
        let mut filas = stmt.query([]).map_err(|_| invalido())?;
        while let Some(fila) = filas.next().map_err(|_| invalido())? {
            let nombre: String = fila.get(1).map_err(|_| invalido())?;
            let unique: i64 = fila.get(2).map_err(|_| invalido())?;
            let origin: String = fila.get(3).map_err(|_| invalido())?;
            let partial: i64 = fila.get(4).map_err(|_| invalido())?;
            sig.push_str(&format!("idx:{nombre}:{unique}:{origin}:{partial};"));
            // Nombre de índice de la BD (ajeno): literal escapado.
            let escapado = nombre.replace('\'', "''");
            let mut stmt2 = conn
                .prepare(&format!("PRAGMA index_info('{escapado}')"))
                .map_err(|_| invalido())?;
            let mut cols = stmt2.query([]).map_err(|_| invalido())?;
            while let Some(col) = cols.next().map_err(|_| invalido())? {
                let seqno: i64 = col.get(0).map_err(|_| invalido())?;
                let cid: i64 = col.get(1).map_err(|_| invalido())?;
                let cname: String = col.get(2).map_err(|_| invalido())?;
                sig.push_str(&format!("icol:{seqno}:{cid}:{cname};"));
            }
        }
    }
    Ok(sig)
}

/// Firmas canónicas de las tablas permitidas: ESQUEMA aplicado sobre una
/// BD en memoria con el mismo SQLite bundled (SEC-3).
fn firmas_canonicas() -> Result<Vec<(String, String)>, CommandError> {
    let conn = rusqlite::Connection::open_in_memory().map_err(|_| invalido())?;
    conn.execute_batch(ESQUEMA).map_err(|_| invalido())?;
    let mut out = Vec::new();
    for tabla in TABLAS_PERMITIDAS {
        out.push((tabla.to_string(), firma_tabla(&conn, tabla)?));
    }
    Ok(out)
}

/// Largo máximo por valor (SEC-5; `.len()` en bytes, consistente).
fn exigir_largo(valor: &str, max: usize) -> Result<(), CommandError> {
    if valor.len() > max {
        Err(invalido())
    } else {
        Ok(())
    }
}

/// Fecha-hora RFC3339 parseable (mismo formato que guarda la app).
fn exigir_rfc3339(valor: &str) -> Result<(), CommandError> {
    chrono::DateTime::parse_from_rfc3339(valor).map_err(|_| invalido())?;
    Ok(())
}

/// Suma al presupuesto agregado de texto con checked_add y tope (SEC-5).
fn sumar_presupuesto(actual: &mut u64, incremento: usize, max: u64) -> Result<(), CommandError> {
    *actual = actual.checked_add(incremento as u64).ok_or_else(invalido)?;
    if *actual > max {
        Err(invalido())
    } else {
        Ok(())
    }
}

/// Validaciones de la BD ya extraída en staging (sin `Store::open_en`, que
/// enmascararía una BD ajena creando tablas): quick_check, objetos
/// permitidos, FKs, conteos, firma exacta de esquema (SEC-3) y
/// materialización tipada con topes de largo/agregado (SEC-3/SEC-5).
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

    // Objetos del esquema: solo las tablas permitidas (6 base + favorites,
    // opcional; índices automáticos de UNIQUE y sqlite_sequence se
    // toleran). Vistas/triggers/otras tablas o índices creados a mano →
    // respaldo inválido.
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

    // ¿Está la tabla opcional `favorites`? (respaldo pre-favoritos: no).
    let hay_favorites: bool = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'favorites'",
            [],
            |f| {
                let _uno: i64 = f.get(0)?;
                Ok(())
            },
        )
        .map(|()| true)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(false),
            otro => Err(otro),
        })
        .map_err(|_| invalido())?;

    // Conteos por tabla (nombres constantes, sin interpolación de entrada).
    let mut tablas_presentes: Vec<&str> = TABLAS_BASE.to_vec();
    if hay_favorites {
        tablas_presentes.push("favorites");
    }
    for tabla in &tablas_presentes {
        let conteo: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {tabla}"), [], |f| f.get(0))
            .map_err(|_| invalido())?;
        if conteo > MAX_FILAS_TABLA {
            return Err(invalido());
        }
    }

    // SEC-3: la firma del esquema debe ser EXACTA a la canónica (ESQUEMA
    // aplicado sobre una BD en memoria): columnas (orden incluido), tipos
    // normalizados, NOT NULL, defaults, PKs, ocultas e índices por tabla.
    // `favorites` es opcional: sin ella se comparan solo las 6 base; con
    // ella, las 7 firmas deben coincidir exactas.
    {
        let mut staged: Vec<(String, String)> = Vec::new();
        for tabla in &tablas_presentes {
            staged.push((tabla.to_string(), firma_tabla(&conn, tabla)?));
        }
        let canonicas: Vec<(String, String)> = firmas_canonicas()?
            .into_iter()
            .filter(|(nombre, _)| tablas_presentes.contains(&nombre.as_str()))
            .collect();
        if staged != canonicas {
            return Err(invalido());
        }
    }

    // SEC-3/SEC-5: materialización TIPADA de cada tabla. Cualquier valor
    // con tipo SQLite inesperado (p. ej. BLOB en un TEXT) hace fallar la
    // extracción a String/i64/f64 y rechaza el respaldo; además se exigen
    // largos máximos por valor y presupuestos agregados de texto por tabla.
    {
        let mut stmt = conn
            .prepare("SELECT key, value FROM settings")
            .map_err(|_| invalido())?;
        let mut filas = stmt.query([]).map_err(|_| invalido())?;
        let mut presupuesto: u64 = 0;
        while let Some(fila) = filas.next().map_err(|_| invalido())? {
            let key: String = fila.get(0).map_err(|_| invalido())?;
            let value: String = fila.get(1).map_err(|_| invalido())?;
            exigir_largo(&value, MAX_VALOR_SETTINGS)?;
            sumar_presupuesto(&mut presupuesto, key.len(), MAX_TEXTO_SETTINGS)?;
            sumar_presupuesto(&mut presupuesto, value.len(), MAX_TEXTO_SETTINGS)?;
        }
    }
    {
        let mut stmt = conn
            .prepare("SELECT cpc, creado_en FROM user_cpcs")
            .map_err(|_| invalido())?;
        let mut filas = stmt.query([]).map_err(|_| invalido())?;
        let mut presupuesto: u64 = 0;
        while let Some(fila) = filas.next().map_err(|_| invalido())? {
            let cpc: String = fila.get(0).map_err(|_| invalido())?;
            let creado_en: String = fila.get(1).map_err(|_| invalido())?;
            exigir_largo(&cpc, MAX_CPC)?;
            let digitos =
                (cpc.len() == 5 || cpc.len() == 9) && cpc.bytes().all(|b| b.is_ascii_digit());
            if !digitos {
                return Err(invalido());
            }
            exigir_rfc3339(&creado_en)?;
            sumar_presupuesto(&mut presupuesto, cpc.len(), MAX_TEXTO_USER_CPCS)?;
            sumar_presupuesto(&mut presupuesto, creado_en.len(), MAX_TEXTO_USER_CPCS)?;
        }
    }
    {
        let mut stmt = conn
            .prepare("SELECT id, ocid, cpc, leida, creada_en FROM alerts")
            .map_err(|_| invalido())?;
        let mut filas = stmt.query([]).map_err(|_| invalido())?;
        let mut presupuesto: u64 = 0;
        while let Some(fila) = filas.next().map_err(|_| invalido())? {
            let _id: i64 = fila.get(0).map_err(|_| invalido())?;
            let ocid: String = fila.get(1).map_err(|_| invalido())?;
            let cpc: String = fila.get(2).map_err(|_| invalido())?;
            let leida: i64 = fila.get(3).map_err(|_| invalido())?;
            let creada_en: String = fila.get(4).map_err(|_| invalido())?;
            exigir_largo(&ocid, MAX_OCID_ALERTA)?;
            exigir_largo(&cpc, MAX_CPC)?;
            if leida != 0 && leida != 1 {
                return Err(invalido());
            }
            exigir_rfc3339(&creada_en)?;
            sumar_presupuesto(&mut presupuesto, ocid.len(), MAX_TEXTO_ALERTS)?;
            sumar_presupuesto(&mut presupuesto, cpc.len(), MAX_TEXTO_ALERTS)?;
            sumar_presupuesto(&mut presupuesto, creada_en.len(), MAX_TEXTO_ALERTS)?;
        }
    }

    // Tarjetas: tipadas + ids existentes (para juzgar filas de adjuntos).
    let (ids_tarjetas, tarjetas): (HashSet<i64>, usize) = {
        let mut stmt = conn
            .prepare(
                "SELECT id, ocid, titulo, monto_usd, columna, notas, responsable, creada_en, actualizada_en FROM pipeline_cards",
            )
            .map_err(|_| invalido())?;
        let mut filas = stmt.query([]).map_err(|_| invalido())?;
        let mut presupuesto: u64 = 0;
        let mut ids = HashSet::new();
        while let Some(fila) = filas.next().map_err(|_| invalido())? {
            let id: i64 = fila.get(0).map_err(|_| invalido())?;
            let ocid: String = fila.get(1).map_err(|_| invalido())?;
            let titulo: String = fila.get(2).map_err(|_| invalido())?;
            let monto: Option<f64> = fila.get(3).map_err(|_| invalido())?;
            let columna: String = fila.get(4).map_err(|_| invalido())?;
            let notas: String = fila.get(5).map_err(|_| invalido())?;
            let responsable: String = fila.get(6).map_err(|_| invalido())?;
            let creada_en: String = fila.get(7).map_err(|_| invalido())?;
            let actualizada_en: String = fila.get(8).map_err(|_| invalido())?;
            exigir_largo(&ocid, MAX_OCID_TARJETA)?;
            exigir_largo(&titulo, MAX_TITULO_TARJETA)?;
            exigir_largo(&notas, MAX_NOTAS_TARJETA)?;
            exigir_largo(&responsable, MAX_RESPONSABLE_TARJETA)?;
            if let Some(m) = monto {
                if !m.is_finite() || m < 0.0 {
                    return Err(invalido());
                }
            }
            if !COLUMNAS_VALIDAS.contains(&columna.as_str()) {
                return Err(invalido());
            }
            exigir_rfc3339(&creada_en)?;
            exigir_rfc3339(&actualizada_en)?;
            for texto in [
                ocid.len(),
                titulo.len(),
                columna.len(),
                notas.len(),
                responsable.len(),
                creada_en.len(),
                actualizada_en.len(),
            ] {
                sumar_presupuesto(&mut presupuesto, texto, MAX_TEXTO_PIPELINE)?;
            }
            ids.insert(id);
        }
        let total = ids.len();
        (ids, total)
    };

    // Filas de adjuntos (tipadas): TODA fila debe pasar la allowlist de
    // extensión (SEC-1) y los topes; las de forma estricta + tarjeta
    // existente deben tener su archivo en el manifiesto; las demás se
    // aceptan como omitidas de importación (el resolver fallará cerrado
    // al abrirlas). Toda entrada del manifiesto debe tener su fila
    // válida (pareo estricto: un par manipulado se rechaza entero).
    let rutas_validas: HashSet<String> = {
        let mut stmt = conn
            .prepare("SELECT id, card_id, nombre_local, ruta_relativa, tamano FROM attachments")
            .map_err(|_| invalido())?;
        let mut filas = stmt.query([]).map_err(|_| invalido())?;
        let mut presupuesto: u64 = 0;
        let mut validas = HashSet::new();
        while let Some(fila) = filas.next().map_err(|_| invalido())? {
            let _id: i64 = fila.get(0).map_err(|_| invalido())?;
            let card_id: i64 = fila.get(1).map_err(|_| invalido())?;
            let nombre_local: String = fila.get(2).map_err(|_| invalido())?;
            let ruta: String = fila.get(3).map_err(|_| invalido())?;
            let tamano: i64 = fila.get(4).map_err(|_| invalido())?;
            exigir_largo(&nombre_local, MAX_NOMBRE_LOCAL)?;
            exigir_largo(&ruta, MAX_RUTA_RELATIVA)?;
            if tamano < 0 {
                return Err(invalido());
            }
            if !extension_permitida(Path::new(&ruta)) {
                return Err(invalido());
            }
            sumar_presupuesto(&mut presupuesto, nombre_local.len(), MAX_TEXTO_ATTACHMENTS)?;
            sumar_presupuesto(&mut presupuesto, ruta.len(), MAX_TEXTO_ATTACHMENTS)?;
            if let Ok((card_ruta, _)) = forma_ruta_adjunto(&ruta) {
                if card_ruta == card_id && ids_tarjetas.contains(&card_id) {
                    validas.insert(ruta);
                }
            }
        }
        validas
    };
    {
        let mut stmt = conn
            .prepare("SELECT clave, respuesta_json, guardada_en FROM search_cache")
            .map_err(|_| invalido())?;
        let mut filas = stmt.query([]).map_err(|_| invalido())?;
        let mut presupuesto: u64 = 0;
        while let Some(fila) = filas.next().map_err(|_| invalido())? {
            let clave: String = fila.get(0).map_err(|_| invalido())?;
            let respuesta: String = fila.get(1).map_err(|_| invalido())?;
            let guardada_en: String = fila.get(2).map_err(|_| invalido())?;
            exigir_largo(&clave, MAX_CLAVE_CACHE)?;
            exigir_largo(&respuesta, MAX_RESPUESTA_CACHE)?;
            serde_json::from_str::<serde_json::Value>(&respuesta).map_err(|_| invalido())?;
            exigir_rfc3339(&guardada_en)?;
            sumar_presupuesto(&mut presupuesto, clave.len(), MAX_TEXTO_SEARCH_CACHE)?;
            sumar_presupuesto(&mut presupuesto, respuesta.len(), MAX_TEXTO_SEARCH_CACHE)?;
            sumar_presupuesto(&mut presupuesto, guardada_en.len(), MAX_TEXTO_SEARCH_CACHE)?;
        }
    }
    // Favoritos (solo si la tabla está): materialización tipada con topes.
    // Los opcionales pueden ser NULL; monto, si viene, finito y >= 0.
    if hay_favorites {
        let mut stmt = conn
            .prepare(
                "SELECT ocid, titulo, entidad, monto_usd, fecha, tipo_proceso, creado_en FROM favorites",
            )
            .map_err(|_| invalido())?;
        let mut filas = stmt.query([]).map_err(|_| invalido())?;
        let mut presupuesto: u64 = 0;
        while let Some(fila) = filas.next().map_err(|_| invalido())? {
            let ocid: String = fila.get(0).map_err(|_| invalido())?;
            let titulo: Option<String> = fila.get(1).map_err(|_| invalido())?;
            let entidad: Option<String> = fila.get(2).map_err(|_| invalido())?;
            let monto: Option<f64> = fila.get(3).map_err(|_| invalido())?;
            let fecha: Option<String> = fila.get(4).map_err(|_| invalido())?;
            let tipo: Option<String> = fila.get(5).map_err(|_| invalido())?;
            let creado_en: String = fila.get(6).map_err(|_| invalido())?;
            exigir_largo(&ocid, MAX_OCID_FAVORITO)?;
            if let Some(t) = &titulo {
                exigir_largo(t, MAX_TITULO_FAVORITO)?;
            }
            if let Some(e) = &entidad {
                exigir_largo(e, MAX_ENTIDAD_FAVORITA)?;
            }
            if let Some(m) = monto {
                if !m.is_finite() || m < 0.0 {
                    return Err(invalido());
                }
            }
            if let Some(f) = &fecha {
                exigir_largo(f, MAX_FECHA_FAVORITA)?;
            }
            if let Some(t) = &tipo {
                exigir_largo(t, MAX_TIPO_FAVORITO)?;
            }
            exigir_rfc3339(&creado_en)?;
            sumar_presupuesto(&mut presupuesto, ocid.len(), MAX_TEXTO_FAVORITES)?;
            if let Some(t) = &titulo {
                sumar_presupuesto(&mut presupuesto, t.len(), MAX_TEXTO_FAVORITES)?;
            }
            if let Some(e) = &entidad {
                sumar_presupuesto(&mut presupuesto, e.len(), MAX_TEXTO_FAVORITES)?;
            }
            if let Some(f) = &fecha {
                sumar_presupuesto(&mut presupuesto, f.len(), MAX_TEXTO_FAVORITES)?;
            }
            if let Some(t) = &tipo {
                sumar_presupuesto(&mut presupuesto, t.len(), MAX_TEXTO_FAVORITES)?;
            }
            sumar_presupuesto(&mut presupuesto, creado_en.len(), MAX_TEXTO_FAVORITES)?;
        }
    }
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
    // SEC-2: cap efectivo por entrada = min(tamano del manifiesto,
    // MAX_ZIP_BYTES - extraidos acumulados en ESTE import). El streaming
    // aborta ANTES de escribir el chunk que excede el cap: a disco jamás
    // llega más que el cap efectivo. Y el size de cabecera debe coincidir
    // EXACTO con el tamano del manifiesto.
    let mut extraidos: u64 = 0;
    let cap_efectivo = |extraidos: u64, tamano_manifiesto: u64| -> u64 {
        std::cmp::min(tamano_manifiesto, MAX_ZIP_BYTES.saturating_sub(extraidos))
    };

    // BD.
    let staging_db = staging_root.join(DB_NOMBRE);
    {
        let mut entrada = archive.by_name(DB_NOMBRE).map_err(|_| invalido())?;
        if entrada.size() != manifiesto.db.tamano {
            return Err(invalido());
        }
        let (tamano, sha256) = extraer_entrada_limitada(
            &mut entrada,
            &staging_db,
            cap_efectivo(extraidos, manifiesto.db.tamano),
        )?;
        if tamano != manifiesto.db.tamano || sha256 != manifiesto.db.sha256 {
            return Err(invalido());
        }
        extraidos = extraidos.checked_add(tamano).ok_or_else(invalido)?;
    }

    // Adjuntos del manifiesto (pareo con el ZIP ya verificado por el llamador).
    for adjunto in &manifiesto.adjuntos {
        let rel_path = validar_ruta_relativa(&adjunto.ruta_relativa).map_err(|_| invalido())?;
        let destino = staging_root.join(&rel_path);
        let mut entrada = archive
            .by_name(&adjunto.ruta_relativa)
            .map_err(|_| invalido())?;
        if entrada.size() != adjunto.tamano {
            return Err(invalido());
        }
        let (tamano, sha256) = extraer_entrada_limitada(
            &mut entrada,
            &destino,
            cap_efectivo(extraidos, adjunto.tamano),
        )?;
        if tamano != adjunto.tamano || sha256 != adjunto.sha256 {
            return Err(invalido());
        }
        extraidos = extraidos.checked_add(tamano).ok_or_else(invalido)?;
    }

    let tarjetas = validar_bd_staged(&staging_db, manifiesto)?;
    Ok(ImportOutcome {
        creado_en: manifiesto.creada_en.clone(),
        adjuntos: manifiesto.adjuntos.len(),
        tarjetas,
    })
}

/// Suma tamaños con `checked_add`: `None` si desborda u64. Los tamaños
/// vienen del ZIP/manifiesto (controlados por el atacante), jamás se suman
/// con `+` a secas (SEC-2).
fn sumar_tamanos(tamanos: &[u64]) -> Option<u64> {
    let mut suma: u64 = 0;
    for tamano in tamanos {
        suma = suma.checked_add(*tamano)?;
    }
    Some(suma)
}

/// Lee exactamente `buf.len()` bytes en la posición absoluta `pos`.
fn leer_exact_en(r: &mut (impl Read + Seek), pos: u64, buf: &mut [u8]) -> Option<()> {
    r.seek(SeekFrom::Start(pos)).ok()?;
    r.read_exact(buf).ok()
}

fn u16_en(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

fn u32_en(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn u64_en(buf: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        buf[off],
        buf[off + 1],
        buf[off + 2],
        buf[off + 3],
        buf[off + 4],
        buf[off + 5],
        buf[off + 6],
        buf[off + 7],
    ])
}

/// Política ESTRICTA de candidato ÚNICO sobre TODO el archivo (SEC-6):
/// los únicos ZIP que esta app debe importar son sus propias exportaciones
/// (exactamente un EOCD, sin comentario, sin ZIP64, sin basura
/// antepuesta). zip-rs escanea el archivo COMPLETO buscando firmas EOCD y,
/// si el candidato aceptado falla luego el parseo de cabeceras, reintenta
/// con candidatos ANTERIORES (`find_central_directory` +
/// `read_central_header`): escanear solo la cola dejaba un ZIP64 enorme
/// temprano invisible tras un señuelo tardío. Por eso aquí se escanea el
/// archivo entero en streaming (chunks de 256KiB con solape) y se exige
/// exactamente UN candidato resoluble: 0 o ≥2 → `None` (fail-closed, el
/// llamador rechaza antes de `ZipArchive::new`), con salida temprana al
/// segundo resoluble. Con exactamente uno en todo el archivo, la
/// alocación de zip-rs está acotada por ese conteo aunque luego falle:
/// no hay a dónde caer. La resolución por candidato es LIBERAL
/// (superconjunto de lo que zip-rs podría seleccionar: sin cotas de CD,
/// sin CDFH, sin chequeos ZIP32 de discos/versiones — solo el conteo que
/// ese candidato allocaría), con dos exigencias de honestidad: el
/// comentario debe caber hasta el EOF (como el finder de zip-rs) y la
/// rama ZIP64 se resuelve por seek EXACTO al offset declarado del locator
/// con la validación completa de campos de zip-rs (spec.rs:712-796,
/// read.rs:503-512,690); CUALQUIER fallo ZIP64 ENVENENA (`None`
/// inmediato, sin seguir escaneando) porque zip-rs resuelve registros
/// desplazados por búsqueda de firma y descartaría registros exactos
/// inválidos por campos buscando el siguiente — jamás deben valer como
/// resoluble-chico ni saltarse en silencio. ZIP64 se dispara EXACTAMENTE
/// como `may_be_zip64` (total16@+10==0xFFFF || cd_offset32@+16 ==
/// 0xFFFFFFFF; cd_size@+12 NO dispara). Conteos: ZIP64
/// max(total64@+32, on_disk64@+24); ZIP32 max(total16, on_disk16@+8).
/// Falso positivo aceptado: una secuencia PK0506 dentro de bytes de
/// adjunto/contenido en cualquier parte del archivo cuenta como segundo
/// candidato y vuelve inmportable una exportación legítima (probabilidad
/// ~tamaño/2^32 por posición — despreciable en respaldos típicos; nuestro
/// exportador emite un solo EOCD y re-exportar cambia los bytes).
fn contar_entradas_zip(r: &mut (impl Read + Seek), file_size: u64) -> Option<u64> {
    const EOCD: &[u8] = &[0x50, 0x4B, 0x05, 0x06];
    const LOCATOR: &[u8] = &[0x50, 0x4B, 0x06, 0x07];
    const REGISTRO64: &[u8] = &[0x50, 0x4B, 0x06, 0x06];
    const CHUNK: usize = 256 * 1024;
    const MAX_OCURRENCIAS: usize = 100_000;
    if file_size < 22 {
        return None;
    }

    // Escaneo secuencial de todo el archivo. `ventana` guarda los bytes
    // desde `ventana_abs` aún no descartados; `siguiente` es la próxima
    // posición absoluta candidata a inicio de firma (sin doble conteo en
    // bordes de chunk: las posiciones < siguiente jamás se reexaminan).
    // La resolución ZIP64 hace seeks absolutos: antes de cada lectura de
    // chunk se regresa el cursor a `leidos` (continuación del escaneo).
    let mut ventana: Vec<u8> = Vec::with_capacity(CHUNK + 3);
    let mut ventana_abs: u64 = 0;
    let mut siguiente: u64 = 0;
    let mut leidos: u64 = 0;
    let mut examinadas: usize = 0;
    let mut tally: usize = 0;
    let mut unico: u64 = 0;
    let mut chunk = [0u8; CHUNK];
    let mut eof = false;
    while !eof {
        if r.seek(SeekFrom::Start(leidos)).is_err() {
            return None;
        }
        let n = match r.read(&mut chunk) {
            Ok(n) => n,
            Err(_) => return None,
        };
        if n == 0 {
            eof = true;
        } else {
            leidos += n as u64;
            ventana.extend_from_slice(&chunk[..n]);
        }

        loop {
            let disp_end = ventana_abs + ventana.len() as u64;
            if siguiente + 4 > disp_end {
                break;
            }
            if !eof && siguiente + 22 > disp_end {
                break; // Esperar bytes de cabecera del próximo chunk.
            }
            let i = (siguiente - ventana_abs) as usize;
            let pos = siguiente;
            siguiente += 1;
            if ventana[i..i + 4] != *EOCD {
                continue;
            }
            examinadas += 1;
            if examinadas > MAX_OCURRENCIAS {
                return None;
            }
            // Ocurrencia irreconocible como footer completo: se salta
            // (zip-rs tampoco puede usarla).
            if pos + 22 > file_size || i + 22 > ventana.len() {
                continue;
            }
            let largo_comentario = u16_en(&ventana, i + 20) as u64;
            if pos + 22 + largo_comentario > file_size {
                continue;
            }
            let on_disk16 = u16_en(&ventana, i + 8);
            let total16 = u16_en(&ventana, i + 10);
            let cd_offset = u32_en(&ventana, i + 16);

            let es_zip64 = total16 == 0xFFFF || cd_offset == 0xFFFF_FFFF;
            let count: u64 = if es_zip64 {
                // Resolución exacta con veneno ante CUALQUIER fallo
                // (locator/registro/seeks/cierre/campos).
                if pos < 20 {
                    return None;
                }
                let locator_abs = pos - 20;
                let mut locator = [0u8; 20];
                if leer_exact_en(r, locator_abs, &mut locator).is_none()
                    || locator[0..4] != *LOCATOR
                {
                    return None;
                }
                let eocd64_offset = u64_en(&locator, 8);
                let mut registro = [0u8; 56];
                if leer_exact_en(r, eocd64_offset, &mut registro).is_none()
                    || registro[0..4] != *REGISTRO64
                {
                    return None;
                }
                let record_size = u64_en(&registro, 4);
                let cierre = eocd64_offset
                    .checked_add(12)
                    .and_then(|c| c.checked_add(record_size));
                if cierre != Some(locator_abs) {
                    return None;
                }
                let version_made = u16_en(&registro, 12);
                let version_needed = u16_en(&registro, 14);
                let disk_number = u32_en(&registro, 16);
                let disk_with_cd = u32_en(&registro, 20);
                let on_disk64 = u64_en(&registro, 24);
                let total64 = u64_en(&registro, 32);
                let cd_offset64 = u64_en(&registro, 48);
                let minimo = total64.saturating_mul(46).saturating_add(cd_offset64);
                if record_size < 44
                    || eocd64_offset >= locator_abs
                    || u32_en(&locator, 16) > 1
                    || version_needed > version_made
                    || disk_number != disk_with_cd
                    || u32_en(&locator, 4) != disk_with_cd
                    || on_disk64 > total64
                    || eocd64_offset < minimo
                {
                    return None;
                }
                std::cmp::max(total64, on_disk64)
            } else {
                std::cmp::max(total16, on_disk16) as u64
            };
            tally += 1;
            unico = count;
            if tally >= 2 {
                return None;
            }
        }

        if !eof {
            // Descartar el prefijo ya examinado (conservar desde
            // `siguiente` para cabeceras a caballo entre chunks).
            let drop = ((siguiente - ventana_abs) as usize).min(ventana.len());
            ventana.drain(..drop);
            ventana_abs += drop as u64;
        }
    }

    if tally == 1 { Some(unico) } else { None }
}
/// Prechequeo SEC-6 sobre el archivo ZIP en disco, ANTES de ZipArchive::new:
/// archivo regular ≤600MB y conteo declarado resoluble y ≤ MAX_ENTRADAS.
/// FAIL-CLOSED: si el conteo no se puede resolver (`None`), se RECHAZA sin
/// llegar a `ZipArchive::new` (que alocaría por el conteo declarado). Los
/// respaldos legítimos de nuestro exportador siempre resuelven.
fn prechequeo_eocd(zip_path: &Path) -> Result<(), CommandError> {
    let meta = fs::metadata(zip_path).map_err(|_| invalido())?;
    if !meta.is_file() || meta.len() > MAX_ARCHIVO_ZIP_BYTES {
        return Err(invalido());
    }
    let mut archivo = fs::File::open(zip_path).map_err(|_| invalido())?;
    match contar_entradas_zip(&mut archivo, meta.len()) {
        Some(cuenta) if cuenta <= MAX_ENTRADAS as u64 => Ok(()),
        Some(_) => Err(invalido()),
        None => Err(invalido()),
    }
}

/// Valida un ZIP de respaldo e instala su contenido en staging (Fase A: la
/// BD viva NO se toca). En éxito deja `pending-import.json`; en cualquier
/// error elimina el staging creado y no escribe marcador.
pub fn validar_e_instalar_staging(
    zip_path: &Path,
    app_data: &Path,
) -> Result<ImportOutcome, CommandError> {
    // SEC-6: prechequeo del directorio central ANTES de parsear el ZIP.
    prechequeo_eocd(zip_path)?;
    let archivo = fs::File::open(zip_path).map_err(|_| invalido())?;
    let mut archive = ZipArchive::new(archivo).map_err(|_| invalido())?;

    // (a) Entradas: cantidad, tamaño total, traversal, symlinks y clase.
    let total = archive.len();
    if total > MAX_ENTRADAS {
        return Err(invalido());
    }
    let mut nombres: Vec<String> = Vec::with_capacity(total);
    let mut tamanos_cabecera: Vec<u64> = Vec::with_capacity(total);
    let mut vistos: HashSet<String> = HashSet::new();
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
        // SEC-2: se acumulan los tamaños de cabecera y se suman DESPUÉS con
        // checked_add (un manifiesto/ZIP hostil no puede desbordar u64).
        tamanos_cabecera.push(entrada.size());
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
    match sumar_tamanos(&tamanos_cabecera) {
        Some(suma) if suma <= MAX_ZIP_BYTES => {}
        _ => {
            return Err(invalido_con_mensaje(
                "El respaldo es demasiado grande para restaurarlo.",
            ));
        }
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
        // SEC-1: ningún adjunto del manifiesto puede ser ejecutable (la
        // extensión de la ruta dista de confianza: la juzga la allowlist).
        if forma_ruta_adjunto(&adjunto.ruta_relativa).is_err()
            || !extension_permitida(Path::new(&adjunto.ruta_relativa))
            || !rutas_manifiesto.insert(adjunto.ruta_relativa.clone())
        {
            return Err(invalido());
        }
    }
    // SEC-2: topes INDEPENDIENTES de los campos del atacante, antes de
    // extraer nada: cada tamano y la suma acumulada (checked) ≤ MAX_ZIP_BYTES.
    if manifiesto.db.tamano > MAX_ZIP_BYTES
        || manifiesto.adjuntos.iter().any(|a| a.tamano > MAX_ZIP_BYTES)
    {
        return Err(invalido_con_mensaje(
            "El respaldo es demasiado grande para restaurarlo.",
        ));
    }
    {
        let mut tamanos_manifest: Vec<u64> = Vec::with_capacity(manifiesto.adjuntos.len() + 1);
        tamanos_manifest.push(manifiesto.db.tamano);
        tamanos_manifest.extend(manifiesto.adjuntos.iter().map(|a| a.tamano));
        match sumar_tamanos(&tamanos_manifest) {
            Some(suma) if suma <= MAX_ZIP_BYTES => {}
            _ => {
                return Err(invalido_con_mensaje(
                    "El respaldo es demasiado grande para restaurarlo.",
                ));
            }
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
    // tmp ÚNICO por staging (imports concurrentes no se pisan el tmp) y
    // serialización plegada en la cadena: ningún `?` saltea la limpieza.
    let tmp = app_data.join(format!("pending-import-{id_staging}.tmp"));
    let tmp_ok = serde_json::to_string(&pendiente)
        .map_err(|_| error_local())
        .and_then(|texto| fs::write(&tmp, texto).map_err(|_| error_local()))
        .and_then(|()| fs::rename(&tmp, &marcador).map_err(|_| error_local()));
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
/// Intercambio con rollback: la BD viva pasa a `compraspublicasec-preimport-<n>.sqlite3`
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
    let backup_db = app_data.join(format!("compraspublicasec-preimport-{sufijo}.sqlite3"));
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

    fn entrada_bytes(ruta: &Path, nombre: &str) -> Vec<u8> {
        let file = fs::File::open(ruta).unwrap();
        let mut archive = ZipArchive::new(file).unwrap();
        let mut entry = archive.by_name(nombre).unwrap();
        let mut datos = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut datos).unwrap();
        datos
    }

    /// (sha256 hex, tamano) de un contenido arbitrario vía archivo temporal.
    fn sha_de_contenido(dir: &tempfile::TempDir, nombre: &str, contenido: &[u8]) -> (String, u64) {
        let ruta = dir.path().join(nombre);
        fs::write(&ruta, contenido).unwrap();
        (sha256_archivo(&ruta).unwrap(), contenido.len() as u64)
    }

    /// ZIP con la BD de `ruta_db` (hashes correctos del archivo) + los
    /// adjuntos dados, para paquetes cuyo rechazo debe atribuirse a las
    /// validaciones de contenido (SEC-1/3/5), no a hashes rotos.
    fn zip_con_bd(
        dir: &tempfile::TempDir,
        nombre_zip: &str,
        ruta_db: &Path,
        adjuntos: Vec<AdjuntoEntry>,
        entradas_adjuntos: &[(&str, &[u8])],
    ) -> PathBuf {
        let bytes_db = fs::read(ruta_db).unwrap();
        let manifiesto = Manifest {
            version: 1,
            creada_en: "2026-12-15T00:00:00Z".to_string(),
            app: APP_ID.to_string(),
            db: DbEntry {
                archivo: DB_NOMBRE.to_string(),
                sha256: sha256_archivo(ruta_db).unwrap(),
                tamano: bytes_db.len() as u64,
            },
            adjuntos,
        };
        let json = serde_json::to_string(&manifiesto).unwrap();
        let mut entradas: Vec<(&str, &[u8])> = vec![(DB_NOMBRE, &bytes_db)];
        entradas.extend_from_slice(entradas_adjuntos);
        let bytes_json = json.as_bytes();
        entradas.push((MANIFEST_NOMBRE, bytes_json));
        let ruta_zip = dir.path().join(nombre_zip);
        escribir_zip(&ruta_zip, &entradas).unwrap();
        ruta_zip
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
                    n.starts_with("compraspublicasec-preimport-") && n.ends_with(".sqlite3")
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
    fn sumar_tamanos_checked() {
        assert_eq!(sumar_tamanos(&[]), Some(0));
        assert_eq!(sumar_tamanos(&[1, 2, 3]), Some(6));
        assert_eq!(sumar_tamanos(&[u64::MAX]), Some(u64::MAX));
        assert_eq!(sumar_tamanos(&[u64::MAX, 1]), None);
        assert_eq!(sumar_tamanos(&[u64::MAX - 1, 2]), None);
    }

    #[test]
    fn contar_entradas_zip_casos() {
        use std::io::Cursor;

        // EOCD con on_this_disk@+8 correcto (single-disk realista: == total).
        fn eocd(
            total: u16,
            on_disk: u16,
            cd_size: u32,
            cd_offset: u32,
            comentario: &[u8],
        ) -> Vec<u8> {
            let mut v = vec![0u8; 22];
            v[0..4].copy_from_slice(&[0x50, 0x4B, 0x05, 0x06]);
            v[8..10].copy_from_slice(&on_disk.to_le_bytes());
            v[10..12].copy_from_slice(&total.to_le_bytes());
            v[12..16].copy_from_slice(&cd_size.to_le_bytes());
            v[16..20].copy_from_slice(&cd_offset.to_le_bytes());
            v[20..22].copy_from_slice(&(comentario.len() as u16).to_le_bytes());
            v.extend_from_slice(comentario);
            v
        }
        fn locator(offset_registro: u64) -> Vec<u8> {
            let mut v = vec![0u8; 20];
            v[0..4].copy_from_slice(&[0x50, 0x4B, 0x06, 0x07]);
            // disk_with_central_directory@+4 = 0, number_of_disks@+16 = 0.
            v[8..16].copy_from_slice(&offset_registro.to_le_bytes());
            v
        }
        fn registro64(total: u64, size_of_record: u64) -> Vec<u8> {
            let mut v = vec![0u8; 56];
            v[0..4].copy_from_slice(&[0x50, 0x4B, 0x06, 0x06]);
            v[4..12].copy_from_slice(&size_of_record.to_le_bytes());
            v[12..14].copy_from_slice(&45u16.to_le_bytes()); // version_made_by
            v[14..16].copy_from_slice(&45u16.to_le_bytes()); // version_needed
            // disk_number@+16 = 0, disk_with_cd@+20 = 0.
            v[24..32].copy_from_slice(&total.to_le_bytes()); // on_this_disk
            v[32..40].copy_from_slice(&total.to_le_bytes()); // total
            // cd_size64@+40 = 0, cd_offset64@+48 = 0.
            v
        }
        fn contar(bytes: &[u8]) -> Option<u64> {
            let mut cursor = Cursor::new(bytes.to_vec());
            contar_entradas_zip(&mut cursor, bytes.len() as u64)
        }
        // Prefijo con firma CDFH en 0 (lo que la rama ZIP32 exige en cd_offset).
        fn prefijo_cdfh(n: usize) -> Vec<u8> {
            let mut v = vec![0u8; n];
            v[0..4].copy_from_slice(&[0x50, 0x4B, 0x01, 0x02]);
            v
        }
        // ZIP64 honesto: registro en total64*46 (mínimo que exigen las
        // verificaciones: offset ≥ total*46 + cd_offset64=0), footprint 56
        // (size 44), locator pegado, EOCD final dado.
        fn archivo_zip64(total64: u64, eocd_final: Vec<u8>, extra_final: &[u8]) -> Vec<u8> {
            let record_abs = (total64 * 46) as usize;
            let mut v = vec![0u8; record_abs];
            v.extend_from_slice(&registro64(total64, 44));
            v.extend_from_slice(&locator(total64 * 46));
            v.extend_from_slice(&eocd_final);
            v.extend_from_slice(extra_final);
            v
        }

        // (a) Normal: cotas válidas + CDFH en cd_offset.
        let mut normal = prefijo_cdfh(10);
        normal.extend_from_slice(&eocd(5, 5, 10, 0, &[]));
        assert_eq!(contar(&normal), Some(5));
        // (b) ZIP64 por total centinela → 20000.
        let b = archivo_zip64(20_000, eocd(0xFFFF, 0xFFFF, 0, 0, &[]), &[]);
        assert_eq!(contar(&b), Some(20_000));
        // (c) Basura tras el EOCD final: zip-rs la tolera; el conteo 50000
        // debe resolverse igual (el precheck lo rechazará por >MAX).
        let c = archivo_zip64(
            50_000,
            eocd(0xFFFF, 0xFFFF, 0, 0, &[]),
            b"GARBAGE-TRAS-EOCD",
        );
        assert_eq!(contar(&c), Some(50_000));
        // (d) Centinela en cd_offset con total u16 chico: manda el ZIP64.
        let d = archivo_zip64(20_000, eocd(3, 3, 10, 0xFFFF_FFFF, &[]), &[]);
        assert_eq!(contar(&d), Some(20_000));
        // (e) EOCD falso en el comentario del real: AMBOS resuelven en
        // liberal → dos candidatos → None (política single-candidate;
        // antes Some(5) saltando el falso por cotas).
        let falso = eocd(9999, 9999, 0xFFFF_FF00, 0xFFFF_FF00, &[]);
        let mut con_falso = prefijo_cdfh(10);
        con_falso.extend_from_slice(&eocd(5, 5, 10, 0, &falso));
        assert_eq!(contar(&con_falso), None);
        // (f) Registro EOCD64 fuera de la cola: registro en 920_000
        // (=20000*46), locator en 1_000_000 (size abarca el padding);
        // la cola de 66_603B no contiene la firma del registro.
        let mut lejos = vec![0u8; 920_000];
        lejos.extend_from_slice(&registro64(20_000, 1_000_000 - 920_000 - 12));
        lejos.resize(1_000_000, 0xCC);
        lejos.extend_from_slice(&locator(920_000));
        lejos.extend_from_slice(&eocd(0xFFFF, 0xFFFF, 0, 0, &[]));
        assert_eq!(contar(&lejos), Some(20_000));
        // (g) Sin EOCD / truncado / vacío → None (fail-closed aguas arriba).
        assert_eq!(contar(&[0xAAu8; 64]), None);
        assert_eq!(contar(&[]), None);
        let mut truncado = vec![0xBBu8; 10];
        truncado.extend_from_slice(&[0x50, 0x4B, 0x05, 0x06, 1, 2, 3]);
        assert_eq!(contar(&truncado), None);

        // R1-A': EOCD ZIP64 falso al final (cotas EOCD32 imposibles) con
        // locator/registro consistentes (20000) tras un EOCD real chico:
        // DOS resolubles → None (antes Some(5), luego Some(20000)).
        // El EOCD real va justo antes del registro (dentro de la ventana
        // de cola de 66_603B; si quedara al inicio del archivo ~920KB
        // ningún escaneo de cola lo vería).
        let mut r1a = vec![0u8; 920_000 - 22];
        r1a.extend_from_slice(&eocd(5, 5, 10, 0, &[]));
        r1a.extend_from_slice(&registro64(20_000, 44));
        r1a.extend_from_slice(&locator(920_000));
        r1a.extend_from_slice(&eocd(0xFFFF, 0xFFFF, 0xFFFF_FF00, 0xFFFF_FF00, &[]));
        assert_eq!(contar(&r1a), None);

        // R1-B': EOCD falso en el comentario del real (20000): también
        // resoluble en liberal → dos candidatos → None.
        let falso_b = eocd(5, 5, 10, 50, &[]);
        let mut r1b = prefijo_cdfh(100);
        r1b.extend_from_slice(&eocd(20_000, 20_000, 100, 0, &falso_b));
        assert_eq!(contar(&r1b), None);

        // R2(i): conteo ZIP32 desde on_this_disk@+8 (zip-rs aloca por ahí):
        // total=5 pero on_disk=65535 → Some(65535) (max guardián).
        let mut r2i = prefijo_cdfh(10);
        r2i.extend_from_slice(&eocd(5, 65_535, 10, 0, &[]));
        assert_eq!(contar(&r2i), Some(65_535));

        // R2(ii): centinela SOLO en cd_size: zip-rs NO dispara ZIP64 →
        // ignora el registro basura (999999) y cuenta por EOCD32 = 5.
        let mut r2ii = prefijo_cdfh(10);
        r2ii.extend_from_slice(&registro64(999_999, 44));
        r2ii.extend_from_slice(&locator(10));
        r2ii.extend_from_slice(&eocd(5, 5, 0xFFFF_FFFF, 0, &[]));
        assert_eq!(contar(&r2ii), Some(5));

        // ZIP64 con registro inconsistente para las viejas cotas
        // (record_offset=100 < total*46): ya no hay chequeo de ese tipo —
        // en liberal resuelve (sig+cierre exacto) 20000 y, junto al EOCD
        // real chico previo, son DOS resolubles → None.
        let mut malo = prefijo_cdfh(10);
        malo.extend_from_slice(&eocd(5, 5, 10, 0, &[]));
        malo.resize(100, 0);
        malo.extend_from_slice(&registro64(20_000, 44));
        malo.extend_from_slice(&locator(100));
        malo.extend_from_slice(&eocd(0xFFFF, 0xFFFF, 0, 0, &[]));
        assert_eq!(contar(&malo), None);

        // R1-clase fallback por disco: ZIP64 temprano enorme (20000
        // consistente) + EOCD ZIP32 tardío chico con disk_with_cd@6=1
        // (zip-rs lo seleccionaría, fallaría el parseo multi-disco y
        // caería al ZIP64) → dos resolubles → None.
        let mut tardio = eocd(5, 5, 10, 0, &[]);
        tardio[6..8].copy_from_slice(&1u16.to_le_bytes());
        let mut con_tardio = archivo_zip64(20_000, eocd(0xFFFF, 0xFFFF, 0, 0, &[]), &[]);
        con_tardio.extend_from_slice(&tardio);
        assert_eq!(contar(&con_tardio), None);

        // CDFH desplazada: EOCD tardío total=on_disk=65535 cuyo cd_offset
        // apunta 10 bytes de junk antes de la firma CDFH, tras un EOCD
        // chico válido → dos resolubles → None (el código anterior lo
        // saltaba por CDFH exacta y devolvía Some(5)).
        let mut desplazado = prefijo_cdfh(10);
        desplazado.extend_from_slice(&eocd(5, 5, 10, 0, &[]));
        let pos_cdfh = desplazado.len() + 10;
        desplazado.resize(pos_cdfh, 0);
        desplazado.extend_from_slice(&[0x50, 0x4B, 0x01, 0x02]);
        desplazado.resize(pos_cdfh + 10, 0);
        // total=65535 es centinela ZIP64: para ser resoluble en liberal
        // lleva locator+registro consistentes (65535) tras la firma CDFH
        // desplazada; su cd_offset32 apunta a los 10 bytes de junk previos.
        let cd_del_tardio = (pos_cdfh - 10) as u32;
        let pos_registro = desplazado.len() as u64;
        desplazado.extend_from_slice(&registro64(65_535, 44));
        desplazado.extend_from_slice(&locator(pos_registro));
        desplazado.extend_from_slice(&eocd(65_535, 65_535, 14, cd_del_tardio, &[]));
        assert_eq!(contar(&desplazado), None);

        // total=0 con on_disk=65535: la regla max() lo resuelve a 65535
        // (sin caso especial total==0 en la resolución liberal).
        let mut total_cero = prefijo_cdfh(10);
        total_cero.extend_from_slice(&eocd(0, 65_535, 10, 0, &[]));
        assert_eq!(contar(&total_cero), Some(65_535));

        // Ambiguo aunque ambos sean chicos (5 y 7) → None.
        let mut ambiguo = prefijo_cdfh(10);
        ambiguo.extend_from_slice(&eocd(5, 5, 10, 0, &[]));
        ambiguo.extend_from_slice(&eocd(7, 7, 10, 0, &[]));
        assert_eq!(contar(&ambiguo), None);

        // ENVENENADO: registro EOCD64 DESPLAZADO del offset declarado.
        // El locator declara R-16 pero la firma del registro está en R
        // (total64=on_disk64=20000, cierre exacto desde la posición
        // desplazada): zip-rs lo encuentra por búsqueda de firma y aloca
        // 20000; el seek exacto lee ceros → sin veneno esto devolvería
        // Some(5) del candidato chico previo. Debe ser None inmediato.
        let mut envenenado = vec![0u8; 100];
        envenenado[0..22].copy_from_slice(&eocd(5, 5, 10, 0, &[]));
        // Firma del registro en 100; size cierra desde ahí: locator en 200.
        envenenado.extend_from_slice(&registro64(20_000, 200 - 100 - 12));
        envenenado.resize(200, 0);
        envenenado.extend_from_slice(&locator(100 - 16));
        envenenado.extend_from_slice(&eocd(0xFFFF, 0xFFFF, 0, 0, &[]));
        assert_eq!(contar(&envenenado), None);

        // ENVENENADO por campos: registro exacto en el offset declarado
        // con conteo chico (5) pero version_needed(50) > made_by(45);
        // dentro de su span (size cierra en el locator) hay un SEGUNDO
        // registro por firma con total=20000. zip-rs descartaría el
        // primero por campos y alocaría por el segundo; el código liberal
        // previo devolvía Some(5). Ahora: veneno → None.
        let mut campo_invalido = vec![0u8; 1000];
        let mut registro1 = registro64(5, 100);
        registro1[14..16].copy_from_slice(&50u16.to_le_bytes());
        campo_invalido.extend_from_slice(&registro1);
        campo_invalido.extend_from_slice(&registro64(20_000, 44));
        campo_invalido.extend_from_slice(&locator(1000));
        campo_invalido.extend_from_slice(&eocd(0xFFFF, 0xFFFF, 0, 0, &[]));
        assert_eq!(contar(&campo_invalido), None);

        // Whole-file: candidato ZIP64 enorme TEMPRANO (≈920_000, muy fuera
        // de cualquier ventana de cola) SOLO → resoluble único → Some
        // (el precheck lo rechaza por >MAX_ENTRADAS; la unidad prueba que
        // el escaneo completo lo alcanza).
        let mut temprano = vec![0u8; 920_000];
        temprano[0..4].copy_from_slice(&[0x50, 0x4B, 0x01, 0x02]);
        temprano.extend_from_slice(&registro64(20_000, 44));
        temprano.extend_from_slice(&locator(920_000));
        temprano.extend_from_slice(&eocd(0xFFFF, 0xFFFF, 0, 0, &[]));
        assert_eq!(contar(&temprano), Some(20_000));

        // R-final: el mismo ZIP64 temprano + relleno + señuelo ZIP32 en
        // los últimos 22 bytes (total=on_disk=5, disk_with_cd@6=1, CDFH
        // plantada en 0): zip-rs aceptaría el señuelo en el finder,
        // fallaría el parseo multi-disco y caería al ZIP64 enorme. Con
        // escaneo de cola solo se veía el señuelo (Some(5)); whole-file
        // ve DOS resolubles → None.
        let mut con_senuelo = temprano.clone();
        con_senuelo.resize(1_002_000 - 22, 0);
        let mut senuelo = eocd(5, 5, 4, 0, &[]);
        senuelo[6..8].copy_from_slice(&1u16.to_le_bytes());
        con_senuelo.extend_from_slice(&senuelo);
        assert_eq!(contar(&con_senuelo), None);
    }

    #[test]
    fn import_sin_eocd_rechaza_fail_closed() {
        // SEC-6: bytes sin EOCD resoluble → INVALID_BACKUP en el precheck,
        // sin marcador ni staging (nunca se llega a ZipArchive).
        let dir = tempfile::tempdir().unwrap();
        let falso = dir.path().join("basura.zip");
        fs::write(&falso, vec![0xAAu8; 4096]).unwrap();
        let destino = dir.path().join("destino");
        fs::create_dir_all(&destino).unwrap();
        let err = validar_e_instalar_staging(&falso, &destino).unwrap_err();
        assert_eq!(err.codigo, "INVALID_BACKUP");
        assert!(!destino.join("pending-import.json").exists());
        assert!(!destino.join("imports-staging").exists());
    }

    #[test]
    fn import_rechaza_adjunto_exe() {
        // SEC-1: manifiesto+BD+entrada pareados y con hashes correctos,
        // pero la ruta es .exe → rechazo en la fase de manifiesto.
        let dir = tempfile::tempdir().unwrap();
        let ruta_db = dir.path().join("origen.sqlite3");
        let contenido: &[u8] = b"MZ-ejecutable-falso";
        let card_id;
        {
            let store = Store::open_en(&ruta_db).unwrap();
            let card = store
                .create_card("OCID-EXE", "Tarjeta", None, "interesado", "", "")
                .unwrap();
            card_id = card.id;
            store
                .add_attachment(
                    card.id,
                    "evil.exe",
                    &format!("attachments/{card_id}/evil.exe"),
                    contenido.len() as i64,
                )
                .unwrap();
        }
        let ruta_relativa = format!("attachments/{card_id}/evil.exe");
        let (sha, tamano) = sha_de_contenido(&dir, "contenido.bin", contenido);
        let zip_path = zip_con_bd(
            &dir,
            "exe.zip",
            &ruta_db,
            vec![AdjuntoEntry {
                ruta_relativa: ruta_relativa.clone(),
                nombre_local: "evil.exe".to_string(),
                tamano,
                sha256: sha,
            }],
            &[(&ruta_relativa, contenido)],
        );
        let destino = dir.path().join("destino");
        fs::create_dir_all(&destino).unwrap();
        let err = validar_e_instalar_staging(&zip_path, &destino).unwrap_err();
        assert_eq!(err.codigo, "INVALID_BACKUP");
        assert!(!destino.join("pending-import.json").exists());
        assert!(!destino.join("imports-staging").exists());
    }

    #[test]
    fn import_rechaza_db_tamano_sobre_cap() {
        // SEC-2: manifiesto exportado legítimo con db.tamano inflado a 600MB
        // (entry real chica): rechazo por CAP antes de extraer.
        let dir = tempfile::tempdir().unwrap();
        let ruta_db = dir.path().join(DB_NOMBRE);
        let zip_ok = {
            let store = Store::open_en(&ruta_db).unwrap();
            store
                .create_card("OCID-CAP", "Tarjeta", None, "interesado", "", "")
                .unwrap();
            let zip = dir.path().join("ok.zip");
            exportar(&store, &ruta_db.parent().unwrap(), &zip).unwrap();
            zip
        };
        let bytes_db = entrada_bytes(&zip_ok, DB_NOMBRE);
        let mut manifiesto: Manifest =
            serde_json::from_str(&entrada_texto(&zip_ok, MANIFEST_NOMBRE)).unwrap();
        manifiesto.db.tamano = 600_000_000;
        let json = serde_json::to_string(&manifiesto).unwrap();
        let zip_path = dir.path().join("cap.zip");
        escribir_zip(
            &zip_path,
            &[(DB_NOMBRE, &bytes_db), (MANIFEST_NOMBRE, json.as_bytes())],
        )
        .unwrap();
        let destino = dir.path().join("destino");
        fs::create_dir_all(&destino).unwrap();
        let err = validar_e_instalar_staging(&zip_path, &destino).unwrap_err();
        assert_eq!(err.codigo, "INVALID_BACKUP");
        assert!(!destino.join("pending-import.json").exists());
        assert!(!destino.join("imports-staging").exists());
    }

    #[test]
    fn import_rechaza_suma_adjuntos_sobre_cap() {
        // SEC-2: cada adjunto ≤ cap pero la suma acumulada lo excede.
        let dir = tempfile::tempdir().unwrap();
        let dummy_db: &[u8] = b"123456789";
        let (sha_db, tamano_db) = sha_de_contenido(&dir, "db.bin", dummy_db);
        let contenido: &[u8] = b"datos";
        let (sha_adj, _) = sha_de_contenido(&dir, "adj.bin", contenido);
        let manifiesto = Manifest {
            version: 1,
            creada_en: "2026-12-15T00:00:00Z".to_string(),
            app: APP_ID.to_string(),
            db: DbEntry {
                archivo: DB_NOMBRE.to_string(),
                sha256: sha_db,
                tamano: tamano_db,
            },
            adjuntos: vec![
                AdjuntoEntry {
                    ruta_relativa: "attachments/1/a.txt".to_string(),
                    nombre_local: "a.txt".to_string(),
                    tamano: 300_000_000,
                    sha256: sha_adj.clone(),
                },
                AdjuntoEntry {
                    ruta_relativa: "attachments/1/b.txt".to_string(),
                    nombre_local: "b.txt".to_string(),
                    tamano: 300_000_000,
                    sha256: sha_adj,
                },
            ],
        };
        let json = serde_json::to_string(&manifiesto).unwrap();
        let zip_path = dir.path().join("suma.zip");
        escribir_zip(
            &zip_path,
            &[
                (DB_NOMBRE, dummy_db),
                ("attachments/1/a.txt", contenido),
                ("attachments/1/b.txt", contenido),
                (MANIFEST_NOMBRE, json.as_bytes()),
            ],
        )
        .unwrap();
        let destino = dir.path().join("destino");
        fs::create_dir_all(&destino).unwrap();
        let err = validar_e_instalar_staging(&zip_path, &destino).unwrap_err();
        assert_eq!(err.codigo, "INVALID_BACKUP");
        assert!(!destino.join("pending-import.json").exists());
        assert!(!destino.join("imports-staging").exists());
    }

    /// Valida un ZIP cuyo único contenido es la BD de `ruta_db` (sin
    /// adjuntos) contra un destino vacío; devuelve el error esperado.
    fn importar_solo_bd(
        dir: &tempfile::TempDir,
        nombre_zip: &str,
        ruta_db: &Path,
    ) -> (CommandError, PathBuf) {
        let zip_path = zip_con_bd(dir, nombre_zip, ruta_db, Vec::new(), &[]);
        let destino = dir.path().join(format!("destino-{nombre_zip}"));
        fs::create_dir_all(&destino).unwrap();
        let err = validar_e_instalar_staging(&zip_path, &destino).unwrap_err();
        (err, destino)
    }

    #[test]
    fn import_rechaza_esquema_distinto_con_hashes_correctos() {
        // SEC-3: BD con los 6 nombres de tabla pero esquema distinto y
        // hashes correctos → la firma exacta rechaza.
        let dir = tempfile::tempdir().unwrap();
        let ruta_db = dir.path().join("falsa.sqlite3");
        {
            let conn = rusqlite::Connection::open(&ruta_db).unwrap();
            conn.execute_batch(
                "CREATE TABLE settings(x TEXT);
                 CREATE TABLE user_cpcs(cpc TEXT);
                 CREATE TABLE alerts(id INTEGER);
                 CREATE TABLE pipeline_cards(id INTEGER, ocid TEXT);
                 CREATE TABLE attachments(id INTEGER);
                 CREATE TABLE search_cache(clave TEXT);",
            )
            .unwrap();
        }
        let (err, destino) = importar_solo_bd(&dir, "esquema.zip", &ruta_db);
        assert_eq!(err.codigo, "INVALID_BACKUP");
        assert!(!destino.join("pending-import.json").exists());
    }

    /// BD estilo v0.1.0/v0.1.1: solo las 6 tablas originales (se crea vía
    /// Store y se tumba `favorites` por una conexión lateral).
    fn bd_sin_favorites(dir: &tempfile::TempDir, nombre: &str) -> PathBuf {
        let ruta_db = dir.path().join(nombre);
        {
            let store = Store::open_en(&ruta_db).unwrap();
            store
                .create_card(
                    "OCID-VIEJA",
                    "Tarjeta de respaldo viejo",
                    None,
                    "interesado",
                    "",
                    "",
                )
                .unwrap();
        }
        let conn = rusqlite::Connection::open(&ruta_db).unwrap();
        conn.execute_batch("DROP TABLE favorites;").unwrap();
        drop(conn);
        ruta_db
    }

    #[test]
    fn import_acepta_bd_vieja_sin_favorites() {
        // Compat: un respaldo de versión anterior (sin `favorites`) importa
        // OK; al aplicar, open_en crea la tabla vacía.
        let dir = tempfile::tempdir().unwrap();
        let ruta_db = bd_sin_favorites(&dir, "vieja.sqlite3");
        let zip_path = zip_con_bd(&dir, "vieja.zip", &ruta_db, Vec::new(), &[]);
        let destino = dir.path().join("destino-vieja");
        fs::create_dir_all(&destino).unwrap();

        let outcome = validar_e_instalar_staging(&zip_path, &destino).unwrap();
        assert_eq!(outcome.tarjetas, 1);
        assert!(destino.join("pending-import.json").is_file());

        assert_eq!(aplicar_pendiente(&destino), ApplyResult::Aplicado);
        let viva = Store::open_en(&destino.join(DB_NOMBRE)).unwrap();
        assert_eq!(viva.list_cards().unwrap().len(), 1);
        assert!(viva.list_favorites().unwrap().is_empty());
    }

    #[test]
    fn import_rechaza_favorites_esquema_distinto() {
        // `favorites` presente pero con esquema ajeno → firma no canónica.
        let dir = tempfile::tempdir().unwrap();
        let ruta_db = dir.path().join("fav-mala.sqlite3");
        {
            let store = Store::open_en(&ruta_db).unwrap();
            store
                .create_card("OCID-FAVMALA", "Tarjeta", None, "interesado", "", "")
                .unwrap();
        }
        {
            let conn = rusqlite::Connection::open(&ruta_db).unwrap();
            conn.execute_batch("DROP TABLE favorites; CREATE TABLE favorites(x TEXT);")
                .unwrap();
        }
        let (err, destino) = importar_solo_bd(&dir, "fav-mala.zip", &ruta_db);
        assert_eq!(err.codigo, "INVALID_BACKUP");
        assert!(!destino.join("pending-import.json").exists());
    }

    #[test]
    fn import_rechaza_titulo_blob() {
        // SEC-3: BLOB en un TEXT → la extracción tipada a String falla.
        let dir = tempfile::tempdir().unwrap();
        let ruta_db = dir.path().join("blob.sqlite3");
        {
            let store = Store::open_en(&ruta_db).unwrap();
            store
                .create_card("OCID-BLOB", "Titulo sano", None, "interesado", "", "")
                .unwrap();
        }
        {
            let conn = rusqlite::Connection::open(&ruta_db).unwrap();
            conn.execute("UPDATE pipeline_cards SET titulo = x'00ff'", [])
                .unwrap();
        }
        let (err, destino) = importar_solo_bd(&dir, "blob.zip", &ruta_db);
        assert_eq!(err.codigo, "INVALID_BACKUP");
        assert!(!destino.join("pending-import.json").exists());
    }

    #[test]
    fn import_rechaza_columna_invalida() {
        // SEC-3: columna fuera del conjunto válido de la app.
        let dir = tempfile::tempdir().unwrap();
        let ruta_db = dir.path().join("columna.sqlite3");
        {
            let store = Store::open_en(&ruta_db).unwrap();
            store
                .create_card("OCID-COL", "Tarjeta", None, "interesado", "", "")
                .unwrap();
        }
        {
            let conn = rusqlite::Connection::open(&ruta_db).unwrap();
            conn.execute("UPDATE pipeline_cards SET columna = 'inventada'", [])
                .unwrap();
        }
        let (err, destino) = importar_solo_bd(&dir, "columna.zip", &ruta_db);
        assert_eq!(err.codigo, "INVALID_BACKUP");
        assert!(!destino.join("pending-import.json").exists());
    }

    #[test]
    fn import_rechaza_settings_valor_largo() {
        // SEC-5: settings.value de 5000 caracteres supera el tope de 4096.
        let dir = tempfile::tempdir().unwrap();
        let ruta_db = dir.path().join("largo.sqlite3");
        {
            let store = Store::open_en(&ruta_db).unwrap();
            store.set_setting("clave", &"x".repeat(5000)).unwrap();
        }
        let (err, destino) = importar_solo_bd(&dir, "largo.zip", &ruta_db);
        assert_eq!(err.codigo, "INVALID_BACKUP");
        assert!(!destino.join("pending-import.json").exists());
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
