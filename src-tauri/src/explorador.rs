//! Explorador de archivos comprimidos (RAR/ZIP/USHAY): lista sus entradas y
//! extrae una para previsualizarla, sin depender de programas externos.

use serde::{Deserialize, Serialize};
use std::io::{Cursor, Read as _};
use std::path::Path;

use crate::commands::CommandError;

/// Una entrada interna de un archivo comprimido.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntradaArchivo {
    /// Ruta/nombre interno (p. ej. `carpeta/anexo.pdf`).
    pub nombre: String,
    /// Tamaño declarado en bytes.
    pub tamano: u64,
}

/// Entrada extraída y preparada para previsualizar en la interfaz.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntradaExtraida {
    pub nombre: String,
    /// Texto extraído (DOCX/XLSX/TXT/XML…).
    pub texto: Option<String>,
    /// PDF en base64 para renderizarlo con pdf.js.
    pub pdf_base64: Option<String>,
    /// Imagen como data URL.
    pub imagen_data_url: Option<String>,
}

/// Tope de entradas listadas (archivos hostiles o gigantes).
const MAX_ENTRADAS: usize = 500;
/// Tope de bytes extraídos de una entrada (25 MB, igual que un documento).
const MAX_ENTRADA_BYTES: u64 = 25 * 1024 * 1024;

fn error_archivo() -> CommandError {
    CommandError {
        codigo: "INVALID_FILE".to_string(),
        mensaje: "No se pudo leer el archivo comprimido (¿está dañado?).".to_string(),
    }
}

fn error_entrada() -> CommandError {
    CommandError {
        codigo: "NOT_FOUND".to_string(),
        mensaje: "No se encontró esa entrada dentro del archivo.".to_string(),
    }
}

fn error_local() -> CommandError {
    CommandError {
        codigo: "LOCAL_ERROR".to_string(),
        mensaje: "Error al guardar o leer los datos locales.".to_string(),
    }
}

/// Tipo de archivo comprimido reconocido por su firma.
pub fn es_rar(bytes: &[u8]) -> bool {
    bytes.starts_with(b"Rar!\x1a\x07")
}

/// Contenedor OLE (DOC/XLS/MSI antiguos): también es un «archivo de archivos».
fn es_ole(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\xD0\xCF\x11\xE0")
}

/// Lista los flujos internos de un contenedor OLE (DOC, XLS…), como un
/// explorador de archivos.
fn listar_ole(bytes: &[u8]) -> Result<Vec<EntradaArchivo>, CommandError> {
    let mut compuesto =
        cfb::CompoundFile::open(Cursor::new(bytes)).map_err(|_| error_archivo())?;
    let mut salida = Vec::new();
    for entrada in compuesto.walk() {
        if entrada.is_stream() {
            salida.push(EntradaArchivo {
                nombre: entrada.path().to_string_lossy().into_owned(),
                tamano: entrada.len(),
            });
            if salida.len() >= MAX_ENTRADAS {
                break;
            }
        }
    }
    Ok(salida)
}

/// Extrae un flujo interno de un contenedor OLE.
fn extraer_ole(bytes: &[u8], nombre: &str) -> Result<Vec<u8>, CommandError> {
    let mut compuesto =
        cfb::CompoundFile::open(Cursor::new(bytes)).map_err(|_| error_archivo())?;
    let mut flujo = compuesto.open_stream(nombre).map_err(|_| error_entrada())?;
    let mut salida = Vec::new();
    flujo
        .take(MAX_ENTRADA_BYTES)
        .read_to_end(&mut salida)
        .map_err(|_| error_archivo())?;
    Ok(salida)
}

