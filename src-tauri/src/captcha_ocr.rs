//! OCR local del CAPTCHA de imagen del Catálogo Electrónico.
//!
//! Usa el modelo ONNX público de ddddocr (`common.onnx` + su charset) ejecutado
//! con tract (Rust puro, sin binarios nativos), con el mismo preprocesado que la
//! implementación original: imagen a escala de grises, alto 64 conservando el
//! aspecto, valores en [0, 1] y decodificación CTC del argmax por paso.
//!
//! El modelo y el charset se distribuyen como recursos de la app
//! (`resources/ocr/`). Si no están disponibles, [`leer_captcha`] devuelve
//! `None` y la interfaz sigue ofreciendo el CAPTCHA manual.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use image::imageops::FilterType;
use tract_onnx::prelude::*;

/// Modelo ONNX ya optimizado y listo para ejecutar.
type Plan = Arc<TypedRunnableModel>;

struct OcrCe {
    plan: Plan,
    /// Clases del modelo (índice de salida → carácter).
    charset: Vec<String>,
}

/// Origen del modelo OCR.
enum Fuente {
    /// Directorio con `common.onnx` y `charset_beta.json` (escritorio).
    Directorio(PathBuf),
    /// Bytes del modelo y del charset (Android: viven dentro del APK).
    Memoria { onnx: Vec<u8>, charset: Vec<u8> },
}

static FUENTE: Mutex<Option<Fuente>> = Mutex::new(None);
static OCR: OnceLock<Option<OcrCe>> = OnceLock::new();

/// Fija el directorio donde están `common.onnx` y `charset_beta.json`
/// (en la app empaquetada de escritorio, el directorio de recursos).
pub fn configurar_dir_modelo(dir: impl Into<PathBuf>) {
    *FUENTE.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(Fuente::Directorio(dir.into()));
}

/// Fija el modelo y el charset como bytes ya leídos (Android, donde los
/// recursos viven dentro del APK y no hay ruta de archivo).
pub fn configurar_modelo_en_memoria(onnx: Vec<u8>, charset: Vec<u8>) {
    *FUENTE.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(Fuente::Memoria { onnx, charset });
}

/// Toma la fuente configurada (una sola vez: así los bytes en memoria se
/// liberan apenas el modelo queda cargado).
fn fuente() -> Option<Fuente> {
    {
        let mut guardia = FUENTE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(f) = guardia.take() {
            return Some(f);
        }
    }
    if let Ok(dir) = std::env::var("COMPRASPUBLICASEC_OCR_DIR") {
        return Some(Fuente::Directorio(PathBuf::from(dir)));
    }
    // En desarrollo/tests: el modelo vive en el propio repositorio.
    #[cfg(debug_assertions)]
    {
        let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("ocr");
        if dev.is_dir() {
            return Some(Fuente::Directorio(dev));
        }
    }
    None
}

fn cargar() -> TractResult<OcrCe> {
    let (modelo, charset_txt) = match fuente() {
        Some(Fuente::Directorio(dir)) => (
            tract_onnx::onnx().model_for_path(dir.join("common.onnx"))?,
            std::fs::read_to_string(dir.join("charset_beta.json"))?,
        ),
        Some(Fuente::Memoria { onnx, charset }) => (
            tract_onnx::onnx().model_for_read(&mut onnx.as_slice())?,
            String::from_utf8(charset)?,
        ),
        None => return Err(TractError::msg("sin modelo OCR configurado")),
    };
    let plan = modelo.into_optimized()?.into_runnable()?;
    let charset: Vec<String> = serde_json::from_str(&charset_txt)?;
    Ok(OcrCe { plan, charset })
}

/// ¿Hay modelo OCR disponible en esta instalación?
pub fn disponible() -> bool {
    OCR.get_or_init(|| cargar().ok()).is_some()
}

/// Lee el texto de un CAPTCHA PNG y devuelve solo letras A-Z (es lo único que
/// acepta el formulario del portal). `None` si el OCR no está disponible o no
/// pudo leer nada.
pub fn leer_captcha(png: &[u8]) -> Option<String> {
    let ocr = OCR.get_or_init(|| cargar().ok()).as_ref()?;

    let imagen = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let (ancho, alto) = imagen.dimensions();
    if ancho == 0 || alto == 0 {
        return None;
    }
    let nuevo_ancho = (ancho as f32 * 64.0 / alto as f32) as u32;
    if nuevo_ancho == 0 {
        return None;
    }
    // Igual que ddddocr: resize LANCZOS a alto 64 y luego grises (ITU-R 601-2).
    let redimensionada = image::imageops::resize(&imagen, nuevo_ancho, 64, FilterType::Lanczos3);
    let datos: Vec<f32> = redimensionada
        .pixels()
        .map(|p| (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0)
        .collect();

    let tensor: Tensor =
        tract_ndarray::Array4::from_shape_vec((1, 1, 64, nuevo_ancho as usize), datos)
            .ok()?
            .into();
    let salida = ocr.plan.run(tvec!(tensor.into())).ok()?;
    let valores = salida[0].to_plain_array_view::<f32>().ok()?;
    // Salida [pasos, lote, clases]: argmax por paso y decodificación CTC
    // (colapsa repetidos y descarta el blank = clase 0).
    let mut texto = String::new();
    let mut anterior = 0usize;
    for paso in 0..valores.shape()[0] {
        let mut mejor = (0usize, f32::MIN);
        for clase in 0..valores.shape()[2] {
            let valor = valores[[paso, 0, clase]];
            if valor > mejor.1 {
                mejor = (clase, valor);
            }
        }
        let indice = mejor.0;
        if indice != anterior && indice != 0 {
            if let Some(caracter) = ocr.charset.get(indice) {
                if let Some(letra) = caracter.chars().next() {
                    let letra = letra.to_ascii_uppercase();
                    if letra.is_ascii_uppercase() {
                        texto.push(letra);
                    }
                }
            }
        }
        anterior = indice;
    }
    (!texto.is_empty()).then_some(texto)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_charset_tiene_las_clases_del_modelo() {
        let ruta = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("ocr")
            .join("charset_beta.json");
        let charset: Vec<String> =
            serde_json::from_str(&std::fs::read_to_string(ruta).unwrap()).unwrap();
        // La salida del modelo tiene 8210 clases (verificado con onnxruntime).
        assert_eq!(charset.len(), 8210);
    }

    #[test]
    fn lee_un_captcha_real_igual_que_ddddocr() {
        // En la app el directorio lo configura `setup()` al arrancar; en el
        // test se configura a mano (necesario también al correr en release).
        configurar_dir_modelo(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("resources")
                .join("ocr"),
        );
        // CAPTCHA real del portal. ddddocr (implementación de referencia)
        // devuelve «EuNA» para esta imagen; acá se filtra a A-Z.
        let png = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/captcha_ce.png"
        ))
        .unwrap();
        let texto = leer_captcha(&png).expect("el OCR debe leer el captcha");
        assert_eq!(texto, "EUNA", "{texto}");
    }
}