/// Marca temporal en nanosegundos para nombres únicos.
fn nanos_actuales() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Lista las entradas de un archivo comprimido (ZIP o RAR), acotado a
/// [`MAX_ENTRADAS`]. `app_data` se usa para el temporal que exige RAR.
pub fn listar_entradas(
    app_data: &Path,
    bytes: &[u8],
) -> Result<Vec<EntradaArchivo>, CommandError> {
    // RAR por firma; OLE (DOC/XLS) se explora como contenedor; cualquier
    // otro caso lo decide el lector de ZIP (tolera prefijos).
    if es_ole(bytes) {
        return listar_ole(bytes);
    }
    if !es_rar(bytes) {
        return listar_zip(bytes);
    }
    {
            let ruta = escribir_temporal(app_data, bytes, "rar")?;
            let archive = rars::ArchiveReader::read_path(&ruta).map_err(|_| error_archivo())?;
            let mut salida = Vec::new();
            for miembro in archive.members() {
                let meta = miembro.meta;
                let nombre = String::from_utf8_lossy(&meta.name).into_owned();
                if nombre.ends_with('/') {
                    continue; // directorio
                }
                salida.push(EntradaArchivo {
                    nombre,
                    tamano: meta.unpacked_size,
                });
                if salida.len() >= MAX_ENTRADAS {
                    break;
                }
            }
            let _ = std::fs::remove_file(&ruta);
            Ok(salida)
    }
}

fn listar_zip(bytes: &[u8]) -> Result<Vec<EntradaArchivo>, CommandError> {
    let mut zip =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| error_archivo())?;
    let mut salida = Vec::new();
    for i in 0..zip.len() {
        let entrada = zip.by_index(i).map_err(|_| error_archivo())?;
        if entrada.is_dir() {
            continue;
        }
        salida.push(EntradaArchivo {
            nombre: entrada.name().to_string(),
            tamano: entrada.size(),
        });
        if salida.len() >= MAX_ENTRADAS {
            break;
        }
    }
    Ok(salida)
}

/// Extrae UNA entrada del archivo comprimido (por nombre exacto) como bytes.
pub fn extraer_entrada(
    app_data: &Path,
    bytes: &[u8],
    nombre: &str,
) -> Result<Vec<u8>, CommandError> {
    // RAR por firma; OLE (DOC/XLS) se explora como contenedor; cualquier
    // otro caso lo decide el lector de ZIP (tolera prefijos).
    if es_ole(bytes) {
        return extraer_ole(bytes, nombre);
    }
    if !es_rar(bytes) {
        let mut zip =
            zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| error_archivo())?;
        let mut entrada = zip.by_name(nombre).map_err(|_| error_entrada())?;
        let mut salida = Vec::new();
        entrada
            .take(MAX_ENTRADA_BYTES)
            .read_to_end(&mut salida)
            .map_err(|_| error_archivo())?;
        return Ok(salida);
    }
    {
            let ruta = escribir_temporal(app_data, bytes, "rar")?;
            let archive =
                rars::ArchiveReader::read_path(&ruta).map_err(|_| error_archivo())?;
            let dir = app_data.join("explorador").join(nanos_actuales().to_string());
            std::fs::create_dir_all(&dir).map_err(|_| error_local())?;
            let resultado = archive
                .extract_to_dir(&dir, &rars::ExtractDirOptions::default())
                .map_err(|_| error_archivo());
            let salida = resultado.and_then(|_| leer_entrada_extraida(&dir, nombre));
            let _ = std::fs::remove_dir_all(&dir);
            let _ = std::fs::remove_file(&ruta);
            salida
    }
}

/// Lee la entrada `nombre` ya extraída en `dir`, con contención y tope de
/// tamaño (nunca sale del directorio temporal de extracción).
fn leer_entrada_extraida(dir: &Path, nombre: &str) -> Result<Vec<u8>, CommandError> {
    let dir_canon = std::fs::canonicalize(dir).map_err(|_| error_local())?;
    let ruta_entrada = dir_canon.join(nombre);
    let canon = std::fs::canonicalize(&ruta_entrada).map_err(|_| error_entrada())?;
    if !canon.starts_with(&dir_canon) {
        return Err(error_entrada());
    }
    let meta = std::fs::metadata(&canon).map_err(|_| error_entrada())?;
    if meta.len() > MAX_ENTRADA_BYTES {
        return Err(error_archivo());
    }
    std::fs::read(&canon).map_err(|_| error_archivo())
}

/// Parsea cada volumen RAR en memoria, en el orden dado (los volúmenes
/// son archivos independientes: NO se concatenan como el USHAY/ZIP).
fn archivos_rar(partes: &[Vec<u8>]) -> Result<Vec<rars::Archive>, CommandError> {
    partes
        .iter()
        .map(|p| rars::ArchiveReader::read_owned(p.clone()).map_err(|_| error_archivo()))
        .collect()
}

/// Lista las entradas de un RAR multiparte (varios volúmenes en orden),
/// sin duplicar miembros que aparecen en más de un volumen.
pub fn listar_entradas_volumenes(partes: &[Vec<u8>]) -> Result<Vec<EntradaArchivo>, CommandError> {
    let mut salida: Vec<EntradaArchivo> = Vec::new();
    let mut vistos = std::collections::HashSet::new();
    'externo: for archive in archivos_rar(partes)? {
        for miembro in archive.members() {
            let meta = miembro.meta;
            let nombre = String::from_utf8_lossy(&meta.name).into_owned();
            if nombre.ends_with('/') || !vistos.insert(nombre.clone()) {
                continue;
            }
            salida.push(EntradaArchivo {
                nombre,
                tamano: meta.unpacked_size,
            });
            if salida.len() >= MAX_ENTRADAS {
                break 'externo;
            }
        }
    }
    Ok(salida)
}

/// Extrae UNA entrada de un RAR multiparte a un temporal y la devuelve.
pub fn extraer_entrada_volumenes(
    app_data: &Path,
    partes: &[Vec<u8>],
    nombre: &str,
) -> Result<Vec<u8>, CommandError> {
    let archives = archivos_rar(partes)?;
    let dir = app_data.join("explorador").join(nanos_actuales().to_string());
    std::fs::create_dir_all(&dir).map_err(|_| error_local())?;
    let resultado = rars::extract_volumes_to_dir(
        &archives,
        &dir,
        &rars::ExtractDirOptions::default(),
    )
    .map_err(|_| error_archivo());
    let salida = resultado.and_then(|_| leer_entrada_extraida(&dir, nombre));
    let _ = std::fs::remove_dir_all(&dir);
    salida
}

/// Extensión sugerida según la firma del archivo (para renombrar lo que el
/// SERCOP entrega con nombres numéricos). ZIP se afina: DOCX/XLSX también
/// empiezan con `PK`.
pub fn extension_detectada(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"%PDF") {
        return Some("pdf");
    }
    if es_rar(bytes) {
        return Some("rar");
    }
    if let Ok(mut zip) = zip::ZipArchive::new(Cursor::new(bytes)) {
        let mut hay_word = false;
        let mut hay_xl = false;
        for i in 0..zip.len() {
            if let Ok(entrada) = zip.by_index(i) {
                let nombre = entrada.name();
                hay_word |= nombre.starts_with("word/");
                hay_xl |= nombre.starts_with("xl/");
            }
        }
        if hay_word {
            return Some("docx");
        }
        if hay_xl {
            return Some("xlsx");
        }
        return Some("zip");
    }
    if bytes.starts_with(b"\xD0\xCF\x11\xE0") {
        return Some("doc");
    }
    None
}

/// Prepara una entrada extraída para la vista previa: PDF e imágenes se
/// devuelven en base64/data URL (renderizables); el resto como texto.
pub fn preparar_entrada(nombre: &str, datos: &[u8]) -> EntradaExtraida {
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD;
    if datos.starts_with(b"%PDF") {
        return EntradaExtraida {
            nombre: nombre.to_string(),
            texto: None,
            pdf_base64: Some(b64.encode(datos)),
            imagen_data_url: None,
        };
    }
    let mime = if datos.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if datos.starts_with(b"\xFF\xD8\xFF") {
        Some("image/jpeg")
    } else {
        None
    };
    if let Some(mime) = mime {
        return EntradaExtraida {
            nombre: nombre.to_string(),
            texto: None,
            pdf_base64: None,
            imagen_data_url: Some(format!("data:{mime};base64,{}", b64.encode(datos))),
        };
    }
    let ext = nombre.rsplit('.').next().unwrap_or("").to_lowercase();
    let texto = match ext.as_str() {
        "pdf" | "docx" | "xlsx" | "xls" | "doc" | "txt" | "ushay" => {
            crate::analisis::extraer_texto_bytes_seguro(datos, &ext).ok()
        }
        // Solo texto real: nunca binario (mojibake).
        _ if crate::analisis::parece_texto(datos) => {
            Some(String::from_utf8_lossy(datos).into_owned())
        }
        _ => None,
    };
    EntradaExtraida {
        nombre: nombre.to_string(),
        texto,
        pdf_base64: None,
        imagen_data_url: None,
    }
}

/// Escribe `bytes` en un temporal bajo `app_data` y devuelve su ruta.
fn escribir_temporal(
    app_data: &Path,
    bytes: &[u8],
    ext: &str,
) -> Result<std::path::PathBuf, CommandError> {
    let dir = app_data.join("explorador");
    std::fs::create_dir_all(&dir).map_err(|_| error_local())?;
    let ruta = dir.join(format!("{}.{ext}", nanos_actuales()));
    std::fs::write(&ruta, bytes).map_err(|_| error_local())?;
    Ok(ruta)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn zip_bytes(entradas: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opciones = zip::write::SimpleFileOptions::default();
        for (nombre, datos) in entradas {
            zip.start_file(*nombre, opciones).unwrap();
            zip.write_all(datos).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn lista_y_extrae_entradas_de_zip() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = zip_bytes(&[("a.txt", b"hola"), ("b/c.txt", b"mundo")]);
        let entradas = listar_entradas(dir.path(), &bytes).unwrap();
        assert_eq!(entradas.len(), 2);
        assert_eq!(entradas[0].nombre, "a.txt");
        assert_eq!(
            extraer_entrada(dir.path(), &bytes, "b/c.txt").unwrap(),
            b"mundo".to_vec()
        );
    }

    #[test]
    fn rechaza_archivo_desconocido() {
        let dir = tempfile::tempdir().unwrap();
        assert!(listar_entradas(dir.path(), b"no es un archivo comprimido").is_err());
        assert!(extraer_entrada(dir.path(), b"no es un archivo comprimido", "x").is_err());
    }

    #[test]
    fn entrada_inexistente_es_error() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = zip_bytes(&[("a.txt", b"hola")]);
        assert!(extraer_entrada(dir.path(), &bytes, "no-existe.txt").is_err());
    }

    #[test]
    fn prepara_pdf_imagen_y_texto_para_previsualizar() {
        let pdf = preparar_entrada("x.pdf", b"%PDF-1.4 hola");
        assert!(pdf.pdf_base64.is_some());
        assert!(pdf.texto.is_none());
        let png = preparar_entrada("x.png", b"\x89PNG\r\n\x1a\nresto");
        assert!(png
            .imagen_data_url
            .unwrap()
            .starts_with("data:image/png;base64,"));
        let txt = preparar_entrada("x.txt", b"hola mundo");
        assert_eq!(txt.texto.as_deref(), Some("hola mundo"));
    }

    fn volumenes_fixture() -> Vec<Vec<u8>> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/rar-multiparte/volumenes");
        let mut rutas: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "rar"))
            .collect();
        rutas.sort();
        rutas.iter().map(|p| std::fs::read(p).unwrap()).collect()
    }

    #[test]
    fn lista_y_extrae_rar_multiparte() {
        let dir = tempfile::tempdir().unwrap();
        let volumenes = volumenes_fixture();
        assert!(volumenes.len() >= 2, "se esperaban varios volumenes");
        let entradas = listar_entradas_volumenes(&volumenes).unwrap();
        let nombres: Vec<&str> = entradas.iter().map(|e| e.nombre.as_str()).collect();
        assert!(nombres.contains(&"documento1.txt"), "{nombres:?}");
        assert!(nombres.contains(&"documento2.txt"), "{nombres:?}");
        let datos = extraer_entrada_volumenes(dir.path(), &volumenes, "documento1.txt").unwrap();
        let texto = String::from_utf8_lossy(&datos);
        assert!(
            texto.contains("numero 120"),
            "{}",
            &texto[..200.min(texto.len())]
        );
    }
}
