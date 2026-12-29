//! Revisión local de documentos (pliegos/TDR) y análisis con IA local.
//!
//! Todo el procesamiento ocurre en la PC del usuario: los documentos se
//! copian bajo `app_data/analisis/` (copia + texto extraído + último
//! análisis) o `app_data/base-legal/` (corpus normativo opcional), con
//! índices JSON `index.json` por destino (sin cambios de esquema SQLite).
//! El análisis con IA es OPCIONAL y solo contra Ollama en loopback
//! (`http://127.0.0.1:11434`); si no hay modelo local, se devuelve un
//! resumen extractivo básico claramente etiquetado (`extractivo (sin IA)`)
//! sin ninguna cita legal inventada. Jamás se llama a servicios externos.
//!
//! Errores: se construyen `CommandError` genéricos en español (código +
//! mensaje estático), sin eco de rutas ni contenido del usuario, siguiendo
//! el mismo estilo que los adjuntos del pipeline en `commands.rs`.

use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::commands::{CommandError, origen_es_remoto_o_dispositivo};
use crate::sercop::{ProcesoDetalle, SercopClient};

/// Base de Ollama en loopback (único destino de red de este módulo).
pub const OLLAMA_BASE: &str = "http://127.0.0.1:11434";

/// Tamaño máximo de un documento a agregar: 25 MiB (como los adjuntos).
const MAX_BYTES: u64 = 25 * 1024 * 1024;
/// Tope de caracteres de texto extraído que se almacenan por documento.
const MAX_TEXTO_CHARS: usize = 2_000_000;
/// Tope de caracteres que devuelve `leer_texto` al frontend.
const MAX_TEXTO_UI_CHARS: usize = 200_000;
/// Un documento con menos texto legible que esto se rechaza (`SIN_TEXTO`):
/// típicamente un PDF escaneado sin capa de texto.
const MIN_TEXTO_CHARS: usize = 20;
/// Mínimo de texto para dar por analizable un pliego COMPLETO (hasta 6
/// anexos): con menos, el análisis afirmaría ausencias falsas (garantía,
/// plazo, presupuesto…) sobre documentos que no se pudieron leer (caso
/// real: 69 caracteres de ruido ⇒ todas las ausencias reportadas). Mejor
/// el error honesto `SIN_TEXTO`.
const MIN_TEXTO_PLIEGO: usize = 300;
/// Tope de entradas internas extraídas de un anexo comprimido del SOCE.
const MAX_ENTRADAS_ANEXO: usize = 30;
/// Extensiones permitidas para documentos de análisis y de base legal.
const EXTENSIONES: [&str; 7] = ["pdf", "docx", "xlsx", "xls", "doc", "txt", "ushay"];

// ---------------------------------------------------------------------------
// Errores genéricos (sin eco de rutas/contenido)
// ---------------------------------------------------------------------------

fn err(codigo: &str, mensaje: &str) -> CommandError {
    CommandError {
        codigo: codigo.to_string(),
        mensaje: mensaje.to_string(),
    }
}

fn error_archivo_invalido() -> CommandError {
    err("INVALID_FILE", "No se pudo leer el archivo seleccionado.")
}

fn error_tipo_no_permitido() -> CommandError {
    err(
        "INVALID_FILE_TYPE",
        "Tipo de archivo no permitido. Usa PDF, Word, Excel, imágenes o texto.",
    )
}

fn error_muy_grande() -> CommandError {
    err("TOO_LARGE_FILE", "El archivo supera el máximo de 25 MB.")
}

fn error_sin_texto() -> CommandError {
    err(
        "SIN_TEXTO",
        "Este documento no tiene texto legible (puede ser un PDF escaneado).",
    )
}

fn error_no_encontrado() -> CommandError {
    err("NOT_FOUND", "No se encontró el documento.")
}

fn error_local() -> CommandError {
    err("LOCAL_ERROR", "Error al guardar o leer los datos locales.")
}

fn error_respuesta_ia() -> CommandError {
    err(
        "INVALID_RESPONSE",
        "La IA local devolvió una respuesta no válida. Inténtalo de nuevo.",
    )
}

// ---------------------------------------------------------------------------
// Tipos del manifiesto y del análisis
// ---------------------------------------------------------------------------

/// Entrada del manifiesto (`index.json`) de un documento guardado. La
/// comparte el destino de análisis y el de base legal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocEntrada {
    pub id: String,
    pub nombre_original: String,
    /// Ruta POSIX relativa a `app_data`, p. ej. `analisis/<id>/original.pdf`.
    pub ruta_relativa: String,
    pub tamano: u64,
    /// Marca RFC3339 con el instante en que se agregó.
    pub agregado_en: String,
    /// Caracteres del texto extraído almacenado (`texto.txt`).
    pub texto_chars: usize,
    /// `true` si existe `analisis.json` para este documento.
    pub tiene_analisis: bool,
}

/// Documento interno extraído de un `.ushay` a disco (para cotejarlo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentoUshay {
    /// Ruta absoluta del archivo extraído (texto plano `.txt`).
    pub ruta: String,
    /// Nombre interno dentro del ZIP (`proceso.xml`, `12-Anexo-TDR.docx`…).
    pub nombre: String,
}

/// Un criterio revisado en el perfil de integridad del oferente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemIntegridad {
    pub criterio: String,
    pub ok: bool,
    pub detalle: String,
}

/// Certificado de integridad de un oferente (revisión determinista del
/// texto de su perfil/documentos).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertificadoIntegridad {
    /// `true` si todos los criterios se cumplen.
    pub aprobado: bool,
    /// Veredicto legible (aprobado u observado con lo que falta).
    pub veredicto: String,
    pub items: Vec<ItemIntegridad>,
}

/// Revisa el perfil de integridad de un oferente a partir del texto de sus
/// documentos: identificación, habilitación, declaraciones y compromisos.
/// Devuelve un certificado indicando si está bien y, si no, qué falta.
pub fn revisar_perfil_integridad(texto: &str) -> CertificadoIntegridad {
    let normalizado = crate::sercop::sin_tildes(texto).to_lowercase();
    let tiene = |claves: &[&str]| claves.iter().any(|c| normalizado.contains(c));
    let mut items: Vec<ItemIntegridad> = Vec::new();
    let mut push = |criterio: &str, ok: bool, bien: &str, mal: &str| {
        items.push(ItemIntegridad {
            criterio: criterio.to_string(),
            ok,
            detalle: if ok { bien.to_string() } else { mal.to_string() },
        });
    };
    // Criterios oficiales del Perfil de Integridad (R.E-SERCOP-2026-0008,
    // modelo LICO-2026-001 para Licitación de Obras iniciada desde el
    // 16-dic-2026; los procesos previos siguen con el Anexo I de la 0005).
    // SOLO los datos mínimos que pide el propio formulario.
    push(
        "Datos del oferente (nombre o razón social)",
        tiene(&["oferente", "razon social", "denominacion"]),
        "Identifica al oferente.",
        "No identifica al oferente (nombre o razón social).",
    );
    push(
        "RUC del oferente",
        tiene(&["ruc"]),
        "RUC identificado.",
        "No se identificó el RUC.",
    );
    push(
        "Entidad convocante",
        tiene(&["entidad"]),
        "Indica la entidad convocante.",
        "No indica la entidad convocante.",
    );
    push(
        "Código del procedimiento",
        tiene(&["codigo"]),
        "Indica el código del procedimiento.",
        "No indica el código del procedimiento.",
    );
    push(
        "Objeto de la contratación",
        tiene(&["objeto"]),
        "Indica el objeto de la contratación.",
        "No indica el objeto de la contratación.",
    );
    push(
        "Modelo oficial citado (LICO-2026-001)",
        tiene(&["lico-2026-001", "lico 2026 001"]),
        "Cita el modelo LICO-2026-001.",
        "No cita el modelo LICO-2026-001: confirma si el pliego usa el formato nuevo (Licitación de Obras iniciada desde el 16-dic-2026) o el anterior (Anexo I de la Res. 0005).",
    );
    push(
        "Sin corchetes por completar",
        !texto.contains('['),
        "Todos los campos entre corchetes están completados.",
        "Quedan corchetes «[…]» por completar: el perfil no se puede convalidar después de presentado.",
    );
    push(
        "Declaraciones 1-4",
        tiene(&["declaracion 1", "declaracion 2", "declaracion 3", "declaracion 4"]),
        "Incluye las 4 declaraciones.",
        "Faltan las declaraciones 1-4 del modelo.",
    );
    push(
        "Compromiso de denunciar",
        tiene(&["denunci"]),
        "Incluye el compromiso de denunciar.",
        "Falta el compromiso de denunciar ante Fiscalía/SGIP/máxima autoridad.",
    );
    push(
        "Firma electrónica (FirmaEC)",
        tiene(&["firma electronica", "firmaec"]),
        "Indica firma electrónica.",
        "Debe firmarse electrónicamente con FirmaEC; no sirve firma manuscrita escaneada.",
    );
    push(
        "Calidad del suscriptor",
        tiene(&[
            "representante legal",
            "apoderado",
            "procurador comun",
            "por mis propios derechos",
        ]),
        "Identifica quién suscribe (persona natural, representante legal/apoderado o procurador común).",
        "No identifica la calidad del suscriptor (persona natural, representante legal/apoderado o procurador común).",
    );
    push(
        "Estado civil fuera del perfil",
        !tiene(&["estado civil"]),
        "No incluye estado civil (correcto: eso va en la declaración notarial posterior).",
        "Incluye estado civil: eso pertenece a la Declaración Juramentada notarial del adjudicatario, NO al Perfil de Integridad que se firma al ofertar.",
    );

    let fallas: Vec<&str> = items
        .iter()
        .filter(|i| !i.ok)
        .map(|i| i.criterio.as_str())
        .collect();
    let aprobado = fallas.is_empty();
    let veredicto = if aprobado {
        "Certificado de integridad: APROBADO - el perfil cumple los criterios revisados."
            .to_string()
    } else {
        format!(
            "Certificado de integridad: OBSERVADO - revisar: {}.",
            fallas.join(", ")
        )
    };
    CertificadoIntegridad {
        aprobado,
        veredicto,
        items,
    }
}

/// Estado de la IA local (Ollama en loopback) detectada en esta PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InfoIA {    pub disponible: bool,
    pub modelos: Vec<String>,
    pub detalle: String,
}

/// Configuración de un proveedor de IA remoto compatible con OpenAI
/// (el usuario la guarda en Ajustes; vive solo en su equipo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IaRemotaConfig {
    pub base_url: String,
    pub api_key: String,
    pub modelo: String,
}

fn error_ia_config() -> CommandError {
    err(
        "IA_CONFIG_INVALIDA",
        "Revisa la configuración de la API de IA (URL, clave y modelo).",
    )
}

fn error_ia_remota() -> CommandError {
    err(
        "IA_REMOTA_ERROR",
        "No se pudo contactar la API de IA configurada. Revisa la clave, la URL y el modelo en Ajustes.",
    )
}

/// Valida y normaliza una configuración remota: URL recortada sin `/`
/// final; https obligatorio salvo http en loopback (localhost/127.0.0.1/
/// ::1); clave y modelo no vacíos. Errores genéricos sin eco de valores.
fn validar_ia_remota(cfg: &IaRemotaConfig) -> Result<IaRemotaConfig, CommandError> {
    let base_url = cfg.base_url.trim().trim_end_matches('/').to_string();
    let api_key = cfg.api_key.trim().to_string();
    let modelo = cfg.modelo.trim().to_string();
    if api_key.is_empty() || modelo.is_empty() || base_url.is_empty() {
        return Err(error_ia_config());
    }
    let url = reqwest::Url::parse(&base_url).map_err(|_| error_ia_config())?;
    let host = url.host_str().unwrap_or("");
    let es_loopback =
        host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1";
    let esquema_ok = url.scheme() == "https" || (url.scheme() == "http" && es_loopback);
    if !esquema_ok || host.is_empty() {
        return Err(error_ia_config());
    }
    Ok(IaRemotaConfig {
        base_url,
        api_key,
        modelo,
    })
}

/// Cliente HTTP para la API remota: https-only salvo loopback http
/// (ya validado), con el timeout dado.
fn cliente_ia_remota(
    cfg: &IaRemotaConfig,
    timeout: Duration,
) -> Result<reqwest::Client, CommandError> {
    let mut builder = reqwest::Client::builder().timeout(timeout);
    if cfg.base_url.starts_with("https://") {
        builder = builder.https_only(true);
    }
    builder.build().map_err(|_| error_ia_remota())
}

/// Hallazgo de revisión del pliego contra la normativa vigente y los
/// requisitos del documento. `severidad`: `"grave"`, `"medio"` o
/// `"leve"`. Los textos son de presencia/consistencia en el texto
/// analizado, nunca conclusiones legales automáticas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hallazgo {
    pub severidad: String,
    pub titulo: String,
    pub detalle: String,
    /// Fragmento del documento que sustenta el hallazgo (si aplica).
    #[serde(default)]
    pub evidencia: Option<String>,
    /// Fragmento de la base legal local relacionado (si hay pasaje).
    #[serde(default)]
    pub referencia: Option<String>,
    /// Base legal vulnerada citada (solo si consta en pasajes/contexto;
    /// jamás un artículo inventado). `None` en chequeos deterministas.
    #[serde(default)]
    pub base_legal: Option<String>,
    /// Corrección recomendada (plantilla genérica en chequeos
    /// deterministas; del modelo en el camino IA).
    #[serde(default)]
    pub correccion: Option<String>,
}

/// Resultado de un análisis (con IA local o extractivo básico).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalisisIA {
    pub resumen: String,
    pub puntos_clave: Vec<String>,
    pub riesgos: Vec<String>,
    pub plazos: Vec<String>,
    pub montos: Vec<String>,
    /// Modelo usado (`qwen3:4b`, …) o `"extractivo (sin IA)"` sin IA.
    pub modelo: String,
    pub generado_en: String,
    /// `true` solo si el análisis con IA citó pasajes de la base legal.
    /// El fallback extractivo jamás reclama fundamento (`false` siempre).
    pub fundamento: bool,
    /// `true` si el análisis contrastó además los datos oficiales del
    /// proceso (registro OCDS vía la API del SERCOP). `#[serde(default)]`
    /// para que los `analisis.json` guardados antes de este campo sigan
    /// deserializando (quedan en `false`).
    #[serde(default)]
    pub con_contexto_proceso: bool,
    /// Requisitos mínimos/habilitantes exigidos en el texto (vacío si el
    /// modelo no los reportó o son de `analisis.json` previos al campo).
    #[serde(default)]
    pub requisitos_minimos: Vec<String>,
    /// Divergencias concretas pliego↔contrato cuando hay contrato firmado
    /// en el contexto (vacío si no hay contrato o son previos al campo).
    #[serde(default)]
    pub comparacion_contrato: Vec<String>,
    /// Hallazgos de revisión (errores/omisiones detectados) del modelo o
    /// de las comprobaciones deterministas del texto.
    #[serde(default)]
    pub hallazgos: Vec<Hallazgo>,
    /// Veredicto derivado de los hallazgos (ver
    /// [`veredicto_desde_hallazgos`]); vacío en resultados previos.
    #[serde(default)]
    pub veredicto: String,
    /// Aspectos del pliego que cumplen (menciones correctas detectadas
    /// en el texto); vacío en resultados previos al campo.
    #[serde(default)]
    pub aspectos_correctos: Vec<String>,
    /// Cotejo entre el pliego y los documentos de referencia presentes
    /// (Informe de Necesidad, Estudio de Mercado, Especificaciones
    /// Técnicas, Términos de Referencia); vacío sin secciones cotejables.
    #[serde(default)]
    pub contraste_documentos: Vec<String>,
    /// Documentos del expediente que no se encontraron entre los
    /// analizados (checklist determinista); vacío en análisis de un
    /// solo documento o resultados previos al campo.
    #[serde(default)]
    pub checklist_faltantes: Vec<String>,
    /// Comparativa automática de ítems contratados: detalle, CPC y valor
    /// de cada ítem según Especificaciones Técnicas/TDR vs Pliego vs
    /// Contrato; vacío si no hay items con suficiente información.
    #[serde(default)]
    pub comparativa_items: Vec<ItemComparativo>,
    /// Resumen de la comparativa: total ítems cotejados, coincidencias,
    /// divergencias de valor y CPC faltantes.
    #[serde(default)]
    pub comparativa_resumen: String,
    /// Criterios de análisis bajo los cuales se evaluó el documento
    /// (certificación, PAC, términos, informes, estudios de mercado,
    /// datos del proceso, resoluciones, etc.).
    #[serde(default)]
    pub criterios_analisis: Vec<String>,
    /// Análisis por faces: qué aspectos/documentos específicos se revisaron
    /// según la cara/aspecto del proceso (fase preparatoria, ejecución,
    /// cierre, etc.).
    #[serde(default)]
    pub caras_analisis: Vec<String>,
    /// Fases del proceso evaluado: preparatoria, ejecución, cierre,
    /// y los requisitos específicos aplicables a cada fase según la
    /// normativa RGLOSNCP/SERCOP.
    #[serde(default)]
    pub fases_proceso: Vec<String>,
    /// Garantías exigidas en el documento (fiel cumplimiento, anticipo, …).
    #[serde(default)]
    pub garantias_exigidas: Vec<String>,
    /// Parámetros de calificación (puntajes, ponderaciones) del documento.
    #[serde(default)]
    pub parametros_calificacion: Vec<String>,
    /// Equipo mínimo/técnico exigido, con su detalle.
    #[serde(default)]
    pub equipo_tecnico: Vec<String>,
    /// Experiencia del equipo técnico del oferente.
    #[serde(default)]
    pub experiencia_equipo: Vec<String>,
}

/// Un ítem comparado entre documentos (ET/TDR, Pliego y Contrato).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemComparativo {
    /// Detalle/descripción del ítem (normalizado).
    pub detalle: String,
    /// Código CPC del ítem (si se encuentra en alguno de los documentos).
    pub cpc: Option<String>,
    /// Valor según Especificaciones Técnicas / Términos de Referencia.
    pub valor_et_tdr: Option<f64>,
    /// Valor según el Pliego.
    pub valor_pliego: Option<f64>,
    /// Valor según el Contrato / adjudicación.
    pub valor_contrato: Option<f64>,
    /// Diferencia absoluta entre el valor del contrato y el pliego.
    pub diferencia_valor: Option<f64>,
    /// Diferencia porcentual entre el valor del contrato y el pliego.
    pub diferencia_pct: Option<f64>,
    /// Alerta si el CPC no aparece en algún documento clave.
    pub cpc_faltante_en: Vec<String>,
}

/// Destino de almacenamiento de un documento agregado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DestinoAnalisis {
    /// Documentos a revisar: `app_data/analisis/`.
    Analisis,
    /// Corpus normativo opcional: `app_data/base-legal/`.
    Legal,
}

impl DestinoAnalisis {
    fn nombre_dir(self) -> &'static str {
        match self {
            DestinoAnalisis::Analisis => "analisis",
            DestinoAnalisis::Legal => "base-legal",
        }
    }
}

// ---------------------------------------------------------------------------
// Utilidades de texto
// ---------------------------------------------------------------------------

/// Recorta `texto` a `max` caracteres (seguro en límites de carácter).
fn truncar_en(texto: &str, max: usize) -> String {
    if texto.chars().count() <= max {
        return texto.to_string();
    }
    texto.chars().take(max).collect()
}

/// Colapsa 3+ saltos de línea consecutivos en 2.
fn colapsar_saltos(texto: &str) -> String {
    let mut salida = String::with_capacity(texto.len());
    let mut seguidos = 0usize;
    for c in texto.chars() {
        if c == '\n' {
            seguidos += 1;
            if seguidos <= 2 {
                salida.push(c);
            }
        } else {
            seguidos = 0;
            salida.push(c);
        }
    }
    salida
}

fn ahora_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn nanos_actuales() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Stem seguro para el id: solo `[A-Za-z0-9-_]`, hasta 40 caracteres.
/// Vacío tras sanear ⇒ `"documento"`.
fn stem_seguro(stem: &str) -> String {
    let saneado: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .take(40)
        .collect();
    let limpio = saneado.trim_matches('-');
    if limpio.is_empty() {
        "documento".to_string()
    } else {
        limpio.to_string()
    }
}

/// Un id válido es un solo componente seguro (`[A-Za-z0-9-_]`): jamás
/// contiene separadores de ruta ni `..`, así que unirlo a la base nunca
/// puede escapar del directorio del destino.
fn id_valido(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 120
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// Extensión de `ruta` en minúsculas y sin punto; `None` si no tiene.
fn extension_minuscula(ruta: &Path) -> Option<String> {
    ruta.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .filter(|e| !e.is_empty())
}

// ---------------------------------------------------------------------------
// Índice (manifiesto) en disco
// ---------------------------------------------------------------------------

fn dir_destino(app_data: &Path, destino: DestinoAnalisis) -> PathBuf {
    app_data.join(destino.nombre_dir())
}

fn ruta_indice(app_data: &Path, destino: DestinoAnalisis) -> PathBuf {
    dir_destino(app_data, destino).join("index.json")
}

/// Carga el manifiesto del destino. Índice ausente o corrupto ⇒ lista
/// vacía: los archivos en disco NO se borran, solo dejan de listarse
/// (elección deliberada: un índice dañado no debe destruir documentos).
fn cargar_indice(app_data: &Path, destino: DestinoAnalisis) -> Vec<DocEntrada> {
    let ruta = ruta_indice(app_data, destino);
    let Ok(contenido) = fs::read_to_string(&ruta) else {
        return Vec::new();
    };
    serde_json::from_str(&contenido).unwrap_or_default()
}

/// Persiste el manifiesto del destino (crea la carpeta si hace falta).
fn guardar_indice(
    app_data: &Path,
    destino: DestinoAnalisis,
    entradas: &[DocEntrada],
) -> Result<(), CommandError> {
    let base = dir_destino(app_data, destino);
    fs::create_dir_all(&base).map_err(|_| error_local())?;
    let json = serde_json::to_string_pretty(entradas).map_err(|_| error_local())?;
    fs::write(ruta_indice(app_data, destino), json).map_err(|_| error_local())
}

/// Lista los documentos de un destino según su índice. Para documentos de
/// análisis, `tiene_analisis` se recalcula desde la existencia de
/// `analisis.json` en disco (verdad del disco, no del índice guardado).
pub fn listar(app_data: &Path, destino: DestinoAnalisis) -> Vec<DocEntrada> {
    let mut entradas = cargar_indice(app_data, destino);
    if destino == DestinoAnalisis::Analisis {
        for entrada in &mut entradas {
            if id_valido(&entrada.id) {
                entrada.tiene_analisis = dir_destino(app_data, destino)
                    .join(&entrada.id)
                    .join("analisis.json")
                    .exists();
            }
        }
    }
    entradas
}

// ---------------------------------------------------------------------------
// Extracción de texto (todo local)
// ---------------------------------------------------------------------------

/// Extrae el texto de un documento ya copiado al disco de la app.
/// `ext` es la extensión en minúsculas sin punto (`pdf|docx|xlsx|txt`).
/// No impone el mínimo de texto legible: eso lo decide el llamador
/// (`SIN_TEXTO` en `agregar_uno`).
pub fn extraer_texto(ruta: &Path, ext: &str) -> Result<String, CommandError> {
    let bytes = fs::read(ruta).map_err(|_| error_archivo_invalido())?;
    extraer_texto_bytes(&bytes, ext)
}

/// Extrae el texto desde bytes en memoria (misma salida que
/// [`extraer_texto`], más el formato `ushay` de los pliegos SOCE: un ZIP
/// con `proceso.xml` y anexos `.docx`). El PDF usa
/// `pdf_extract::extract_text_from_mem` (pdf-extract 0.12 sí lo trae: no
/// hace falta volcar a un archivo temporal).
pub fn extraer_texto_bytes(bytes: &[u8], ext: &str) -> Result<String, CommandError> {
    match ext.to_ascii_lowercase().as_str() {
        "txt" => Ok(String::from_utf8_lossy(bytes).into_owned()),
        "docx" => extraer_docx_bytes(bytes),
        "doc" => extraer_doc_bytes(bytes),
        "pdf" => match pdf_extract::extract_text_from_mem(bytes) {
            Ok(t) if !t.trim().is_empty() => Ok(t),
            // PDF escaneado (solo imágenes): OCR local con el motor de
            // Windows. Solo para PDF reales de tamaño normal, no basura.
            _ if bytes.len() > 1000 => match ocr_pdf(bytes, MAX_PAGINAS_OCR) {
                Some(t) => Ok(t),
                None => Err(err(
                    "INVALID_FILE",
                    "No se pudo leer el texto del PDF (¿es un PDF escaneado?).",
                )),
            },
            _ => Err(err(
                "INVALID_FILE",
                "No se pudo leer el texto del PDF (¿es un PDF escaneado?).",
            )),
        },
        "xlsx" => extraer_xlsx_bytes(bytes),
        "xls" => extraer_xls_bytes(bytes),
        "ushay" => extraer_ushay_bytes(bytes),
        _ => Err(error_tipo_no_permitido()),
    }
}

/// Igual que [`extraer_texto`] pero en un hilo aparte: las librerías de
/// extracción (pdf-extract/calamine) pueden entrar en pánico con archivos
/// malformados o inusuales; con `panic = "unwind"` el hilo muere y este
/// wrapper devuelve un error normal en vez de tumbar toda la app.
fn extraer_texto_seguro(ruta: &Path, ext: &str) -> Result<String, CommandError> {
    let ruta_propia = ruta.to_path_buf();
    let ext_propia = ext.to_string();
    match std::thread::spawn(move || {
        let bytes = fs::read(&ruta_propia).map_err(|_| error_archivo_invalido())?;
        extraer_texto_bytes(&bytes, &ext_propia)
    })
    .join()
    {
        Ok(resultado) => resultado,
        Err(_) => Err(err(
            "INVALID_FILE",
            "No se pudo leer el texto de este documento (formato no soportado o archivo dañado).",
        )),
    }
}

/// Igual que [`extraer_texto_bytes`] pero en un hilo aparte (para los
/// anexos recién descargados del SOCE, sin pasar por disco).
pub(crate) fn extraer_texto_bytes_seguro(bytes: &[u8], ext: &str) -> Result<String, CommandError> {
    let bytes_propio = bytes.to_vec();
    let ext_propia = ext.to_string();
    match std::thread::spawn(move || extraer_texto_bytes(&bytes_propio, &ext_propia)).join() {
        Ok(resultado) => resultado,
        Err(_) => Err(err(
            "INVALID_FILE",
            "No se pudo leer el texto de este documento (formato no soportado o archivo dañado).",
        )),
    }
}

/// Tope de páginas que el OCR procesa de un PDF escaneado (cada página es
/// una imagen grande; el resto se informa como no leído).
const MAX_PAGINAS_OCR: usize = 5;

/// Script embebido del OCR de PDF con el motor de Windows.
const OCR_PDF_SCRIPT: &str = include_str!("ocr_pdf.ps1");

/// Limpia la salida del script de OCR: descarta la línea `PAGINAS=` y los
/// marcadores de página, y devuelve texto solo si hay algo legible.
fn limpiar_salida_ocr(salida: &str) -> Option<String> {
    let texto: String = salida
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !t.starts_with("PAGINAS=") && !t.starts_with("=== PAGINA")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let texto = texto.trim().to_string();
    (!texto.is_empty()).then_some(texto)
}

/// OCR local de un PDF sin capa de texto con el motor de Windows
/// (`Windows.Media.Ocr`), rasterizando sus páginas con `Windows.Data.Pdf`.
/// Invoca PowerShell con el script embebido; fuera de Windows no hay OCR.
#[cfg(windows)]
fn ocr_pdf(bytes: &[u8], max_paginas: usize) -> Option<String> {
    use std::process::Command;
    let unico = format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let dir = std::env::temp_dir().join(format!("compras-ocr-{unico}"));
    std::fs::create_dir_all(&dir).ok()?;
    let pdf = dir.join("entrada.pdf");
    let script = dir.join("ocr_pdf.ps1");
    let resultado = (|| {
        std::fs::write(&pdf, bytes).ok()?;
        std::fs::write(&script, OCR_PDF_SCRIPT).ok()?;
        let salida = Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script)
            .arg(&pdf)
            .arg(max_paginas.to_string())
            .output()
            .ok()?;
        if !salida.status.success() {
            return None;
        }
        limpiar_salida_ocr(&String::from_utf8_lossy(&salida.stdout))
    })();
    let _ = std::fs::remove_dir_all(&dir);
    resultado
}

#[cfg(not(windows))]
fn ocr_pdf(_bytes: &[u8], _max_paginas: usize) -> Option<String> {
    None
}

/// XML a texto plano: `</w:p>`/`</w:tr>` ⇒ salto de línea y `<w:tab` ⇒
/// tabulador antes de quitar etiquetas, como cortes simples sobre el XML
/// crudo (sin dependencia XML nueva). Desescape en orden seguro: `&amp;`
/// ÚLTIMO para no desescapar dos veces (`&amp;lt;` ⇒ `&lt;`, no `<`).
fn xml_a_texto(xml: &str) -> String {
    let con_saltos = xml
        .replace("</w:p>", "\n")
        .replace("</w:tr>", "\n")
        .replace("<w:tab", "\t");
    // Quitar etiquetas: al ver '<' se salta hasta el '>' inclusive.
    let mut sin_tags = String::with_capacity(con_saltos.len());
    let mut en_tag = false;
    for c in con_saltos.chars() {
        if en_tag {
            if c == '>' {
                en_tag = false;
            }
        } else if c == '<' {
            en_tag = true;
        } else {
            sin_tags.push(c);
        }
    }
    let desescapado = sin_tags
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    colapsar_saltos(&desescapado).trim().to_string()
}

/// DOCX desde bytes: descomprime `word/document.xml` del ZIP y lo pasa por
/// [`xml_a_texto`].
fn extraer_docx_bytes(bytes: &[u8]) -> Result<String, CommandError> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| error_archivo_invalido())?;
    let mut xml = String::new();
    {
        let mut entrada = zip
            .by_name("word/document.xml")
            .map_err(|_| error_archivo_invalido())?;
        entrada
            .read_to_string(&mut xml)
            .map_err(|_| error_archivo_invalido())?;
    }
    Ok(xml_a_texto(&xml))
}

/// Lee una entrada del ZIP acotando su tamaño (5 MB por entrada: el USHAY
/// legítimo trae XML de decenas de KB y DOCX chicos).
fn leer_entrada_zip(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, nombre: &str) -> Option<Vec<u8>> {
    let entrada = zip.by_name(nombre).ok()?;
    let mut datos = Vec::new();
    entrada.take(5_000_000).read_to_end(&mut datos).ok()?;
    Some(datos)
}

/// ¿`token` es un valor base64 del `proceso.xml` USHAY que se puede
/// reemplazar por su texto decodificado? Reglas: longitud ≥4, alfabeto
/// base64 con relleno `=` solo al final (máx. 2) y longitud total
/// múltiplo de 4; para longitud <8 se exige relleno presente (las
/// palabras cortas del español sin `=` no se tocan: `MA==`→"0",
/// `MQ==`→"1", `MDM=`→"03"). El decodificado debe ser UTF-8 válido,
/// sin caracteres de control, ≥90 % imprimible, ≥1 carácter y distinto
/// del token. Los códigos reales (RUC de 13 dígitos, códigos con
/// guiones) no cumplen el conjunto y quedan intactos.
fn valor_base64_decodificado(token: &str) -> Option<String> {
    if token.len() < 4 || token.len() % 4 != 0 {
        return None;
    }
    let bytes = token.as_bytes();
    let pad = bytes.iter().rev().take_while(|&&b| b == b'=').count();
    if pad > 2 || (token.len() < 8 && pad == 0) {
        return None;
    }
    let nucleo = &bytes[..bytes.len() - pad];
    if nucleo.is_empty()
        || !nucleo
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'+' || *b == b'/')
    {
        return None;
    }
    let crudos = crate::soce::base64_decodificar(token)?;
    let texto = String::from_utf8(crudos).ok()?;
    if texto.is_empty() || texto == token || texto.chars().any(|c| c.is_control()) {
        return None;
    }
    let total = texto.chars().count();
    let imprimibles = texto.chars().filter(|c| !c.is_control()).count();
    if (imprimibles as f64) / (total as f64) < 0.9 {
        return None;
    }
    Some(texto)
}

/// Reemplaza, token por token (conservando los separadores), los valores
/// base64 aceptados por [`valor_base64_decodificado`] con su texto. El
/// `proceso.xml` del USHAY guarda así TODOS sus campos (entidad, cargos,
/// fechas…), así que sin esto el texto extraído es ruido ilegible.
fn decodificar_tokens_base64(texto: &str) -> String {
    fn empujar(salida: &mut String, token: &str) {
        match valor_base64_decodificado(token) {
            Some(decodificado) => salida.push_str(&decodificado),
            None => salida.push_str(token),
        }
    }
    let mut salida = String::with_capacity(texto.len());
    let mut token = String::new();
    for ch in texto.chars() {
        if ch.is_whitespace() {
            if !token.is_empty() {
                let token = std::mem::take(&mut token);
                empujar(&mut salida, &token);
            }
            salida.push(ch);
        } else {
            token.push(ch);
        }
    }
    if !token.is_empty() {
        empujar(&mut salida, &token);
    }
    salida
}

/// USHAY (ZIP del pliego SOCE) desde bytes: secciones `== {entrada} ==`
/// con el texto de cada `.xml` (ordenado por nombre; `proceso.xml` primero
/// en la práctica) y de cada `.docx` interno (extraído como DOCX), en ese
/// orden de grupos. El resto (`zip.info`, `.doc`, …) se ignora. Tope total
/// ~1M de caracteres para no inflar la memoria con ZIPs hostiles.
fn extraer_ushay_bytes(bytes: &[u8]) -> Result<String, CommandError> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| error_archivo_invalido())?;
    let mut nombres: Vec<String> = Vec::new();
    for i in 0..zip.len() {
        if let Ok(entrada) = zip.by_index(i) {
            nombres.push(entrada.name().to_string());
        }
    }
    let mut xmls: Vec<String> = nombres
        .iter()
        .filter(|n| n.to_lowercase().ends_with(".xml"))
        .cloned()
        .collect();
    xmls.sort();
    let mut docxs: Vec<String> = nombres
        .iter()
        .filter(|n| n.to_lowercase().ends_with(".docx"))
        .cloned()
        .collect();
    docxs.sort();

    let mut secciones: Vec<String> = Vec::new();
    let mut total_chars = 0usize;
    for nombre in xmls.iter().chain(docxs.iter()) {
        if total_chars > 1_000_000 {
            break;
        }
        let Some(datos) = leer_entrada_zip(&mut zip, nombre) else {
            continue;
        };
        let texto = if nombre.to_lowercase().ends_with(".xml") {
            let xml = String::from_utf8_lossy(&datos).into_owned();
            // Separar nodos de texto vecinos (`><` ⇒ `> <`) antes de pelar
            // etiquetas para que no se peguen las palabras entre nodos.
            // Los valores del proceso.xml vienen en base64: se decodifican
            // token a token (los no aceptados quedan tal cual).
            decodificar_tokens_base64(&xml_a_texto(&xml.replace("><", "> <")))
        } else {
            match extraer_docx_bytes(&datos) {
                Ok(t) => t,
                Err(_) => continue,
            }
        };
        if texto.trim().is_empty() {
            continue;
        }
        total_chars += texto.chars().count();
        secciones.push(format!("== {nombre} ==\n{texto}"));
    }
    Ok(secciones.join("\n\n"))
}

/// ¿Los bytes parecen texto legible? (UTF-8 mayormente válido y sin exceso
/// de caracteres de control). Evita mostrar binario como texto (mojibake).
pub(crate) fn parece_texto(bytes: &[u8]) -> bool {
    let muestra = &bytes[..bytes.len().min(8192)];
    let texto = String::from_utf8_lossy(muestra);
    let total = texto.chars().count().max(1);
    let reemplazos = texto.matches('\u{FFFD}').count();
    let controles = texto
        .chars()
        .filter(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        .count();
    reemplazos * 100 <= total && controles * 20 <= total
}

/// XLS (Excel 97-2003) desde bytes: mismo formato de salida que XLSX.
fn extraer_xls_bytes(bytes: &[u8]) -> Result<String, CommandError> {
    use calamine::Reader as _;

    let mut libro: calamine::Xls<Cursor<&[u8]>> =
        calamine::open_workbook_from_rs(Cursor::new(bytes))
            .map_err(|_| error_archivo_invalido())?;
    let mut salida = String::new();
    for nombre in libro.sheet_names() {
        salida.push_str(&format!("Hoja: {nombre}\n"));
        if let Ok(rango) = libro.worksheet_range(&nombre) {
            for fila in rango.rows() {
                let linea = celdas_a_texto(fila);
                if !linea.is_empty() {
                    salida.push_str(&linea);
                    salida.push('\n');
                }
            }
        }
    }
    if salida.trim().is_empty() {
        return Err(error_sin_texto());
    }
    Ok(salida.trim().to_string())
}

/// DOC (Word 97-2003) desde bytes: lectura del contenedor OLE y extracción
/// heurística de los tramos de texto legibles (UTF-16LE) del flujo
/// `WordDocument`. No reconstruye el formato completo, pero muestra el texto.
fn extraer_doc_bytes(bytes: &[u8]) -> Result<String, CommandError> {
    let mut compuesto =
        cfb::CompoundFile::open(Cursor::new(bytes)).map_err(|_| error_archivo_invalido())?;
    let mut flujo = compuesto
        .open_stream("WordDocument")
        .map_err(|_| error_archivo_invalido())?;
    let mut datos = Vec::new();
    flujo
        .read_to_end(&mut datos)
        .map_err(|_| error_archivo_invalido())?;

    // El texto del .doc va en UTF-16LE mezclado con binario: se conservan
    // los tramos legibles de al menos 4 caracteres.
    let mut salida = String::new();
    let mut tramo = String::new();
    for par in datos.chunks_exact(2) {
        let u = u16::from_le_bytes([par[0], par[1]]);
        match char::from_u32(u as u32) {
            Some(c) if (c >= ' ' && c != '\u{7f}') || c == '\n' || c == '\r' || c == '\t' => {
                tramo.push(c);
            }
            _ => {
                if tramo.trim().chars().count() >= 4 {
                    salida.push_str(tramo.trim());
                    salida.push('\n');
                }
                tramo.clear();
            }
        }
    }
    if tramo.trim().chars().count() >= 4 {
        salida.push_str(tramo.trim());
    }
    if salida.trim().is_empty() {
        return Err(error_sin_texto());
    }
    Ok(salida.trim().to_string())
}

/// Une las celdas no vacías de una fila con `" | "`.
fn celdas_a_texto(celdas: &[calamine::Data]) -> String {
    celdas
        .iter()
        .map(|c| c.to_string().trim().to_string())
        .filter(|c| !c.is_empty())
        .collect::<Vec<_>>()
        .join(" | ")
}

/// XLSX desde bytes: por cada hoja, una línea `Hoja: <nombre>` y una
/// línea por fila con sus celdas unidas por `celdas_a_texto`.
fn extraer_xlsx_bytes(bytes: &[u8]) -> Result<String, CommandError> {
    use calamine::Reader as _;

    let mut libro: calamine::Xlsx<Cursor<&[u8]>> =
        calamine::open_workbook_from_rs(Cursor::new(bytes))
            .map_err(|_| error_archivo_invalido())?;
    let mut salida = String::new();
    for nombre in libro.sheet_names() {
        salida.push_str(&format!("Hoja: {nombre}\n"));
        if let Ok(rango) = libro.worksheet_range(&nombre) {
            for fila in rango.rows() {
                let linea = celdas_a_texto(fila);
                if !linea.is_empty() {
                    salida.push_str(&linea);
                    salida.push('\n');
                }
            }
        }
    }
    Ok(salida.trim().to_string())
}

// ---------------------------------------------------------------------------
// Agregar / eliminar / leer documentos
// ---------------------------------------------------------------------------

/// Genera un id libre en el destino (`doc-<nanos>-<stem saneado>`),
/// reintentando con timestamps nuevos si la carpeta ya existe (como el
/// patrón `destino_libree` de los adjuntos: jamás reutilizar un id).
fn id_libre(app_data: &Path, destino: DestinoAnalisis, stem: &str) -> Result<String, CommandError> {
    for _ in 0..5 {
        let id = format!("doc-{}-{}", nanos_actuales(), stem_seguro(stem));
        if !dir_destino(app_data, destino).join(&id).exists() {
            return Ok(id);
        }
    }
    Err(error_archivo_invalido())
}

/// Agrega UN archivo al destino: allowlist por extensión → metadatos y
/// tamaño → canónico → copia a `analisis/<id>/original<ext>` → extracción
/// de texto a `texto.txt`. Si la extracción falla (o el texto es < 20
/// caracteres), se borra la carpeta creada: jamás quedan huérfanos.
fn agregar_uno(
    app_data: &Path,
    ruta_origen: &Path,
    destino: DestinoAnalisis,
) -> Result<DocEntrada, CommandError> {
    if origen_es_remoto_o_dispositivo(ruta_origen) {
        return Err(error_tipo_no_permitido());
    }
    // (1) Allowlist por la extensión declarada del origen (sin tocar disco).
    let ext_declarada = extension_minuscula(ruta_origen).unwrap_or_default();
    if !EXTENSIONES.contains(&ext_declarada.as_str()) {
        return Err(error_tipo_no_permitido());
    }
    // (2) Origen: debe existir, ser archivo y no superar el máximo.
    let meta = fs::metadata(ruta_origen).map_err(|_| error_archivo_invalido())?;
    if !meta.is_file() {
        return Err(error_archivo_invalido());
    }
    if meta.len() > MAX_BYTES {
        return Err(error_muy_grande());
    }
    // (3) Canónico (error genérico: sin rutas en el mensaje) y allowlist
    // también sobre su extensión real (un enlace miente por su destino).
    let canonical = fs::canonicalize(ruta_origen).map_err(|_| error_archivo_invalido())?;
    let ext = extension_minuscula(&canonical).unwrap_or_default();
    if !EXTENSIONES.contains(&ext.as_str()) {
        return Err(error_tipo_no_permitido());
    }
    // Nota: NO se re-aplica `origen_es_remoto_o_dispositivo` al canónico:
    // en Windows `canonicalize` antepone `\\?\`, que esa función marca
    // como remoto. Como en `adjuntar_archivo`, el chequeo remoto va
    // sobre la ruta ORIGINAL (ya hecho arriba) y el canónico solo
    // aporta la extensión real.
    // (4) Nombre visible: el del archivo real (recortado a 200 como en
    // adjuntos) y stem saneado para el id.
    let nombre_original = canonical
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let nombre_visible: String = nombre_original.chars().take(200).collect();
    let nombre_visible = if nombre_visible.is_empty() {
        "archivo".to_string()
    } else {
        nombre_visible
    };
    let stem = canonical
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("documento")
        .to_string();

    // (5) Id libre y carpeta destino.
    let id = id_libre(app_data, destino, &stem)?;
    let dir_doc = dir_destino(app_data, destino).join(&id);
    fs::create_dir_all(&dir_doc).map_err(|_| error_local())?;
    let nombre_copiado = format!("original.{ext}");
    let ruta_copia = dir_doc.join(&nombre_copiado);
    let ruta_relativa = format!("{}/{}/{}", destino.nombre_dir(), id, nombre_copiado);

    // (6) Copia (canónico → `original<ext>`), con cota posterior.
    let copiado = match fs::copy(&canonical, &ruta_copia) {
        Ok(n) => n,
        Err(_) => {
            let _ = fs::remove_dir_all(&dir_doc);
            return Err(error_archivo_invalido());
        }
    };
    if copiado > MAX_BYTES {
        let _ = fs::remove_dir_all(&dir_doc);
        return Err(error_muy_grande());
    }

    // (7) Texto desde la COPIA; si falla o es ilegible (< 20 caracteres),
    // se borra la carpeta completa (copia huérfana jamás).
    let texto = match extraer_texto_seguro(&ruta_copia, &ext) {
        Ok(t) => t,
        Err(e) => {
            let _ = fs::remove_dir_all(&dir_doc);
            return Err(e);
        }
    };
    if texto.trim().chars().count() < MIN_TEXTO_CHARS {
        let _ = fs::remove_dir_all(&dir_doc);
        return Err(error_sin_texto());
    }
    let texto_guardado = truncar_en(texto.trim(), MAX_TEXTO_CHARS);
    if fs::write(dir_doc.join("texto.txt"), &texto_guardado).is_err() {
        let _ = fs::remove_dir_all(&dir_doc);
        return Err(error_local());
    }

    Ok(DocEntrada {
        id,
        nombre_original: nombre_visible,
        ruta_relativa,
        tamano: copiado,
        agregado_en: ahora_rfc3339(),
        texto_chars: texto_guardado.chars().count(),
        tiene_analisis: false,
    })
}

/// Agrega documentos al destino indicado. Semántica de éxito parcial: se
/// conservan los que funcionaron y se devuelven sus entradas; solo si
/// TODOS fallan se devuelve el primer error (genérico, sin rutas).
pub fn agregar_documentos(
    app_data: &Path,
    raices: &[PathBuf],
    destino: DestinoAnalisis,
) -> Result<Vec<DocEntrada>, CommandError> {
    let mut agregados: Vec<DocEntrada> = Vec::new();
    let mut primer_error: Option<CommandError> = None;
    for ruta in raices {
        match agregar_uno(app_data, ruta, destino) {
            Ok(entrada) => agregados.push(entrada),
            Err(e) => {
                if primer_error.is_none() {
                    primer_error = Some(e);
                }
            }
        }
    }
    if agregados.is_empty() {
        return Err(primer_error.unwrap_or_else(error_archivo_invalido));
    }
    let mut indice = cargar_indice(app_data, destino);
    indice.extend(agregados.iter().cloned());
    guardar_indice(app_data, destino, &indice)?;
    Ok(agregados)
}

/// Une partes de un archivo dividido: cada parte puede traer delante el
/// mismo manifiesto de texto (`part0.ushay:<sha1>;…`) antes de los datos.
/// La longitud del manifiesto se toma de la primera parte (donde el ZIP
/// empieza justo después) y se descarta en todas.
pub fn unir_partes(partes: &[Vec<u8>]) -> Vec<u8> {
    let manifiesto: Option<usize> = partes.first().and_then(|primera| {
        if primera.starts_with(b"PK") || primera.starts_with(b"Rar!") {
            return None;
        }
        let limite = primera.len().min(4096);
        primera[..limite]
            .windows(4)
            .position(|w| w == b"PK\x03\x04")
    });
    let mut salida = Vec::new();
    for (i, parte) in partes.iter().enumerate() {
        let salto = match manifiesto {
            Some(l)
                if i == 0
                    || (parte.len() >= l
                        && parte.starts_with(&partes[0][..16.min(l)])) =>
            {
                l
            }
            _ => 0,
        };
        if parte.len() > salto {
            salida.extend_from_slice(&parte[salto..]);
        }
    }
    salida
}

/// Desempaqueta un `.ushay` ya guardado: registra cada documento interno
/// (xml/docx con texto suficiente) como una entrada independiente del
/// mismo destino, para poder previsualizarlos y analizarlos por separado.
/// Devuelve las entradas nuevas. Id ausente o archivo no `.ushay` ⇒ error.
pub fn desempaquetar_ushay(
    app_data: &Path,
    destino: DestinoAnalisis,
    ids: &[String],
) -> Result<Vec<DocEntrada>, CommandError> {
    if ids.is_empty() || ids.iter().any(|id| !id_valido(id)) {
        return Err(error_no_encontrado());
    }
    let mut indice = cargar_indice(app_data, destino);
    let mut partes: Vec<DocEntrada> = Vec::new();
    for id in ids {
        let doc = indice
            .iter()
            .find(|e| e.id == *id)
            .cloned()
            .ok_or_else(error_no_encontrado)?;
        if !doc.nombre_original.to_lowercase().ends_with(".ushay") {
            return Err(error_tipo_no_permitido());
        }
        partes.push(doc);
    }
    // Un USHAY puede venir en partes (part0, part1…): se unen en orden.
    let mut leidas: Vec<Vec<u8>> = Vec::new();
    for parte in &partes {
        leidas.push(
            fs::read(app_data.join(&parte.ruta_relativa))
                .map_err(|_| error_archivo_invalido())?,
        );
    }
    let bytes = unir_partes(&leidas);
    let nombre_padre: String = partes
        .iter()
        .map(|p| p.nombre_original.as_str())
        .collect::<Vec<_>>()
        .join(" + ");
    let mut zip =
        zip::ZipArchive::new(Cursor::new(&bytes[..])).map_err(|_| error_archivo_invalido())?;

    let mut nombres: Vec<String> = Vec::new();
    for i in 0..zip.len() {
        if let Ok(entrada) = zip.by_index(i) {
            nombres.push(entrada.name().to_string());
        }
    }
    let mut xmls: Vec<String> = nombres
        .iter()
        .filter(|n| n.to_lowercase().ends_with(".xml"))
        .cloned()
        .collect();
    xmls.sort();
    let mut docxs: Vec<String> = nombres
        .iter()
        .filter(|n| n.to_lowercase().ends_with(".docx"))
        .cloned()
        .collect();
    docxs.sort();

    let mut nuevos: Vec<DocEntrada> = Vec::new();
    let mut total_chars = 0usize;
    for nombre in xmls.iter().chain(docxs.iter()) {
        if total_chars > 1_000_000 {
            break;
        }
        let Some(datos) = leer_entrada_zip(&mut zip, nombre) else {
            continue;
        };
        let es_xml = nombre.to_lowercase().ends_with(".xml");
        let texto = if es_xml {
            let xml = String::from_utf8_lossy(&datos).into_owned();
            decodificar_tokens_base64(&xml_a_texto(&xml.replace("><", "> <")))
        } else {
            match extraer_docx_bytes(&datos) {
                Ok(t) => t,
                Err(_) => continue,
            }
        };
        if texto.trim().chars().count() < MIN_TEXTO_CHARS {
            continue;
        }
        total_chars += texto.chars().count();
        let ext = if es_xml { "xml" } else { "docx" };
        let hoja = nombre.rsplit('/').next().unwrap_or(nombre);
        let nuevo_id = id_libre(app_data, destino, hoja)?;
        let dir_doc = dir_destino(app_data, destino).join(&nuevo_id);
        fs::create_dir_all(&dir_doc).map_err(|_| error_local())?;
        let nombre_copiado = format!("original.{ext}");
        if fs::write(dir_doc.join(&nombre_copiado), &datos).is_err() {
            let _ = fs::remove_dir_all(&dir_doc);
            continue;
        }
        let texto_guardado = truncar_en(texto.trim(), MAX_TEXTO_CHARS);
        if fs::write(dir_doc.join("texto.txt"), &texto_guardado).is_err() {
            let _ = fs::remove_dir_all(&dir_doc);
            continue;
        }
        let nombre_visible: String = format!("{} » {}", nombre_padre, nombre)
            .chars()
            .take(200)
            .collect();
        nuevos.push(DocEntrada {
            id: nuevo_id.clone(),
            nombre_original: nombre_visible,
            ruta_relativa: format!("{}/{}/{}", destino.nombre_dir(), nuevo_id, nombre_copiado),
            tamano: datos.len() as u64,
            agregado_en: ahora_rfc3339(),
            texto_chars: texto_guardado.chars().count(),
            tiene_analisis: false,
        });
    }

    if !nuevos.is_empty() {
        indice.extend(nuevos.iter().cloned());
        guardar_indice(app_data, destino, &indice)?;
    }
    Ok(nuevos)
}

/// Desempaqueta un `.ushay` de una ruta arbitraria (sin registrarlo en el
/// índice) a archivos de TEXTO bajo `app_data/ushay_extraido/<n>/`, y
/// devuelve sus rutas absolutas para poder cotejarlos con el resto de
/// documentos (el cotejo lee texto plano de forma segura).
pub fn desempaquetar_ushay_rutas(
    app_data: &Path,
    ruta: &Path,
) -> Result<Vec<DocumentoUshay>, CommandError> {
    let bytes = fs::read(ruta).map_err(|_| error_archivo_invalido())?;
    let mut zip =
        zip::ZipArchive::new(Cursor::new(&bytes[..])).map_err(|_| error_archivo_invalido())?;

    let mut nombres: Vec<String> = Vec::new();
    for i in 0..zip.len() {
        if let Ok(entrada) = zip.by_index(i) {
            nombres.push(entrada.name().to_string());
        }
    }
    let mut xmls: Vec<String> = nombres
        .iter()
        .filter(|n| n.to_lowercase().ends_with(".xml"))
        .cloned()
        .collect();
    xmls.sort();
    let mut docxs: Vec<String> = nombres
        .iter()
        .filter(|n| n.to_lowercase().ends_with(".docx"))
        .cloned()
        .collect();
    docxs.sort();

    let base = app_data
        .join("ushay_extraido")
        .join(nanos_actuales().to_string());
    fs::create_dir_all(&base).map_err(|_| error_local())?;

    let mut salida: Vec<DocumentoUshay> = Vec::new();
    let mut total_chars = 0usize;
    for (i, nombre) in xmls.iter().chain(docxs.iter()).enumerate() {
        if total_chars > 1_000_000 {
            break;
        }
        let Some(datos) = leer_entrada_zip(&mut zip, nombre) else {
            continue;
        };
        let es_xml = nombre.to_lowercase().ends_with(".xml");
        let texto = if es_xml {
            let xml = String::from_utf8_lossy(&datos).into_owned();
            decodificar_tokens_base64(&xml_a_texto(&xml.replace("><", "> <")))
        } else {
            match extraer_docx_bytes(&datos) {
                Ok(t) => t,
                Err(_) => continue,
            }
        };
        if texto.trim().chars().count() < MIN_TEXTO_CHARS {
            continue;
        }
        total_chars += texto.chars().count();
        let hoja = nombre.rsplit('/').next().unwrap_or(nombre);
        let archivo = format!("{i:02}-{}.txt", stem_seguro(hoja));
        let destino = base.join(&archivo);
        fs::write(&destino, truncar_en(texto.trim(), MAX_TEXTO_CHARS))
            .map_err(|_| error_local())?;
        salida.push(DocumentoUshay {
            ruta: destino.to_string_lossy().into_owned(),
            nombre: hoja.to_string(),
        });
    }
    Ok(salida)
}

/// Elimina un documento del destino: valida el id (un solo componente
/// seguro), borra su carpeta completa y su entrada del índice.
/// Id inválido o ausente ⇒ `NOT_FOUND` genérico.
pub fn eliminar(app_data: &Path, destino: DestinoAnalisis, id: &str) -> Result<(), CommandError> {
    if !id_valido(id) {
        return Err(error_no_encontrado());
    }
    let mut indice = cargar_indice(app_data, destino);
    let pos = indice
        .iter()
        .position(|e| e.id == id)
        .ok_or_else(error_no_encontrado)?;
    indice.remove(pos);
    let _ = fs::remove_dir_all(dir_destino(app_data, destino).join(id));
    guardar_indice(app_data, destino, &indice)
}

/// Lee el texto extraído de un documento (tope: primeros 200 000
/// caracteres, para el modal del frontend).
pub fn leer_texto(
    app_data: &Path,
    destino: DestinoAnalisis,
    id: &str,
) -> Result<String, CommandError> {
    if !id_valido(id) {
        return Err(error_no_encontrado());
    }
    let indice = cargar_indice(app_data, destino);
    if !indice.iter().any(|e| e.id == id) {
        return Err(error_no_encontrado());
    }
    let contenido = fs::read_to_string(dir_destino(app_data, destino).join(id).join("texto.txt"))
        .map_err(|_| error_no_encontrado())?;
    Ok(truncar_en(&contenido, MAX_TEXTO_UI_CHARS))
}

// ---------------------------------------------------------------------------
// Recuperación de pasajes de la base legal (solape de palabras clave)
// ---------------------------------------------------------------------------

/// Stopwords cortas en español excluidas de los tokens del documento.
const STOPWORDS: [&str; 24] = [
    "de", "la", "el", "en", "y", "a", "los", "del", "se", "las", "por", "un", "para", "con", "no",
    "una", "su", "al", "lo", "como", "más", "mas", "es", "o",
];

/// Tokens del texto: palabras en minúscula (separadas por cualquier cosa
/// que no sea alfanumérico Unicode), longitud ≥ 4, sin stopwords.
fn tokens_significativos(texto: &str) -> HashSet<String> {
    texto
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.chars().count() >= 4)
        .filter(|t| !STOPWORDS.contains(t))
        .map(|t| t.to_string())
        .collect()
}

/// Párrafos de un texto (separados por líneas en blanco), recortados y
/// con al menos 40 caracteres.
fn parrafos(texto: &str) -> Vec<String> {
    let normalizado = texto.replace("\r\n", "\n");
    normalizado
        .split("\n\n")
        .map(|p| p.trim().to_string())
        .filter(|p| p.chars().count() >= 40)
        .collect()
}

/// Recupera los pasajes del corpus más relevantes para `texto_doc` por
/// solape de palabras: puntúa cada párrafo nuevo sumando las ocurrencias
/// (por palabra completa, en minúsculas) de los tokens distintos del
/// documento, ordena descendente y toma el top `max_pasajes` sin pasar
/// de `max_chars`. Cada pasaje va como `[P{i}] ({nombre}) {párrafo}`.
pub fn pasajes_relevantes(
    texto_doc: &str,
    corpus: &[(String, String)],
    max_pasajes: usize,
    max_chars: usize,
) -> Vec<String> {
    let tokens_doc = tokens_significativos(texto_doc);
    if tokens_doc.is_empty() || max_pasajes == 0 || max_chars == 0 {
        return Vec::new();
    }
    let mut candidatos: Vec<(usize, String, String)> = Vec::new();
    for (nombre, texto_corpus) in corpus {
        for parrafo in parrafos(texto_corpus) {
            let minusculas = parrafo.to_lowercase();
            let palabras: Vec<&str> = minusculas
                .split(|c: char| !c.is_alphanumeric())
                .filter(|t| !t.is_empty())
                .collect();
            if palabras.is_empty() {
                continue;
            }
            let mut puntaje = 0usize;
            for palabra in &palabras {
                if tokens_doc.contains(*palabra) {
                    puntaje += 1;
                }
            }
            if puntaje > 0 {
                candidatos.push((puntaje, nombre.clone(), parrafo));
            }
        }
    }
    // Orden estable descendente: en empate manda el orden del corpus.
    candidatos.sort_by(|a, b| b.0.cmp(&a.0));

    let mut salida: Vec<String> = Vec::new();
    let mut acumuladas = 0usize;
    for (_, nombre, parrafo) in candidatos.iter().take(max_pasajes) {
        let formateado = format!("[P{}] ({}) {}", salida.len() + 1, nombre, parrafo);
        let len = formateado.chars().count();
        if acumuladas > 0 && acumuladas + len > max_chars {
            break;
        }
        if acumuladas == 0 && len > max_chars {
            salida.push(truncar_en(&formateado, max_chars));
            break;
        }
        acumuladas += len;
        salida.push(formateado);
    }
    salida
}

/// Temas normativos siempre buscados en el corpus (normalizados, sin
/// tildes): aunque el documento no los mencione, sus pasajes anclan la
/// revisión de garantías, anticipos, plazos, multas, presupuesto,
/// requisitos habilitantes, experiencia, patrimonio, forma de pago,
/// vigencia, evaluación y cronograma.
const TEMAS_PASAJES_AMPLIADOS: [&str; 12] = [
    "garantia",
    "anticipo",
    "plazo",
    "multa",
    "presupuesto referencial",
    "requisito habilitante",
    "experiencia",
    "patrimonio",
    "forma de pago",
    "vigencia",
    "evaluacion",
    "cronograma",
];

/// Pasajes base ([`pasajes_relevantes`] 6/6000) aumentados por tema: por
/// cada tema de [`TEMAS_PASAJES_AMPLIADOS`] se agrega el primer párrafo
/// del corpus que lo menciona y no esté ya incluido (dedupe por prefijo
/// del párrafo), hasta `6 + 12` pasajes y ~12000 caracteres en total.
fn pasajes_ampliados(texto_doc: &str, corpus: &[(String, String)]) -> Vec<String> {
    let mut salida = pasajes_relevantes(texto_doc, corpus, 6, 6000);
    let mut caracteres: usize = salida.iter().map(|p| p.chars().count()).sum();
    'temas: for tema in TEMAS_PASAJES_AMPLIADOS {
        if salida.len() >= 18 {
            break;
        }
        for (nombre, texto_corpus) in corpus {
            for parrafo in parrafos(texto_corpus) {
                if !crate::sercop::sin_tildes(&parrafo)
                    .to_lowercase()
                    .contains(tema)
                {
                    continue;
                }
                let prefijo: String = parrafo.trim().chars().take(80).collect();
                if prefijo.is_empty() || salida.iter().any(|p| p.contains(&prefijo)) {
                    continue;
                }
                let formateado = format!("[P{}] ({}) {}", salida.len() + 1, nombre, parrafo);
                let largo = formateado.chars().count();
                if caracteres > 0 && caracteres + largo > 12_000 {
                    break 'temas;
                }
                caracteres += largo;
                salida.push(formateado);
                break;
            }
        }
    }
    salida
}

// ---------------------------------------------------------------------------
// Resumen extractivo básico (sin IA)
// ---------------------------------------------------------------------------

/// Oraciones del texto: se aplana el salto de línea a espacio y se corta
/// en `". "`, conservando la oración sin el punto final.
fn oraciones(texto: &str) -> Vec<String> {
    let plano = texto.replace("\r\n", "\n").replace('\n', " ");
    plano
        .split(". ")
        .map(|s| s.trim().trim_end_matches('.').trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// ¿`token` parece basura base64/binaria sin decodificar (blob largo)?
/// Criterio simple: longitud ≥24 con alfabeto base64 (con o sin `=`), o
/// longitud ≥40 totalmente alfanumérica (ninguna palabra real del
/// español llega a tanto sin espacios). Se ignora puntuación final.
fn token_parece_basura(token: &str) -> bool {
    let token = token.trim_end_matches(['.', ',', ';', ':']);
    let largo = token.chars().count();
    if largo >= 24
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
    {
        return true;
    }
    largo >= 40 && token.chars().all(|c| c.is_alphanumeric())
}

/// Token hexadecimal largo (≥16 dígitos hex: hashes md5 y similares
/// que sobreviven como chatarra del `proceso.xml`).
fn token_es_hex_largo(token: &str) -> bool {
    let token = token.trim_end_matches(['.', ',', ';', ':']);
    token.chars().count() >= 16 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Token corto con relleno base64 (`MA==`, `MQ==`, `MDM=`…): alfabeto
/// base64 de 4..=11 caracteres terminado en `=`/`==`.
fn token_es_corto_con_relleno(token: &str) -> bool {
    let token = token.trim_end_matches(['.', ',', ';', ':']);
    let largo = token.chars().count();
    (4..=11).contains(&largo)
        && token.ends_with('=')
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
}

/// Limpia artefactos tipográficos de DOCX: los glifos de uso privado
/// (U+E000..U+F8FF, p. ej. el bullet `` de Wingdings) se vuelven
/// "- ", los espacios se colapsan a uno solo y se quitan los
/// encabezados de sección `== … ==` pegados al inicio de la oración.
fn limpiar_glifos(texto: &str) -> String {
    let mut salida = String::with_capacity(texto.len());
    for c in texto.chars() {
        if ('\u{E000}'..='\u{F8FF}').contains(&c) {
            salida.push_str("- ");
        } else {
            salida.push(c);
        }
    }
    // Quita encabezados `== título ==` / `=== título ===` pegados al
    // inicio (uno o varios, saltando corridas completas de '=').
    let mut limpia: &str = &salida;
    loop {
        let t = limpia.trim_start();
        if !t.starts_with('=') {
            limpia = t;
            break;
        }
        let tras_apertura = t.trim_start_matches('=');
        match tras_apertura.find("==") {
            Some(pos) => {
                limpia = tras_apertura[pos..].trim_start_matches('=');
            }
            None => {
                limpia = tras_apertura;
                break;
            }
        }
    }
    limpia.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Quita la sección `proceso.xml` de un texto de USHAY/bundle (desde su
/// encabezado `== proceso.xml ==` hasta el siguiente encabezado `==`):
/// es metadato del sistema, no prosa del pliego, y no debe contar ni
/// como resumen ni como menciones en las comprobaciones.
fn sin_seccion_proceso_xml(texto: &str) -> String {
    let mut fuera = false;
    let mut salida: Vec<&str> = Vec::new();
    for linea in texto.lines() {
        if linea.contains("proceso.xml") && linea.contains("==") {
            fuera = true;
            continue;
        }
        if fuera {
            if linea.trim_start().starts_with("==") {
                fuera = false;
            } else {
                continue;
            }
        }
        salida.push(linea);
    }
    salida.join("\n")
}

/// Una oración es basura si trae un token largo/hex, ≥2 tokens cortos
/// con relleno base64, o ≥3 tokens cortos que decodifican a texto
/// imprimible (restos de blobs sin decodificar).
fn oracion_es_basura(oracion: &str) -> bool {
    let tokens: Vec<&str> = oracion.split_whitespace().collect();
    if tokens
        .iter()
        .any(|t| token_parece_basura(t) || token_es_hex_largo(t))
    {
        return true;
    }
    if tokens
        .iter()
        .filter(|t| token_es_corto_con_relleno(t))
        .count()
        >= 2
    {
        return true;
    }
    tokens
        .iter()
        .filter(|t| {
            let t = t.trim_end_matches(['.', ',', ';', ':']);
            (4..=11).contains(&t.chars().count()) && valor_base64_decodificado(t).is_some()
        })
        .count()
        >= 3
}

/// Oraciones legibles y limpias (sin glifos privados): la cabeza de un
/// USHAY sin decodificar (o de un DOCX con blobs embebidos) no debe
/// contaminar el extractivo.
fn oraciones_legibles(texto: &str) -> Vec<String> {
    oraciones(texto)
        .into_iter()
        .filter(|o| !oracion_es_basura(o))
        .map(|o| limpiar_glifos(&o))
        .filter(|o| !o.is_empty())
        .collect()
}

/// Resumen extractivo legible: primeras 1–2 oraciones legibles del texto
/// completo (hasta ~280 caracteres). Sin ninguna oración legible ⇒
/// frase genérica honesta, jamás volcado de texto crudo.
fn resumen_legible(texto: &str) -> String {
    let mut salida = String::new();
    for oracion in oraciones_legibles(texto) {
        if salida.is_empty() {
            salida = oracion;
            if salida.chars().count() >= 280 {
                break;
            }
            continue;
        }
        if salida.chars().count() + 1 + oracion.chars().count() > 280 {
            break;
        }
        salida.push(' ');
        salida.push_str(&oracion);
    }
    if salida.is_empty() {
        let n = texto.chars().count();
        format!("El documento tiene {n} caracteres de texto, sin oraciones legibles para resumir.")
    } else {
        truncar_en(&salida, 280)
    }
}

/// Oraciones que contienen alguna de `claves` (sin distinción de
/// mayúsculas), hasta `max`, recortadas a 200 caracteres.
fn oraciones_con(todas: &[String], claves: &[&str], max: usize) -> Vec<String> {
    let mut salida = Vec::new();
    for oracion in todas {
        if salida.len() >= max {
            break;
        }
        let minusculas = oracion.to_lowercase();
        if claves.iter().any(|c| minusculas.contains(c)) {
            salida.push(truncar_en(oracion, 200));
        }
    }
    salida
}

/// Resumen extractivo SIN IA: primeras oraciones legibles + oraciones
/// por palabra clave. Siempre `modelo = "extractivo (sin IA)"` y
/// `fundamento = false`.
pub fn resumen_basico(texto: &str) -> AnalisisIA {
    // Antes: primeros dos párrafos crudos (la cabeza de un USHAY era
    // basura base64). Ahora: primeras oraciones legibles de todo el
    // texto (ver [`resumen_legible`]).
    // La sección proceso.xml (metadato USHAY) no es prosa: fuera del
    // resumen, de los puntos y de las comprobaciones de presencia.
    let texto = sin_seccion_proceso_xml(texto);
    let texto = texto.as_str();
    let resumen = resumen_legible(texto);

    let todas = oraciones_legibles(texto);
    let requisitos_minimos = requisitos_basicos(texto);
    let hallazgos = hallazgos_basicos(
        texto,
        &[],
        &requisitos_minimos,
        monto_referencial_texto(texto),
    );
    let aspectos_correctos = aspectos_basicos(texto, &requisitos_minimos);
    // Tabla de ítems cotejada entre documentos del expediente (si hay).
    let (comparativa_items, comparativa_resumen) = comparar_items_bundle(texto);
    // Garantías exigidas en el documento (oraciones que las mencionan).
    let garantias_exigidas = oraciones_con(&todas, &["garantía", "garantia"], 5);
    // Parámetros de calificación (puntajes/ponderaciones).
    let parametros_calificacion = oraciones_con(
        &todas,
        &["puntaje", "puntuacion", "ponderacion", "calificacion"],
        5,
    );
    // Equipo mínimo/técnico exigido y experiencia del equipo.
    let equipo_tecnico = oraciones_con(
        &todas,
        &[
            "equipo mínimo",
            "equipo minimo",
            "equipo técnico",
            "equipo tecnico",
        ],
        5,
    );
    let experiencia_equipo = oraciones_con(
        &todas,
        &[
            "experiencia del equipo",
            "experiencia del personal",
            "experiencia del oferente",
        ],
        5,
    );

    // Determinar criterios de análisis basados en el contenido del texto
    let mut criterios = Vec::new();
    let normalizado = crate::sercop::sin_tildes(texto).to_lowercase();
    if normalizado.contains("certific") {
        criterios.push("certificación".to_string());
    }
    if normalizado.contains("poa") || normalizado.contains("plan anual") {
        criterios.push("POA".to_string());
    }
    if normalizado.contains("especificacion") || normalizado.contains("especificaciones") {
        criterios.push("especificaciones técnicas".to_string());
    }
    if normalizado.contains("termino") || normalizado.contains("terminos") {
        criterios.push("términos del proceso".to_string());
    }
    if normalizado.contains("informe") || normalizado.contains("informes") {
        criterios.push("informes".to_string());
    }
    if normalizado.contains("estudio de mercado") || normalizado.contains("estudios de mercado") {
        criterios.push("estudios de mercado".to_string());
    }
    if normalizado.contains("resolucion") || normalizado.contains("resoluciones") {
        criterios.push("resoluciones".to_string());
    }
    if normalizado.contains("garantia") || normalizado.contains("garantía") {
        criterios.push("garantía de fiel cumplimiento".to_string());
    }
    if normalizado.contains("anticipo") {
        criterios.push("anticipos y garantías".to_string());
    }
    if normalizado.contains("plazo") {
        criterios.push("plazos de ejecución".to_string());
    }
    if normalizado.contains("presupuest") {
        criterios.push("datos presupuestarios".to_string());
    }
    // Si no se detectaron criterios específicos, usar un valor por defecto
    let criterios_analisis = if criterios.is_empty() {
        vec!["revisión general".to_string()]
    } else {
        criterios
    };

    AnalisisIA {
        resumen,
        puntos_clave: oraciones_con(
            &todas,
            &[
                "monto",
                "plazo",
                "garantía",
                "garantia",
                "multa",
                "precio",
                "ítem",
                "pago",
                "entrega",
                "vigencia",
                "puntaje",
                "puntuacion",
                "ponderacion",
            ],
            8,
        ),
        riesgos: oraciones_con(
            &todas,
            &[
                "multa",
                "sanción",
                "sancion",
                "prohibido",
                "no podrá",
                "no podra",
                "incumplimiento",
            ],
            5,
        ),
        plazos: oraciones_con(&todas, &["días", "dias", "plazo"], 5),
        montos: oraciones_con(&todas, &["$", "usd", "presupuesto"], 5),
        modelo: "extractivo (sin IA)".to_string(),
        generado_en: ahora_rfc3339(),
        fundamento: false,
        con_contexto_proceso: false,
        veredicto: veredicto_desde_hallazgos(&hallazgos),
        requisitos_minimos,
        comparacion_contrato: Vec::new(),
        comparativa_items,
        comparativa_resumen,
        hallazgos,
        criterios_analisis: criterios_analisis,
        caras_analisis: detectar_carases_analisis(&normalizado),
        fases_proceso: detectar_fases_proceso(&normalizado),
        garantias_exigidas,
        parametros_calificacion,
        equipo_tecnico,
        experiencia_equipo,
        aspectos_correctos,
        contraste_documentos: contraste_basico(texto),
        checklist_faltantes: checklist_faltantes(&secciones_del_texto(texto)),
    }
}

/// Requisitos mínimos extractivos (sin IA): oraciones cuyo texto
/// normalizado (sin tildes) menciona experiencia/patrimonio/personal/
/// habilitantes/títulos/certificaciones/equipo/capacidad mínimos.
/// Fragmentos recortados, sin duplicados, tope 8.
/// Marcas (sin tildes, en minúsculas) que delatan un requisito exigible en
/// un pliego. Compartidas por la extracción de requisitos y por la
/// cobertura requisito por requisito de la oferta (Fase 3).
const MARCAS_REQUISITO: [&str; 16] = [
    "experiencia minim",
    "experiencia general",
    "experiencia especifica",
    "experiencia",
    "patrimonio",
    "personal minim",
    "personal tecnic",
    "requisito habilitante",
    "requisitos habilitantes",
    "titulo de tercer nivel",
    "certificad",
    "equipo minim",
    "equipo tecnic",
    "capacidad minim",
    "apoyo tecnolog",
    "parametros de calificacion",
];

fn requisitos_basicos(texto: &str) -> Vec<String> {
    let mut salida: Vec<String> = Vec::new();
    for oracion in oraciones_legibles(texto) {
        let normalizada = crate::sercop::sin_tildes(&oracion).to_lowercase();
        if !MARCAS_REQUISITO.iter().any(|m| normalizada.contains(m)) {
            continue;
        }
        let fragmento = truncar_en(oracion.trim(), 240);
        if !fragmento.is_empty() && !salida.contains(&fragmento) {
            salida.push(fragmento);
            if salida.len() >= 8 {
                break;
            }
        }
    }
    salida
}

/// Veredicto único derivado de los hallazgos: cualquier grave ⇒ errores
/// graves; cualquier medio ⇒ observaciones; si no, sin errores graves
/// detectados. Único punto de cómputo (camino IA y extractivo).
fn veredicto_desde_hallazgos(hallazgos: &[Hallazgo]) -> String {
    if hallazgos.iter().any(|h| h.severidad == "grave") {
        "CON ERRORES GRAVES".to_string()
    } else if hallazgos.iter().any(|h| h.severidad == "medio") {
        "CON OBSERVACIONES".to_string()
    } else {
        "SIN ERRORES GRAVES DETECTADOS".to_string()
    }
}

/// Fragmento de `texto` centrado en la primera aparición de `termino`
/// (buscado sobre la versión sin tildes/minúsculas; el recorte sale del
/// texto ORIGINAL): `antes`/`despues` caracteres alrededor, ≤`max_chars`.
fn snippet_centrado(
    texto: &str,
    termino: &str,
    antes: usize,
    despues: usize,
    max_chars: usize,
) -> Option<String> {
    let norm_chars: Vec<char> = crate::sercop::sin_tildes(texto)
        .to_lowercase()
        .chars()
        .collect();
    let term_chars: Vec<char> = termino.chars().collect();
    if term_chars.is_empty() || norm_chars.len() < term_chars.len() {
        return None;
    }
    let pos = norm_chars
        .windows(term_chars.len())
        .position(|w| w == term_chars.as_slice())?;
    let orig: Vec<char> = texto.chars().collect();
    let ini = pos.saturating_sub(antes).min(orig.len());
    let fin = (pos + term_chars.len() + despues).min(orig.len());
    if ini >= fin {
        return None;
    }
    let frag: String = orig[ini..fin].iter().collect();
    Some(truncar_en(frag.trim(), max_chars))
}

/// Nombre del archivo entre paréntesis al inicio de un pasaje formateado
/// (`[P1] (nombre) texto…`); `""` si no trae ese formato.
fn nombre_pasaje(pasaje: &str) -> &str {
    match (pasaje.find('('), pasaje.find(") ")) {
        (Some(a), Some(b)) if b > a => pasaje[a + 1..b].trim(),
        _ => "",
    }
}

/// Puntaje de relevancia de contratación del pasaje por su nombre de
/// archivo: 2 = típico de compras públicas (RGLOSNCP, reglamento,
/// SERCOP…), 0 = ajeno típico (monetario, seguros, tributario…), 1 = otro.
fn puntaje_pasaje(pasaje: &str) -> i32 {
    let n = crate::sercop::sin_tildes(nombre_pasaje(pasaje)).to_lowercase();
    if [
        "rg losncp",
        "reglamento",
        "contratacion",
        "sercop",
        "ley organica del sistema nacional de contratacion",
    ]
    .iter()
    .any(|t| n.contains(t))
    {
        2
    } else if ["monetario", "valores", "seguros", "tributario"]
        .iter()
        .any(|t| n.contains(t))
    {
        0
    } else {
        1
    }
}

/// Detecta los aspectos o "faces" del análisis: qué partes específicas
/// del proceso se están revisando (pliego, contrato, ET/TDR, presupuesto,
/// garantías, anticipos, etc.).
fn detectar_carases_analisis(normalizado: &str) -> Vec<String> {
    let mut caras: Vec<String> = Vec::new();
    if normalizado.contains("pliego") || normalizado.contains("pliegos") {
        caras.push("pliego".to_string());
    }
    if normalizado.contains("contrato") || normalizado.contains("contratos") {
        caras.push("contrato".to_string());
    }
    if normalizado.contains("et") || normalizado.contains("tdr") {
        caras.push("ET/TDR".to_string());
    }
    if normalizado.contains("presupuest") || normalizado.contains("budget") {
        caras.push("presupuesto".to_string());
    }
    if normalizado.contains("garant") {
        caras.push("garantías".to_string());
    }
    if normalizado.contains("anticipo") {
        caras.push("anticipos".to_string());
    }
    if normalizado.contains("cronograma") || normalizado.contains("calendario") {
        caras.push("cronograma".to_string());
    }
    if normalizado.contains("evaluaci") {
        caras.push("criterios de evaluación".to_string());
    }
    if caras.is_empty() {
        vec!["general".to_string()]
    } else {
        caras
    }
}

/// Detecta la fase del proceso de contratación que se está evaluando:
/// preparatoria, ejecución, cierre, etc., y los requisitos específicos
/// que aplican según la normativa RGLOSNCP/SERCOP para cada fase.
fn detectar_fases_proceso(normalizado: &str) -> Vec<String> {
    let mut fases: Vec<String> = Vec::new();
    if normalizado.contains("fase preparatoria") || normalizado.contains("preparatoria") {
        fases.push("preparatoria".to_string());
        // En fase preparatoria: solo lo que pide la ley y reglamento
        fases.push("requisitos legales mínimos".to_string());
    }
    if normalizado.contains("fase de ejec") || normalizado.contains("ejecución") {
        fases.push("ejecución".to_string());
    }
    if normalizado.contains("fase de cierre") || normalizado.contains("cierre") {
        fases.push("cierre".to_string());
    }
    if normalizado.contains("resolucion") || normalizado.contains("resoluciones") {
        fases.push("resoluciones".to_string());
    }
    if normalizado.contains("certific") {
        fases.push("certificaciones".to_string());
    }
    if normalizado.contains("anticipo") && normalizado.contains("garant") {
        fases.push("anticipo con garantía".to_string());
    }
    if fases.is_empty() {
        vec!["desconocida".to_string()]
    } else {
        fases
    }
}

/// Referencia legal útil para un tema: entre los pasajes que lo
/// mencionan, prefiere los de nombre de compras públicas y devuelve el
/// fragmento CENTRADO en el término (≤240 chars), no la cabeza del chunk.
fn referencia_tema(pasajes: &[String], tema: &str) -> Option<String> {
    let mejor = pasajes
        .iter()
        .filter(|p| crate::sercop::sin_tildes(p).to_lowercase().contains(tema))
        .max_by_key(|p| puntaje_pasaje(p))?;
    snippet_centrado(mejor, tema, 100, 100, 240)
}

/// Monto del monto referencial / presupuesto mencionado en el texto
/// (primera aparición con $ o USD). Devuelve el valor en dólares.
fn monto_referencial_texto(texto: &str) -> Option<f64> {
    let normalizado = crate::sercop::sin_tildes(texto).to_lowercase();
    // Prefiere el monto que sigue a la mención del presupuesto: evita tomar
    // una multa o un precio unitario anterior como monto referencial.
    for clave in ["presupuesto", "monto referencial", "valor referencial"] {
        if let Some(pos) = normalizado.find(clave) {
            if let Some(v) = primer_monto_desde(&normalizado[pos + clave.len()..]) {
                return Some(v);
            }
        }
    }
    primer_monto_desde(&normalizado)
}

/// Primer monto con $ o USD en el texto (en dólares).
fn primer_monto_desde(texto: &str) -> Option<f64> {
    let mut resto = texto;
    while let Some(pos) = resto.find(['$', 'u']) {
        let desde = &resto[pos..];
        let cola = if desde.starts_with('$') {
            &desde[1..]
        } else if desde.starts_with("usd") {
            &desde[3..]
        } else {
            resto = &desde[1..];
            continue;
        };
        let numero: String = cola
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
            .collect();
        if let Some(v) = parsear_monto(&numero) {
            if v > 0.0 {
                return Some(v);
            }
        }
        resto = &desde[1..];
    }
    None
}

/// Parsea un monto con separadores de miles/decimales en formato es o en
/// ("1.200.000,50" o "1,200,000.50"). Sin dependencias externas.
fn parsear_monto(numero: &str) -> Option<f64> {
    let limpio: String = numero
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect();
    let limpio = limpio.trim_matches(|c: char| c == '.' || c == ',').to_string();
    if limpio.is_empty() {
        return None;
    }
    let ultimo_punto = limpio.rfind('.');
    let ultima_coma = limpio.rfind(',');
    let normalizado = match (ultimo_punto, ultima_coma) {
        (Some(p), Some(c)) if p > c => limpio.replace(',', ""),
        (Some(_), Some(_)) => limpio.replace('.', "").replace(',', "."),
        (Some(_), None) => {
            let partes: Vec<&str> = limpio.split('.').collect();
            if partes.len() == 2 && partes[1].len() <= 2 {
                limpio.clone()
            } else {
                limpio.replace('.', "")
            }
        }
        (None, Some(_)) => {
            let partes: Vec<&str> = limpio.split(',').collect();
            if partes.len() == 2 && partes[1].len() <= 2 {
                limpio.replace(',', ".")
            } else {
                limpio.replace(',', "")
            }
        }
        (None, None) => limpio,
    };
    normalizado.parse::<f64>().ok()
}

/// Porcentaje de garantía de fiel cumplimiento según el Art. 85 de la
/// LOSNCP: «el adjudicatario … rendirá garantías por un monto equivalente
/// al cinco (5%) por ciento del valor de aquel [contrato]». La Ley no fija
/// tramos por monto: es 5% plano. Verificado contra el texto vigente
/// (LOSNCP actualizada 2026-12-04 y RGLOSNCP ref. 30-07-2026, Arts. 346-347).
/// Excepciones del mismo Art. 85: no se exige en compraventa de inmuebles
/// ni en adquisición de bienes muebles que se entreguen al pago, ni si la
/// cuantía es menor a 0,000002 × Presupuesto Inicial del Estado; tampoco
/// en el régimen interadministrativo salvo los casos del Art. 349 RGLOSNCP.
fn umbral_garantia_fiel(_monto: f64) -> f64 {
    0.05
}

/// Porcentaje de garantía de fiel cumplimiento declarado en un texto (de la
/// oración que menciona la garantía), si aparece.
fn garantia_pct_seccion(texto: &str) -> Option<f64> {
    oraciones_legibles(texto)
        .iter()
        .find(|o| {
            crate::sercop::sin_tildes(o)
                .to_lowercase()
                .contains("garantia de fiel cumplimiento")
        })
        .and_then(|o| {
            o.split_whitespace().find_map(|t| {
                let limpio = t.trim_matches(|c: char| {
                    !c.is_ascii_digit() && c != '%' && c != '.' && c != ','
                });
                limpio
                    .strip_suffix('%')?
                    .trim()
                    .replace(',', ".")
                    .parse::<f64>()
                    .ok()
                    .filter(|p| *p > 0.0 && *p <= 100.0)
            })
        })
}

/// Porcentaje de garantía de anticipo declarado en un texto, si aparece.
fn garantia_anticipo_pct_seccion(texto: &str) -> Option<f64> {
    oraciones_legibles(texto)
        .iter()
        .find(|o| {
            let n = crate::sercop::sin_tildes(o).to_lowercase();
            n.contains("garantia de anticipo") || n.contains("garantia del anticipo")
        })
        .and_then(|o| {
            o.split_whitespace().find_map(|t| {
                let limpio = t.trim_matches(|c: char| {
                    !c.is_ascii_digit() && c != '%' && c != '.' && c != ','
                });
                limpio
                    .strip_suffix('%')?
                    .trim()
                    .replace(',', ".")
                    .parse::<f64>()
                    .ok()
                    .filter(|p| *p > 0.0 && *p <= 100.0)
            })
        })
}

/// Analiza la garantía de fiel cumplimiento según el Art. 85 de la LOSNCP
/// (5% plano del valor del contrato, sin tramos por monto). Devuelve
/// hallazgo si no se menciona la garantía o si el porcentaje declarado
/// difiere del legal.
fn hallazgo_garantia_fiel_por_monto(
    texto: &str,
    monto_referencial: Option<f64>,
) -> Option<Hallazgo> {
    let monto = monto_referencial?;
    let umbral_pct = umbral_garantia_fiel(monto);
    let umbral_monto = monto * umbral_pct;
    let normalizado = crate::sercop::sin_tildes(texto).to_lowercase();
    let tiene_garantia = normalizado.contains("garantia de fiel cumplimiento");
    let pct_garantia: Option<f64> = garantia_pct_seccion(texto);
    if !tiene_garantia {
        return Some(Hallazgo {
            severidad: "grave".to_string(),
            titulo: "Garantía de fiel cumplimiento no mencionada o insuficiente".to_string(),
            detalle: format!(
                "Para un presupuesto/contrato de ${:.2}, la garantía de fiel cumplimiento debería ser del {:.0}% (${:.2}) según el Art. 85 de la LOSNCP. El texto no menciona la garantía de fiel cumplimiento. Excepciones legales: no aplica en compraventa de inmuebles ni en bienes muebles entregados al momento del pago, ni si la cuantía es menor a 0,000002 × Presupuesto Inicial del Estado.",
                monto, umbral_pct * 100.0, umbral_monto
            ),
            evidencia: None,
            referencia: referencia_tema(&[], "garantia"),
            base_legal: Some("LOSNCP Art. 85 - garantía de fiel cumplimiento (5% del valor del contrato)".to_string()),
            correccion: Some(format!(
                "Incorporar en el pliego la garantía de fiel cumplimiento del {:.0}% (${:.2}) sobre el valor del contrato, salvo que concurra una excepción del Art. 85 de la LOSNCP.",
                umbral_pct * 100.0, umbral_monto
            )),
        });
    }
    // Con garantía mencionada: el porcentaje legal general es el 5%
    // (Art. 85 LOSNCP). Un porcentaje mayor solo procede en los casos
    // expresos: contratos EPC (hasta el 20%, RGLOSNCP) y el incremento
    // por oferta económica adjudicada inferior en 10% o más al
    // presupuesto referencial (20% de la diferencia, Art. 85 inc. 3).
    match pct_garantia {
        Some(p) if p + 0.001 >= umbral_pct * 100.0 && p <= umbral_pct * 100.0 + 0.001 => None,
        Some(p) if p > umbral_pct * 100.0 => Some(Hallazgo {
            severidad: "leve".to_string(),
            titulo: "Garantía de fiel cumplimiento superior al 5% general".to_string(),
            detalle: format!(
                "El texto indica una garantía de fiel cumplimiento del {p:.0}% pero el porcentaje general del Art. 85 de la LOSNCP es {:.0}% (${umbral_monto:.2}). Un porcentaje superior solo procede en contratos EPC de ingeniería-procura-construcción (hasta el 20% según el RGLOSNCP) o cuando la oferta adjudicada es inferior en 10% o más al presupuesto referencial (incremento del 20% de la diferencia, Art. 85 de la LOSNCP).",
                umbral_pct * 100.0
            ),
            evidencia: None,
            referencia: referencia_tema(&[], "garantia"),
            base_legal: Some("LOSNCP Art. 85 - garantía de fiel cumplimiento (5% del valor del contrato)".to_string()),
            correccion: Some(format!(
                "Verificar que el porcentaje superior al {:.0}% corresponda a un contrato EPC o al incremento por oferta baja del Art. 85 de la LOSNCP; en caso contrario, ajustar la garantía al {:.0}% = ${umbral_monto:.2}.",
                umbral_pct * 100.0, umbral_pct * 100.0
            )),
        }),
        Some(p) => Some(Hallazgo {
            severidad: "medio".to_string(),
            titulo: "Garantía de fiel cumplimiento insuficiente".to_string(),
            detalle: format!(
                "El texto indica una garantía de fiel cumplimiento del {p:.0}% pero para un monto de ${monto:.2} corresponde el {:.0}% (${umbral_monto:.2}) según el Art. 85 de la LOSNCP.",
                umbral_pct * 100.0
            ),
            evidencia: None,
            referencia: referencia_tema(&[], "garantia"),
            base_legal: Some("LOSNCP Art. 85 - garantía de fiel cumplimiento (5% del valor del contrato)".to_string()),
            correccion: Some(format!(
                "Elevar la garantía de fiel cumplimiento al menos al {:.0}% = ${umbral_monto:.2}.",
                umbral_pct * 100.0
            )),
        }),
        None => Some(Hallazgo {
            severidad: "medio".to_string(),
            titulo: "Garantía de fiel cumplimiento sin porcentaje especificado".to_string(),
            detalle: format!(
                "El texto menciona garantía de fiel cumplimiento pero no especifica el porcentaje. Para ${monto:.2} debería ser al menos del {:.0}% (${umbral_monto:.2}).",
                umbral_pct * 100.0
            ),
            evidencia: None,
            referencia: referencia_tema(&[], "garantia"),
            base_legal: Some("LOSNCP Art. 85 - garantía de fiel cumplimiento (5% del valor del contrato)".to_string()),
            correccion: Some(format!(
                "Especificar el porcentaje de la garantía de fiel cumplimiento (mínimo {:.0}% = ${umbral_monto:.2}).",
                umbral_pct * 100.0
            )),
        }),
    }
}

/// Extrae items con CPC, detalle y valor de un texto de documento
/// (ET/TDR, Pliego o Contrato). Intenta patrones comunes de tablas.
fn extraer_items_documento(texto: &str) -> Vec<ItemComparativo> {
    let mut items: Vec<ItemComparativo> = Vec::new();
    // Divide por líneas y busca líneas con patrón: detalle ... CPC ... valor
    for linea in texto.lines() {
        let linea = linea.trim();
        if linea.is_empty() || linea.len() < 10 {
            continue;
        }
        // Busca CPC (patrón como 3525011366 o con puntos)
        let cpc = extraer_cpc_linea(linea);
        // Busca valor monetario en la línea
        let valor = extraer_valor_linea(linea);
        // El detalle es la línea limpia sin el CPC y valor al final
        let detalle = limpiar_detalle(linea);
        if detalle.is_empty() {
            continue;
        }
        items.push(ItemComparativo {
            detalle,
            cpc,
            valor_et_tdr: valor,
            valor_pliego: None,
            valor_contrato: None,
            diferencia_valor: None,
            diferencia_pct: None,
            cpc_faltante_en: Vec::new(),
        });
    }
    items
}

/// Extrae código CPC de una línea (patrón de 8-10 dígitos, opcionalmente con puntos).
fn extraer_cpc_linea(linea: &str) -> Option<String> {
    // Busca secuencias de 8+ dígitos, opcionalmente con puntos intermedios
    for token in linea.split_whitespace() {
        let limpio = token.trim_matches(|c: char| !(c.is_ascii_digit() || c == '.'));
        let solo_digitos = limpio.replace('.', "");
        if solo_digitos.len() >= 8 && solo_digitos.chars().all(|c| c.is_ascii_digit()) {
            return Some(limpio.to_string());
        }
    }
    None
}

/// Extrae valor monetario de una línea.
fn extraer_valor_linea(linea: &str) -> Option<f64> {
    let normalizado = linea.to_lowercase();
    let pos = normalizado.find('$').or_else(|| normalizado.find("usd"))?;
    let desde = &normalizado[pos..];
    let cola = if desde.starts_with('$') {
        &desde[1..]
    } else {
        &desde[3..]
    };
    let numero: String = cola
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect();
    let valor = parsear_monto(&numero)?;
    if valor > 0.0 {
        Some(valor)
    } else {
        None
    }
}

/// Limpia una línea para usarla como detalle de ítem (quita CPC y valores al final).
fn limpiar_detalle(linea: &str) -> String {
    let mut tokens: Vec<&str> = linea.split_whitespace().collect();
    // Quita valor monetario al final: "$1.200,50", "USD 1200" o "1200 USD".
    if let Some(ultimo) = tokens.last().copied() {
        let sin_puntos = ultimo.trim_matches(|c: char| c == '.' || c == ',' || c == ';' || c == ':');
        let es_numero = !sin_puntos.is_empty()
            && sin_puntos.chars().any(|c| c.is_ascii_digit())
            && sin_puntos
                .chars()
                .all(|c| c.is_ascii_digit() || c == '.' || c == ',');
        let con_simbolo = ultimo.starts_with('$')
            && ultimo.chars().any(|c| c.is_ascii_digit());
        let anterior = tokens
            .len()
            .checked_sub(2)
            .map(|i| tokens[i].to_lowercase())
            .unwrap_or_default();
        if con_simbolo {
            tokens.pop();
        } else if es_numero && (anterior == "usd" || anterior.ends_with('$')) {
            tokens.pop();
            tokens.pop();
        }
    }
    // Quita CPC al final (8+ dígitos, opcionalmente con puntos).
    if let Some(ultimo) = tokens.last().copied() {
        let t = ultimo.trim_matches(|c: char| c == '.' || c == ',' || c == ';' || c == ':');
        let solo_digitos = t.replace('.', "");
        if solo_digitos.len() >= 8 && solo_digitos.chars().all(|c| c.is_ascii_digit()) {
            tokens.pop();
        }
    }
    tokens.join(" ").trim().to_string()
}

/// Compara items entre documentos (ET/TDR, Pliego, Contrato) y genera
/// la comparativa con diferencias de valor y CPC faltantes.
pub fn comparar_items_documentos(
    items_et_tdr: &[ItemComparativo],
    items_pliego: &[ItemComparativo],
    items_contrato: &[ItemComparativo],
) -> Vec<ItemComparativo> {
    // Normaliza detalles para comparación (minúsculas, sin espacios extra)
    let normalizar_detalle = |d: &str| {
        crate::sercop::sin_tildes(d)
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };

    // Índice de items del pliego por detalle normalizado
    let mut indice_pliego: std::collections::HashMap<String, &ItemComparativo> =
        std::collections::HashMap::new();
    for item in items_pliego {
        indice_pliego.insert(normalizar_detalle(&item.detalle), item);
    }

    // Índice de items del contrato por detalle normalizado
    let mut indice_contrato: std::collections::HashMap<String, &ItemComparativo> =
        std::collections::HashMap::new();
    for item in items_contrato {
        indice_contrato.insert(normalizar_detalle(&item.detalle), item);
    }

    let mut resultado: Vec<ItemComparativo> = Vec::new();

    for item_et in items_et_tdr {
        let clave = normalizar_detalle(&item_et.detalle);
        let mut item_comp = ItemComparativo {
            detalle: item_et.detalle.clone(),
            cpc: item_et.cpc.clone(),
            valor_et_tdr: item_et.valor_et_tdr,
            valor_pliego: None,
            valor_contrato: None,
            diferencia_valor: None,
            diferencia_pct: None,
            cpc_faltante_en: Vec::new(),
        };

        // Busca en pliego
        if let Some(item_p) = indice_pliego.get(&clave) {
            item_comp.valor_pliego = item_p.valor_pliego;
            if item_p.cpc.is_some() && item_comp.cpc.is_none() {
                item_comp.cpc = item_p.cpc.clone();
            }
        } else {
            item_comp.cpc_faltante_en.push("Pliego".to_string());
        }

        // Busca en contrato
        if let Some(item_c) = indice_contrato.get(&clave) {
            item_comp.valor_contrato = item_c.valor_contrato;
            if item_c.cpc.is_some() && item_comp.cpc.is_none() {
                item_comp.cpc = item_c.cpc.clone();
            }
        } else {
            item_comp.cpc_faltante_en.push("Contrato".to_string());
        }

        // Calcula diferencias
        if let (Some(v_pliego), Some(v_contrato)) = (item_comp.valor_pliego, item_comp.valor_contrato) {
            item_comp.diferencia_valor = Some(v_contrato - v_pliego);
            if v_pliego > 0.0 {
                item_comp.diferencia_pct = Some((v_contrato - v_pliego) / v_pliego * 100.0);
            }
        }

        resultado.push(item_comp);
    }

    // Agrega items del contrato que no están en ET/TDR
    for item_c in items_contrato {
        let clave = normalizar_detalle(&item_c.detalle);
        if !resultado.iter().any(|i| normalizar_detalle(&i.detalle) == clave) {
            let mut item_comp = ItemComparativo {
                detalle: item_c.detalle.clone(),
                cpc: item_c.cpc.clone(),
                valor_et_tdr: None,
                valor_pliego: None,
                valor_contrato: item_c.valor_contrato,
                diferencia_valor: None,
                diferencia_pct: None,
                cpc_faltante_en: vec!["ET/TDR".to_string(), "Pliego".to_string()],
            };
            resultado.push(item_comp);
        }
    }

    resultado
}

/// Compara la tabla de ítems (detalle, CPC, valor) entre las secciones del
/// texto (Especificaciones Técnicas/TDR vs Pliego vs Contrato). Devuelve
/// los ítems cotejados y su resumen; vacío si no hay ítems con datos.
fn comparar_items_bundle(texto: &str) -> (Vec<ItemComparativo>, String) {
    let secciones = secciones_del_texto(texto);
    let items_de = |tipo: &str| -> Vec<ItemComparativo> {
        secciones
            .iter()
            .filter(|(t, _)| t == tipo)
            .flat_map(|(_, cuerpo)| extraer_items_documento(cuerpo))
            .collect()
    };
    let mut et_tdr = items_de("Especificaciones Técnicas");
    et_tdr.extend(items_de("Términos de Referencia"));
    let pliego = items_de("Pliego");
    let contrato = items_de("Contrato");
    if et_tdr.is_empty() && pliego.is_empty() && contrato.is_empty() {
        return (Vec::new(), String::new());
    }
    let items = comparar_items_documentos(&et_tdr, &pliego, &contrato);
    let resumen = resumen_comparativa(&items);
    (items, resumen)
}

/// Genera el resumen de la comparativa.
pub fn resumen_comparativa(items: &[ItemComparativo]) -> String {
    let total = items.len();
    let con_valor_contrato = items.iter().filter(|i| i.valor_contrato.is_some()).count();
    let con_divergencia = items
        .iter()
        .filter(|i| {
            i.diferencia_valor
                .map(|d| d.abs() > 0.01)
                .unwrap_or(false)
        })
        .count();
    let con_cpc_faltante = items
        .iter()
        .filter(|i| !i.cpc_faltante_en.is_empty())
        .count();
    let total_valor_contrato: f64 = items
        .iter()
        .filter_map(|i| i.valor_contrato)
        .sum();
    let total_valor_pliego: f64 = items
        .iter()
        .filter_map(|i| i.valor_pliego)
        .sum();

    format!(
        "Ítems cotejados: {total}. Con valor en contrato: {con_valor_contrato}. \
        Con divergencia de valor: {con_divergencia}. CPC faltante en algún documento: {con_cpc_faltante}. \
        Valor total contrato: ${total_valor_contrato:.2}. Valor total pliego: ${total_valor_pliego:.2}."
    )
}

/// Hallazgos deterministas de un texto: chequeos de presencia sobre el
/// texto normalizado (garantía, anticipo, plazo, pago, multas,
/// presupuesto, requisitos, vigencia, evaluación, cronograma) con
/// corrección recomendada. `monto_referencial` habilita el chequeo del
/// porcentaje de garantía de fiel cumplimiento según RGLOSNCP.
fn hallazgos_basicos(
    texto: &str,
    pasajes: &[String],
    requisitos: &[String],
    monto_referencial: Option<f64>,
) -> Vec<Hallazgo> {
    // El metadato proceso.xml no cuenta como mención en la prosa.
    let texto_sin_xml = sin_seccion_proceso_xml(texto);
    let texto = texto_sin_xml.as_str();
    let normalizado = crate::sercop::sin_tildes(texto).to_lowercase();
    let referencia_para = |tema: &str| -> Option<String> { referencia_tema(pasajes, tema) };
    let mut salida: Vec<Hallazgo> = Vec::new();
    let mut hallazgo =
        |severidad: &str, titulo: &str, detalle: &str, tema: &str, evidencia: Option<String>| {
            salida.push(Hallazgo {
                severidad: severidad.to_string(),
                titulo: titulo.to_string(),
                detalle: detalle.to_string(),
                evidencia,
                referencia: referencia_para(tema),
                base_legal: None,
                correccion: None,
            });
        };

    if monto_referencial.is_none() && !normalizado.contains("garantia de fiel cumplimiento") {
        hallazgo(
            "medio",
            "Garantía de fiel cumplimiento no mencionada",
            "El texto analizado no menciona la garantía de fiel cumplimiento. Verifica que el pliego la exija indicando porcentaje y momento de constitución.",
            "garantia",
            None,
        );
    }
    // Anticipo mencionado sin garantía de anticipo: el único grave
    // automático (la evidencia es la oración que menciona el anticipo).
    let oracion_anticipo = oraciones_legibles(texto).into_iter().find(|o| {
        crate::sercop::sin_tildes(o)
            .to_lowercase()
            .contains("anticipo")
    });
    // Evidencia centrada en "anticipo" (±120 chars) y sin tokens basura.
    let evidencia_anticipo = oracion_anticipo.as_deref().and_then(|o| {
        let frag = snippet_centrado(o, "anticipo", 120, 120, 240)
            .unwrap_or_else(|| truncar_en(o.trim(), 240));
        Some(
            frag.split_whitespace()
                .filter(|t| {
                    !token_parece_basura(t)
                        && !token_es_hex_largo(t)
                        && !token_es_corto_con_relleno(t)
                })
                .collect::<Vec<_>>()
                .join(" "),
        )
    });
    if oracion_anticipo.is_some()
        && !normalizado.contains("garantia de anticipo")
        && !normalizado.contains("garantia del anticipo")
    {
        hallazgo(
            "grave",
            "Anticipo sin garantía de anticipo",
            "El texto menciona un anticipo pero no exige garantía de anticipo en el texto analizado. Un anticipo sin respaldo deja a la entidad sin cobertura si el contratista incumple.",
            "anticipo",
            evidencia_anticipo,
        );
    }
    if !normalizado.contains("plazo de ejecucion")
        && !normalizado.contains("plazo para la ejecucion")
        && !normalizado.contains("tiempo de ejecucion")
    {
        hallazgo(
            "medio",
            "Plazo de ejecución no mencionado",
            "El texto analizado no indica el plazo de ejecución ni el tiempo total de entrega.",
            "plazo",
            None,
        );
    }
    if !normalizado.contains("forma de pago") {
        hallazgo(
            "medio",
            "Forma de pago no mencionada",
            "El texto analizado no describe la forma de pago (anticipo, pagos por planilla, contra entrega o hitos).",
            "pago",
            None,
        );
    }
    if !normalizado.contains("multa") && !normalizado.contains("penalidad") {
        hallazgo(
            "medio",
            "Multas o penalidades no mencionadas",
            "El texto analizado no menciona multas ni penalidades por atraso o incumplimiento.",
            "multa",
            None,
        );
    }
    // Ausente solo si no aparece presupuesto (referencial o a secas) ni
    // un monto total equivalente en la prosa.
    if !normalizado.contains("presupuesto")
        && !normalizado.contains("monto total")
        && !normalizado.contains("valor total")
    {
        hallazgo(
            "medio",
            "Presupuesto referencial no mencionado",
            "El texto analizado no menciona el presupuesto referencial ni un monto total equivalente.",
            "presupuesto",
            None,
        );
    }
    if requisitos.is_empty() {
        hallazgo(
            "medio",
            "Requisitos mínimos no identificables",
            "No se identificaron requisitos mínimos ni habilitantes (experiencia, patrimonio, personal, certificaciones) en el texto analizado.",
            "requisito",
            None,
        );
    }
    if !normalizado.contains("vigencia de la oferta") && !normalizado.contains("vigencia de oferta")
    {
        hallazgo(
            "leve",
            "Vigencia de la oferta no mencionada",
            "El texto analizado no indica la vigencia de la oferta.",
            "vigencia",
            None,
        );
    }
    if ![
        "criterio de evaluacion",
        "criterios de evaluacion",
        "parametros de evaluacion",
        "metodologia de evaluacion",
    ]
    .iter()
    .any(|t| normalizado.contains(t))
    {
        hallazgo(
            "leve",
            "Criterios de evaluación no mencionados",
            "El texto analizado no menciona criterios ni metodología de evaluación de ofertas.",
            "evaluacion",
            None,
        );
    }
    if !normalizado.contains("cronograma") {
        hallazgo(
            "leve",
            "Cronograma no mencionado",
            "El texto analizado no menciona un cronograma del proceso.",
            "cronograma",
            None,
        );
    }
    // Requisitos mínimos esperados: los ausentes se listan juntos.
    let faltantes: Vec<&str> = [
        ("equipo minim", "equipo mínimo"),
        ("personal tecnic", "personal técnico"),
        ("apoyo tecnolog", "apoyo tecnológico"),
        ("vigencia tecnolog", "vigencia tecnológica"),
        ("experiencia", "experiencia"),
    ]
    .iter()
    .filter(|(marca, _)| !normalizado.contains(marca))
    .map(|(_, nombre)| *nombre)
    .collect();
    if !faltantes.is_empty() {
        hallazgo(
            "medio",
            "Requisitos mínimos incompletos",
            &format!(
                "No se encontraron en el texto: {}. Verifica que el pliego los exija según la naturaleza y monto del proceso, sin ser excluyentes.",
                faltantes.join(", ")
            ),
            "requisito",
            None,
        );
    }
    // Criterios de mejor valor por dinero (no solo precio).
    if ![
        "mejor valor",
        "valor por dinero",
        "costo-beneficio",
        "costo beneficio",
        "calidad-precio",
        "relacion calidad",
    ]
    .iter()
    .any(|t| normalizado.contains(t))
    {
        hallazgo(
            "leve",
            "Criterios de mejor valor por dinero no mencionados",
            "El texto no menciona criterios de mejor valor por dinero (calidad, costo-beneficio, relación calidad-precio). La evaluación debería considerar más que el precio.",
            "evaluacion",
            None,
        );
    }
    // Certificación presupuestaria: respaldo del monto del proceso.
    if !normalizado.contains("certificacion presupuestaria")
        && !normalizado.contains("certificado presupuestario")
        && !normalizado.contains("certificacion de disponibilidad")
    {
        hallazgo(
            "medio",
            "Certificación presupuestaria no mencionada",
            "El texto no menciona la certificación presupuestaria que respalda el monto del proceso. Inclúyela en el expediente antes de publicar.",
            "presupuesto",
            None,
        );
    }
    // Cotejo con la ley y el reglamento: sin base legal no hay citas.
    if pasajes.is_empty() {
        hallazgo(
            "leve",
            "Sin base legal para cotejar con la ley y el reglamento",
            "No hay documentos normativos cargados: agrégalos en «Base legal» para que el análisis coteje los requisitos con el RGLOSNCP vigente.",
            "requisito",
            None,
        );
    }
    // Garantía de fiel cumplimiento vs. monto del proceso (RGLOSNCP).
    if let Some(h) = hallazgo_garantia_fiel_por_monto(texto, monto_referencial) {
        salida.push(h);
    }
    // Correcciones recomendadas genéricas por chequeo (sin citar
    // artículos: la base legal aquí queda en la referencia al corpus).
    for h in salida.iter_mut() {
        // No pisar correcciones ya construidas (p. ej. las de garantía por monto).
        if h.correccion.is_some() {
            continue;
        }
        h.correccion = match h.titulo.as_str() {
            "Garantía de fiel cumplimiento no mencionada" => Some("Incorporar en el pliego la garantía de fiel cumplimiento indicando porcentaje y momento de constitución, conforme a la normativa vigente (RGLOSNCP).".to_string()),
            "Anticipo sin garantía de anticipo" => Some("Exigir garantía de anticipo por el monto anticipado o eliminar el anticipo del pliego.".to_string()),
            "Plazo de ejecución no mencionado" => Some("Fijar el plazo de ejecución y el cronograma de entrega de forma realista y verificable.".to_string()),
            "Forma de pago no mencionada" => Some("Definir la forma de pago (anticipo, planilla, contra entrega o hitos) con montos y condiciones.".to_string()),
            "Multas o penalidades no mencionadas" => Some("Establecer multas por atraso no menores al mínimo legal diario sobre las obligaciones pendientes.".to_string()),
            "Presupuesto referencial no mencionado" => Some("Incorporar el presupuesto referencial sustentado en el estudio de mercado.".to_string()),
            "Requisitos mínimos no identificables" => Some("Ajustar los requisitos mínimos a la naturaleza y monto del proceso, evitando exigencias excluyentes sin sustento.".to_string()),
            "Vigencia de la oferta no mencionada" => Some("Indicar la vigencia de la oferta y su plazo de validez.".to_string()),
            "Criterios de evaluación no mencionados" => Some("Definir parámetros de evaluación objetivos y medibles (cumple/no cumple y puntaje).".to_string()),
            "Cronograma no mencionado" => Some("Incorporar el cronograma del proceso con fechas de cada etapa.".to_string()),
            "Requisitos mínimos incompletos" => Some("Incluir equipo mínimo, personal técnico, apoyo y vigencia tecnológica y experiencia según el objeto y monto, sin exigencias excluyentes.".to_string()),
            "Criterios de mejor valor por dinero no mencionados" => Some("Definir criterios de mejor valor por dinero (calidad, costo-beneficio, relación calidad-precio) además del precio.".to_string()),
            "Certificación presupuestaria no mencionada" => Some("Agregar la certificación presupuestaria que respalda el monto del proceso.".to_string()),
            "Sin base legal para cotejar con la ley y el reglamento" => Some("Cargar la ley y el reglamento vigentes en la base legal para poder cotejarlos.".to_string()),
            _ => None,
        };
    }
    salida
}

/// Aspectos correctos deterministas: por cada chequeo de presencia que
/// SÍ aparece en el texto normalizado (sin la sección proceso.xml), una
/// línea breve en español. `requisitos` es la lista ya calculada.
fn aspectos_basicos(texto: &str, requisitos: &[String]) -> Vec<String> {
    let texto_sin_xml = sin_seccion_proceso_xml(texto);
    let texto = texto_sin_xml.as_str();
    let normalizado = crate::sercop::sin_tildes(texto).to_lowercase();
    let mut salida: Vec<String> = Vec::new();
    if normalizado.contains("garantia de fiel cumplimiento") {
        let pct = oraciones_legibles(texto)
            .iter()
            .find(|o| {
                crate::sercop::sin_tildes(o)
                    .to_lowercase()
                    .contains("garantia de fiel cumplimiento")
            })
            .and_then(|o| {
                o.split_whitespace()
                    .find(|t| t.contains('%'))
                    .map(|t| t.trim_end_matches(['.', ',', ';', ':']).to_string())
            });
        match pct {
            Some(p) => salida.push(format!("Garantía de fiel cumplimiento: mencionada ({p})")),
            None => {
                salida.push("Garantía de fiel cumplimiento: mencionada en el texto".to_string())
            }
        }
    }
    if normalizado.contains("plazo de ejecucion")
        || normalizado.contains("plazo para la ejecucion")
        || normalizado.contains("tiempo de ejecucion")
    {
        salida.push("Plazo de ejecución: mencionado".to_string());
    }
    if normalizado.contains("forma de pago") {
        salida.push("Forma de pago: mencionada".to_string());
    }
    if normalizado.contains("multa") || normalizado.contains("penalidad") {
        salida.push("Multas/penalidades: mencionadas".to_string());
    }
    if normalizado.contains("presupuesto")
        || normalizado.contains("monto total")
        || normalizado.contains("valor total")
    {
        salida.push("Presupuesto referencial: mencionado".to_string());
    }
    if !requisitos.is_empty() {
        salida.push(format!(
            "Requisitos mínimos: identificados ({} fragmentos)",
            requisitos.len()
        ));
    }
    if normalizado.contains("vigencia de la oferta") || normalizado.contains("vigencia de oferta") {
        salida.push("Vigencia de la oferta: mencionada".to_string());
    }
    if [
        "criterio de evaluacion",
        "criterios de evaluacion",
        "parametros de evaluacion",
        "metodologia de evaluacion",
    ]
    .iter()
    .any(|t| normalizado.contains(t))
    {
        salida.push("Criterios de evaluación: mencionados".to_string());
    }
    if normalizado.contains("cronograma") {
        salida.push("Cronograma: mencionado".to_string());
    }
    if normalizado.contains("anticipo")
        && (normalizado.contains("garantia de anticipo")
            || normalizado.contains("garantia del anticipo"))
    {
        salida.push("Anticipo: con garantía de anticipo mencionada".to_string());
    }
    salida.truncate(10);
    salida
}

/// Tipos de documento cotejables (orden canónico de presentación).
const TIPOS_REFERENCIA: [&str; 4] = [
    "Informe de Necesidad",
    "Estudio de Mercado",
    "Especificaciones Técnicas",
    "Términos de Referencia",
];

/// Clasifica un documento por su nombre (+categoría SOCE si la trae)
/// normalizados sin tildes. Orden de reglas (importa: un nombre puede
/// mencionar varios tipos): Estudio de Mercado → Certificación
/// Presupuestaria → PAC (`plan anual` o token `pac`) → Especificaciones
/// Técnicas → Informe de Necesidad → Términos de Referencia (incl. token
/// `tdr` como segmento) → Resolución → Pliego (o `.ushay`) → Otro.
/// `certificacion presupuestaria` va antes que PAC porque
/// `certificacion pac` debe caer en PAC por su token, sin pisar la
/// presupuestaria.
pub fn clasificar_tipo_documento(nombre: &str, categoria: Option<&str>) -> &'static str {
    let unido = format!("{} {}", nombre, categoria.unwrap_or(""));
    let norm = crate::sercop::sin_tildes(&unido).to_lowercase();
    if norm.contains("estudio de mercado") || norm.contains("estudio_mercado") {
        return "Estudio de Mercado";
    }
    if norm.contains("certificacion presupuestaria") {
        return "Certificación Presupuestaria";
    }
    let es_segmento = |tok: &str| {
        norm.split(|c: char| !c.is_alphanumeric())
            .any(|seg| seg == tok)
    };
    if norm.contains("plan anual") || es_segmento("pac") {
        return "PAC";
    }
    if norm.contains("especificaciones tecnicas") || norm.contains("especificacion tecnica") {
        return "Especificaciones Técnicas";
    }
    if norm.contains("informe de necesidad")
        || (norm.contains("informe") && norm.contains("necesidad"))
    {
        return "Informe de Necesidad";
    }
    if norm.contains("terminos de referencia") || es_segmento("tdr") {
        return "Términos de Referencia";
    }
    if norm.contains("resolucion") {
        return "Resolución";
    }
    if norm.contains("garantia") {
        return "Garantía";
    }
    if norm.contains("oferta") {
        return "Oferta";
    }
    if norm.contains("pliego") || norm.contains("ushay") {
        return "Pliego";
    }
    "Otro"
}

/// Encabezado de sección del bundle (`=== [Tipo] nombre ===`): devuelve
/// el tipo si la línea es uno.
fn tipo_de_encabezado(linea: &str) -> Option<String> {
    let l = linea.trim_start();
    if !l.starts_with("=== [") {
        return None;
    }
    let fin = l.find(']')?;
    if fin < 5 {
        return None;
    }
    Some(l[5..fin].trim().to_string())
}

/// Parte un texto de bundle en secciones `(tipo, cuerpo)` por sus
/// encabezados `=== [Tipo] … ===`. Sin encabezados ⇒ una sola sección
/// `("Otro", texto completo)` (análisis de un solo documento).
fn secciones_del_texto(texto: &str) -> Vec<(String, String)> {
    let mut secciones: Vec<(String, String)> = Vec::new();
    let mut actual: Option<(String, String)> = None;
    for linea in texto.lines() {
        if let Some(tipo) = tipo_de_encabezado(linea) {
            if let Some(previa) = actual.take() {
                secciones.push(previa);
            }
            actual = Some((tipo, String::new()));
        } else if let Some((_, cuerpo)) = actual.as_mut() {
            cuerpo.push_str(linea);
            cuerpo.push('\n');
        }
    }
    if let Some(previa) = actual.take() {
        secciones.push(previa);
    }
    if secciones.is_empty() {
        return vec![("Otro".to_string(), texto.to_string())];
    }
    secciones
}

/// Primer monto de una oración: escanea tokens y parsea el primero con
/// dígitos (acepta `$`, prefijo USD, `.`/`,` como miles o decimales).
fn primer_monto(oracion: &str) -> Option<f64> {
    for token in oracion.split_whitespace() {
        let t = token.trim_matches(|c| {
            matches!(
                c,
                '$' | '(' | ')' | '[' | ']' | '"' | '\'' | ',' | ';' | ':'
            )
        });
        let t = if t.len() >= 3 && t[..3].eq_ignore_ascii_case("usd") {
            t[3..].trim_start()
        } else {
            t
        };
        let t = t.trim_matches(|c| matches!(c, '$' | ':'));
        if !t.chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Some(v) = parsear_numero_miles(t) {
            if v > 0.0 {
                return Some(v);
            }
        }
    }
    None
}

/// Parsea un token numérico con separadores (`170000`, `170.000`,
/// `170,000.00`, `170.000,50`): el último separador es decimal si viene
/// seguido de 1–2 dígitos; con 3 dígitos tras un único separador se
/// trata como miles. Sin dígitos o con basura ⇒ `None`.
fn parsear_numero_miles(token: &str) -> Option<f64> {
    if token.is_empty()
        || !token
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
        || !token.chars().any(|c| c.is_ascii_digit())
    {
        return None;
    }
    let (decimal, miles) = match (token.contains('.'), token.contains(',')) {
        (true, true) => {
            if token.rfind('.') > token.rfind(',') {
                ('.', ',')
            } else {
                (',', '.')
            }
        }
        (true, false) => {
            let tras = token.len() - token.rfind('.').unwrap() - 1;
            if tras == 3 || token.matches('.').count() > 1 {
                // 3 dígitos tras el punto (170.000) o varios puntos: miles.
                ('\0', '.')
            } else {
                ('.', '\0')
            }
        }
        (false, true) => {
            let tras = token.len() - token.rfind(',').unwrap() - 1;
            if tras == 3 || token.matches(',').count() > 1 {
                ('\0', ',')
            } else {
                (',', '\0')
            }
        }
        (false, false) => ('\0', '\0'),
    };
    let mut limpio = String::with_capacity(token.len());
    for c in token.chars() {
        if c == miles {
            continue;
        }
        limpio.push(if c == decimal { '.' } else { c });
    }
    if decimal == '\0' && limpio.matches('.').count() > 1 {
        return None;
    }
    limpio.parse::<f64>().ok()
}

/// Oración legible del cuerpo que menciona `marca` (normalizada) y, si
/// existe, el primer monto/plazo extraíble: `(oración, valor)`.
fn presupuesto_de_seccion(cuerpo: &str) -> Option<(String, f64)> {
    for oracion in oraciones_legibles(cuerpo) {
        let norm = crate::sercop::sin_tildes(&oracion).to_lowercase();
        if norm.contains("presupuesto") {
            if let Some(monto) = primer_monto(&oracion) {
                return Some((oracion, monto));
            }
        }
    }
    None
}

/// Primer plazo en días cerca de plazo/ejecución/entrega (misma
/// oración, número pegado a «días»): `(oración, días)`.
fn plazo_de_seccion(cuerpo: &str) -> Option<(String, f64)> {
    for oracion in oraciones_legibles(cuerpo) {
        let norm = crate::sercop::sin_tildes(&oracion).to_lowercase();
        if !(norm.contains("plazo") || norm.contains("ejecucion") || norm.contains("entrega")) {
            continue;
        }
        let tokens: Vec<&str> = norm.split(|c: char| !c.is_alphanumeric()).collect();
        for (i, t) in tokens.iter().enumerate() {
            if *t == "dias" && i > 0 {
                if let Ok(n) = tokens[i - 1].parse::<f64>() {
                    if n > 0.0 {
                        return Some((oracion, n));
                    }
                }
            }
        }
    }
    None
}

/// Porcentaje redondeado a 1 decimal para las líneas de cotejo.
fn porcentaje_1dec(valor: f64) -> f64 {
    (valor * 10.0).round() / 10.0
}

/// Pares (criterio, puntaje) detectados en un texto: oraciones que mencionan
/// puntos/ponderación/calificación con un número. El criterio son las
/// primeras palabras de la oración (clave de comparación entre documentos).
fn puntajes_seccion(cuerpo: &str) -> Vec<(String, f64)> {
    let mut salida: Vec<(String, f64)> = Vec::new();
    for oracion in oraciones_legibles(cuerpo) {
        let norm = crate::sercop::sin_tildes(&oracion).to_lowercase();
        if !(norm.contains("punt")
            || norm.contains("ponderacion")
            || norm.contains("calificacion"))
        {
            continue;
        }
        let numero = norm.split_whitespace().find_map(|t| {
            let limpio = t.trim_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != ',');
            let limpio = limpio.trim_end_matches('%');
            limpio.replace(',', ".").parse::<f64>().ok()
        });
        if let Some(puntos) = numero {
            if !(0.0..=100.0).contains(&puntos) {
                continue;
            }
            let criterio: String = oracion
                .split_whitespace()
                .take(6)
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            salida.push((criterio, puntos));
            if salida.len() >= 12 {
                break;
            }
        }
    }
    salida
}

/// ¿Dos criterios de calificación corresponden al mismo? (3 primeras palabras)
fn misma_clave_puntaje(a: &str, b: &str) -> bool {
    let clave = |s: &str| {
        s.split_whitespace()
            .take(3)
            .collect::<Vec<_>>()
            .join(" ")
    };
    !clave(a).is_empty() && clave(a) == clave(b)
}

/// Orden canónico de tipos cotejables (incluye los ampliados).
const TIPOS_CANONICOS_COTEJO: [&str; 10] = [
    "PAC",
    "Informe de Necesidad",
    "Estudio de Mercado",
    "Especificaciones Técnicas",
    "Términos de Referencia",
    "Certificación Presupuestaria",
    "Resolución",
    "Garantía",
    "Oferta",
    "Otro",
];

/// Códigos CPC mencionados cerca de la etiqueta «CPC» (hasta 40 chars
/// después): secuencias de 8–10 dígitos o punteadas tipo `85330.00.1`.
/// Dedupe conservando orden, tope 5. Sin etiqueta no se toman números
/// sueltos (evita falsos positivos de montos/fechas).
fn cpc_seccion(cuerpo: &str) -> Vec<String> {
    let norm: Vec<char> = crate::sercop::sin_tildes(cuerpo)
        .to_lowercase()
        .chars()
        .collect();
    let mut salida: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i + 2 < norm.len() {
        if norm[i] == 'c' && norm[i + 1] == 'p' && norm[i + 2] == 'c' {
            let fin = (i + 43).min(norm.len());
            let ventana: String = norm[i + 3..fin].iter().collect();
            for token in ventana.split_whitespace() {
                let tok = token
                    .trim_matches(|c: char| !(c.is_ascii_digit() || c == '.'))
                    .trim_end_matches('.');
                let es_codigo = if tok.contains('.') {
                    let partes: Vec<&str> = tok.split('.').collect();
                    let total_digitos: usize = partes.iter().map(|p| p.len()).sum();
                    (2..=5).contains(&partes.len())
                        && (3..=5).contains(&partes[0].len())
                        && partes.iter().all(|p| {
                            !p.is_empty() && p.len() <= 5 && p.chars().all(|c| c.is_ascii_digit())
                        })
                        && (7..=12).contains(&total_digitos)
                } else {
                    (8..=10).contains(&tok.len()) && tok.chars().all(|c| c.is_ascii_digit())
                };
                if es_codigo && !salida.contains(&tok.to_string()) {
                    salida.push(tok.to_string());
                    if salida.len() >= 5 {
                        return salida;
                    }
                }
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    salida
}

/// Tokens del objeto (normalizados, sin stopwords livianas) para Jaccard.
fn tokens_objeto(oracion: &str) -> std::collections::HashSet<String> {
    const STOP: [&str; 9] = ["de", "la", "el", "en", "y", "a", "los", "las", "un"];
    crate::sercop::sin_tildes(oracion)
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2 && !STOP.contains(w))
        .map(|w| w.to_string())
        .collect()
}

/// Oración del objeto: la primera legible que menciona «objeto» (si
/// hay) o la primera legible; más su conjunto de tokens.
fn objeto_seccion(cuerpo: &str) -> Option<(String, std::collections::HashSet<String>)> {
    let legibles = oraciones_legibles(cuerpo);
    let elegida = legibles
        .iter()
        .find(|o| {
            crate::sercop::sin_tildes(o)
                .to_lowercase()
                .contains("objeto")
        })
        .or_else(|| legibles.first())?;
    Some((elegida.clone(), tokens_objeto(elegida)))
}

/// Similitud Jaccard entre dos conjuntos de tokens.
fn jaccard(a: &std::collections::HashSet<String>, b: &std::collections::HashSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = a.union(b).count() as f64;
    inter / union
}

/// Categorías de forma de pago presentes (normalizado).
fn forma_pago_seccion(cuerpo: &str) -> Vec<&'static str> {
    let norm = crate::sercop::sin_tildes(cuerpo).to_lowercase();
    let mut salida = Vec::new();
    if norm.contains("anticipo") {
        salida.push("anticipo");
    }
    if norm.contains("contra entrega") {
        salida.push("contra entrega");
    }
    if norm.contains("planilla") {
        salida.push("por planilla");
    }
    if norm.contains("hitos") {
        salida.push("por hitos");
    }
    if norm.contains("pago total") || norm.contains("pago unico") {
        salida.push("pago total");
    }
    salida
}

/// Primera fecha legible del cuerpo como ISO `yyyy-mm-dd` (+ su oración).
/// Formatos: `yyyy-mm-dd`, `dd-mm-yyyy`, `dd/mm/yyyy`, `yyyy/mm/dd` y
/// «d de <mes> de yyyy» con meses en español.
fn fecha_seccion(cuerpo: &str) -> Option<(String, String)> {
    for oracion in oraciones_legibles(cuerpo) {
        if let Some(iso) = extraer_fecha_iso(&oracion) {
            return Some((iso, oracion));
        }
    }
    None
}

fn extraer_fecha_iso(oracion: &str) -> Option<String> {
    let valida = |y: i64, m: i64, d: i64| -> Option<String> {
        if (1900..=2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) {
            Some(format!("{:04}-{:02}-{:02}", y, m, d))
        } else {
            None
        }
    };
    for tok in oracion.split_whitespace() {
        let t = tok.trim_matches(|c: char| !(c.is_ascii_digit() || c == '-' || c == '/'));
        let sep = if t.contains('-') {
            '-'
        } else if t.contains('/') {
            '/'
        } else {
            continue;
        };
        let partes: Vec<&str> = t.split(sep).collect();
        if partes.len() != 3
            || !partes
                .iter()
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        {
            continue;
        }
        let v: Vec<i64> = partes.iter().filter_map(|p| p.parse().ok()).collect();
        if v.len() != 3 {
            continue;
        }
        let encontrada = if partes[0].len() == 4 {
            valida(v[0], v[1], v[2])
        } else if partes[2].len() == 4 {
            valida(v[2], v[1], v[0])
        } else {
            None
        };
        if encontrada.is_some() {
            return encontrada;
        }
    }
    let norm = crate::sercop::sin_tildes(oracion).to_lowercase();
    let toks: Vec<&str> = norm
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    const MESES: [&str; 12] = [
        "enero",
        "febrero",
        "marzo",
        "abril",
        "mayo",
        "junio",
        "julio",
        "agosto",
        "septiembre",
        "octubre",
        "noviembre",
        "diciembre",
    ];
    if toks.len() >= 5 {
        for i in 0..toks.len() - 4 {
            if toks[i + 1] == "de" && toks[i + 3] == "de" {
                if let (Ok(d), Ok(y)) = (toks[i].parse::<i64>(), toks[i + 4].parse::<i64>()) {
                    if let Some(midx) = MESES.iter().position(|m| *m == toks[i + 2]) {
                        if let Some(iso) = valida(y, midx as i64 + 1, d) {
                            return Some(iso);
                        }
                    }
                }
            }
        }
    }
    None
}

/// Tipos del expediente completo, en el orden del checklist. Lista única
/// para el cotejo por secciones y para el cotejo por nombres del USHAY
/// desempaquetado (Fase 4).
const REQUERIDOS_CHECKLIST: [&str; 10] = [
    "Pliego",
    "PAC",
    "Informe de Necesidad",
    "Estudio de Mercado",
    "Términos de Referencia",
    "Especificaciones Técnicas",
    "Certificación Presupuestaria",
    "Resolución",
    "Garantía",
    "Oferta",
];

/// Checklist determinista de documentos faltantes: vacío si hay menos
/// de 2 secciones o todas son «Otro» (análisis de un solo documento).
fn checklist_faltantes(secciones: &[(String, String)]) -> Vec<String> {
    if secciones.len() < 2 || secciones.iter().all(|(t, _)| t == "Otro") {
        return Vec::new();
    }
    REQUERIDOS_CHECKLIST
        .iter()
        .filter(|tipo| !secciones.iter().any(|(t, _)| t == *tipo))
        .map(|tipo| format!("No se encontró entre los documentos analizados: {tipo}."))
        .collect()
}

/// Tipos del expediente que faltan entre los nombres dados (p. ej. los
/// documentos internos de un USHAY desempaquetado). Clasifica solo el
/// segmento tras «»» de cada nombre (el padre `.ushay` sesgaría a
/// «Pliego» a todo interno sin marca propia).
pub fn checklist_ushay_faltantes(nombres: &[String]) -> Vec<String> {
    let mut presentes: Vec<&'static str> = Vec::new();
    for nombre in nombres {
        let segmento = nombre.rsplit('»').next().unwrap_or(nombre).trim();
        let tipo = clasificar_tipo_documento(segmento, None);
        if !presentes.contains(&tipo) {
            presentes.push(tipo);
        }
    }
    REQUERIDOS_CHECKLIST
        .iter()
        .filter(|tipo| !presentes.iter().any(|p| p == *tipo))
        .map(|tipo| tipo.to_string())
        .collect()
}

/// Cotejo determinístico pliego vs documentos de referencia presentes en
/// el texto (secciones `=== [Tipo] …`). Sin encabezados (un solo
/// documento) ⇒ vacío. Con encabezados pero sin Pliego ⇒ solo la línea
/// de presencia. Presupuesto y plazo por tipo en orden canónico.
fn contraste_basico(texto: &str) -> Vec<String> {
    let secciones = secciones_del_texto(texto);
    if secciones.len() == 1 && secciones[0].0 == "Otro" {
        return Vec::new();
    }
    let pliego = secciones.iter().find(|(t, _)| t == "Pliego");
    let mut tipos_presentes: Vec<&str> = Vec::new();
    for tipo in TIPOS_CANONICOS_COTEJO.iter() {
        if secciones.iter().any(|(t, _)| t == tipo) {
            tipos_presentes.push(tipo);
        }
    }
    if tipos_presentes.is_empty() {
        return Vec::new();
    }
    let Some((_, cuerpo_pliego)) = pliego else {
        return vec![format!(
            "Documentos de referencia presentes: {} (sin documento tipo Pliego para cotejar).",
            tipos_presentes.join(", ")
        )];
    };
    let mut lineas: Vec<String> = vec![format!(
        "Documentos cotejados contra el pliego: {}.",
        tipos_presentes.join(", ")
    )];
    let ausentes: Vec<&str> = TIPOS_REFERENCIA
        .iter()
        .filter(|t| !tipos_presentes.contains(t))
        .copied()
        .collect();
    if !ausentes.is_empty() {
        lineas.push(format!(
            "No se encontró en los documentos: {}.",
            ausentes.join(", ")
        ));
    }
    let pres_pliego = presupuesto_de_seccion(cuerpo_pliego).map(|(_, m)| m);
    let cpc_pliego = cpc_seccion(cuerpo_pliego);
    let objeto_pliego = objeto_seccion(cuerpo_pliego).map(|(_, toks)| toks);
    let pago_pliego = forma_pago_seccion(cuerpo_pliego);
    let garantia_pliego = garantia_pct_seccion(cuerpo_pliego);
    let garantia_anticipo_pliego = garantia_anticipo_pct_seccion(cuerpo_pliego);
    let puntajes_pliego = puntajes_seccion(cuerpo_pliego);
    let mut lineas_presupuesto: Vec<String> = Vec::new();
    let mut lineas_garantia: Vec<String> = Vec::new();
    let mut lineas_requisitos: Vec<String> = Vec::new();
    let mut lineas_puntajes: Vec<String> = Vec::new();
    let mut lineas_cpc: Vec<String> = Vec::new();
    let mut lineas_objeto: Vec<String> = Vec::new();
    let mut lineas_plazo: Vec<String> = Vec::new();
    let mut lineas_pago: Vec<String> = Vec::new();
    for tipo in &tipos_presentes {
        let cuerpo_ref = secciones
            .iter()
            .find(|(t, _)| t == tipo)
            .map(|(_, c)| c.as_str())
            .unwrap_or("");
        match (
            presupuesto_de_seccion(cuerpo_ref).map(|(_, m)| m),
            pres_pliego,
        ) {
            (Some(a), Some(b)) => {
                if b > 0.0 {
                    let pct = (a - b) / b * 100.0;
                    if pct.abs() <= 1.0 {
                        lineas_presupuesto.push(format!(
                            "{tipo} vs pliego: presupuesto coincide ({}).",
                            formato_dinero(a)
                        ));
                    } else {
                        lineas_presupuesto.push(format!(
                            "{tipo} vs pliego: presupuesto difiere — {tipo} {}, pliego {} ({}%).",
                            formato_dinero(a),
                            formato_dinero(b),
                            numero_contexto(porcentaje_1dec(pct))
                        ));
                    }
                }
            }
            (Some(a), None) => lineas_presupuesto.push(format!(
                "{tipo} vs pliego: presupuesto solo consta en {tipo} ({}).",
                formato_dinero(a)
            )),
            (None, Some(b)) => lineas_presupuesto.push(format!(
                "{tipo} vs pliego: presupuesto solo consta en el pliego ({}).",
                formato_dinero(b)
            )),
            (None, None) => {}
        }
        let cpc_ref = cpc_seccion(cuerpo_ref);
        match (cpc_ref.is_empty(), cpc_pliego.is_empty()) {
            (false, false) => {
                let comun = cpc_ref.iter().find(|c| cpc_pliego.contains(c));
                match comun {
                    Some(c) => lineas_cpc.push(format!("{tipo} vs pliego: CPC coincide ({c}).")),
                    None => lineas_cpc.push(format!(
                        "{tipo} vs pliego: CPC difiere — {tipo} [{}], pliego [{}].",
                        cpc_ref.join(", "),
                        cpc_pliego.join(", ")
                    )),
                }
            }
            (false, true) => lineas_cpc.push(format!(
                "{tipo} vs pliego: CPC consta solo en {tipo} ([{}]).",
                cpc_ref.join(", ")
            )),
            (true, false) => lineas_cpc.push(format!(
                "{tipo} vs pliego: CPC consta solo en el pliego ([{}]).",
                cpc_pliego.join(", ")
            )),
            (true, true) => {}
        }
        if let (Some(objeto_ref), Some(objeto_p)) = (
            objeto_seccion(cuerpo_ref).map(|(_, toks)| toks),
            &objeto_pliego,
        ) {
            let sim = jaccard(&objeto_ref, objeto_p);
            if sim < 0.4 {
                lineas_objeto.push(format!("{tipo} vs pliego: objeto difiere sustancialmente."));
            } else if sim >= 0.8 {
                lineas_objeto.push(format!("{tipo} vs pliego: objeto coincide."));
            }
        }
        if let (Some((_, dias_ref)), Some((_, dias_pliego))) = (
            plazo_de_seccion(cuerpo_ref),
            plazo_de_seccion(cuerpo_pliego),
        ) {
            if dias_ref == dias_pliego {
                lineas_plazo.push(format!(
                    "{tipo} vs pliego: plazo coincide ({} días).",
                    numero_contexto(dias_ref)
                ));
            } else if dias_pliego > 0.0 {
                let pct = (dias_ref - dias_pliego) / dias_pliego * 100.0;
                lineas_plazo.push(format!(
                    "{tipo} vs pliego: plazo difiere — {tipo} {} días, pliego {} días ({}%).",
                    numero_contexto(dias_ref),
                    numero_contexto(dias_pliego),
                    numero_contexto(porcentaje_1dec(pct))
                ));
            }
        }
        let pago_ref = forma_pago_seccion(cuerpo_ref);
        if !pago_ref.is_empty()
            && !pago_pliego.is_empty()
            && pago_ref.iter().any(|c| !pago_pliego.contains(c))
            || (!pago_ref.is_empty()
                && !pago_pliego.is_empty()
                && pago_pliego.iter().any(|c| !pago_ref.contains(c)))
        {
            lineas_pago.push(format!(
                "{tipo} vs pliego: forma de pago difiere ({tipo}: {}; pliego: {}).",
                pago_ref.join(", "),
                pago_pliego.join(", ")
            ));
        }
        if let (Some(g_ref), Some(g_pliego)) =
            (garantia_pct_seccion(cuerpo_ref), garantia_pliego)
        {
            if (g_ref - g_pliego).abs() > 0.01 {
                lineas_garantia.push(format!(
                    "{tipo} vs pliego: garantía de fiel cumplimiento difiere — {tipo} {}%, pliego {}%.",
                    numero_contexto(g_ref),
                    numero_contexto(g_pliego)
                ));
            }
        }
        if let (Some(g_ref), Some(g_pliego)) = (
            garantia_anticipo_pct_seccion(cuerpo_ref),
            garantia_anticipo_pliego,
        ) {
            if (g_ref - g_pliego).abs() > 0.01 {
                lineas_garantia.push(format!(
                    "{tipo} vs pliego: garantía de anticipo difiere — {tipo} {}%, pliego {}%.",
                    numero_contexto(g_ref),
                    numero_contexto(g_pliego)
                ));
            }
        }
        // Requisitos por categoría: lo que exige el pliego y la referencia
        // no menciona.
        for (marca, nombre) in [
            ("experiencia", "experiencia"),
            ("equipo minimo", "equipo mínimo"),
            ("personal tecnico", "personal técnico"),
            ("puntaje", "parámetros de calificación"),
        ] {
            let en_pliego = crate::sercop::sin_tildes(cuerpo_pliego)
                .to_lowercase()
                .contains(marca);
            let en_ref = crate::sercop::sin_tildes(cuerpo_ref)
                .to_lowercase()
                .contains(marca);
            if en_pliego && !en_ref {
                lineas_requisitos.push(format!(
                    "{tipo} vs pliego: el pliego exige «{nombre}» y {tipo} no lo menciona."
                ));
            }
        }
        // Puntajes: mismo criterio con distinto valor entre documentos.
        for (criterio, puntos) in puntajes_seccion(cuerpo_ref) {
            if let Some((_, puntos_pliego)) = puntajes_pliego
                .iter()
                .find(|(c, _)| misma_clave_puntaje(&criterio, c))
            {
                if (puntos - puntos_pliego).abs() > 0.01 {
                    lineas_puntajes.push(format!(
                        "{tipo} vs pliego: puntaje difiere en «{criterio}» — {tipo} {}, pliego {}.",
                        numero_contexto(puntos),
                        numero_contexto(*puntos_pliego)
                    ));
                }
            }
        }
    }
    lineas.extend(lineas_presupuesto);
    lineas.extend(lineas_cpc);
    lineas.extend(lineas_objeto);
    lineas.extend(lineas_plazo);
    lineas.extend(lineas_pago);
    lineas.extend(lineas_garantia);
    lineas.extend(lineas_requisitos);
    lineas.extend(lineas_puntajes);
    // Cronología documental: fechas por tipo en orden de flujo.
    let mut crono: Vec<String> = Vec::new();
    for tipo in [
        "PAC",
        "Informe de Necesidad",
        "Estudio de Mercado",
        "Especificaciones Técnicas",
        "Términos de Referencia",
        "Certificación Presupuestaria",
        "Pliego",
        "Resolución",
        "Otro",
    ] {
        if let Some((_, cuerpo)) = secciones.iter().find(|(t, _)| t == tipo) {
            if let Some((iso, _)) = fecha_seccion(cuerpo) {
                crono.push(format!("{tipo} {iso}"));
            }
        }
    }
    if crono.len() >= 2 {
        lineas.push(format!("Cronología documental: {}.", crono.join(" → ")));
    }
    lineas.truncate(14);
    lineas
}

/// Completa los campos estructurados que el modelo no trajo con la ficha
/// determinista del texto: los criterios programados (garantías exigidas,
/// parámetros de calificación, equipo técnico, experiencia del equipo,
/// comparativa de ítems, criterios/caras/fases) se aplican igual con IA.
/// Si el modelo aportó el campo, se respeta su valor.
fn completar_ficha_determinista(destino: &mut AnalisisIA, texto: &str) {
    let basico = resumen_basico(texto);
    if destino.requisitos_minimos.is_empty() {
        destino.requisitos_minimos = basico.requisitos_minimos;
    }
    if destino.criterios_analisis.is_empty() {
        destino.criterios_analisis = basico.criterios_analisis;
    }
    if destino.caras_analisis.is_empty() {
        destino.caras_analisis = basico.caras_analisis;
    }
    if destino.fases_proceso.is_empty() {
        destino.fases_proceso = basico.fases_proceso;
    }
    if destino.comparativa_items.is_empty() {
        destino.comparativa_items = basico.comparativa_items;
    }
    if destino.comparativa_resumen.is_empty() {
        destino.comparativa_resumen = basico.comparativa_resumen;
    }
    if destino.garantias_exigidas.is_empty() {
        destino.garantias_exigidas = basico.garantias_exigidas;
    }
    if destino.parametros_calificacion.is_empty() {
        destino.parametros_calificacion = basico.parametros_calificacion;
    }
    if destino.equipo_tecnico.is_empty() {
        destino.equipo_tecnico = basico.equipo_tecnico;
    }
    if destino.experiencia_equipo.is_empty() {
        destino.experiencia_equipo = basico.experiencia_equipo;
    }
}

/// Extiende los hallazgos con el cotejo determinista entre documentos del
/// bundle (presupuestos, cobertura de requisitos de la oferta, CPC,
/// cronología), sin duplicar títulos ya presentes (p. ej. del modelo IA).
/// Único punto de cableado para los caminos IA y el cotejo local.
fn extender_hallazgos_contraste(destino: &mut Vec<Hallazgo>, texto: &str) {
    let clave = |t: &str| crate::sercop::sin_tildes(t).to_lowercase();
    let existentes: Vec<String> = destino.iter().map(|h| clave(&h.titulo)).collect();
    for h in hallazgos_contraste(texto) {
        if !existentes.contains(&clave(&h.titulo)) {
            destino.push(h);
        }
    }
}

/// Hallazgos graves del cotejo: presupuesto que difiere >10 % entre un
/// documento de referencia y el pliego (evidencia: su oración).
fn hallazgos_contraste(texto: &str) -> Vec<Hallazgo> {
    let secciones = secciones_del_texto(texto);
    if secciones.len() == 1 && secciones[0].0 == "Otro" {
        return Vec::new();
    }
    let Some((_, cuerpo_pliego)) = secciones.iter().find(|(t, _)| t == "Pliego") else {
        return Vec::new();
    };
    let mut salida: Vec<Hallazgo> = Vec::new();
    let monto_pliego = presupuesto_de_seccion(cuerpo_pliego).map(|(_, m)| m);
    let cpc_pliego = cpc_seccion(cuerpo_pliego);
    let objeto_pliego = objeto_seccion(cuerpo_pliego).map(|(_, toks)| toks);
    for tipo in TIPOS_CANONICOS_COTEJO.iter() {
        let Some((_, cuerpo_ref)) = secciones.iter().find(|(t, _)| t == tipo) else {
            continue;
        };
        if let (Some((oracion_ref, monto_ref)), Some(monto_p)) =
            (presupuesto_de_seccion(cuerpo_ref), monto_pliego)
        {
            if monto_p > 0.0 {
                let pct = (monto_ref - monto_p) / monto_p * 100.0;
                // Oferta: una oferta MENOR al presupuesto es normal; solo es
                // problema si lo SUPERA. Otros documentos: diferencia >10%.
                let es_problema = if *tipo == "Oferta" {
                    monto_ref > monto_p * 1.0001
                } else {
                    pct.abs() > 10.0
                };
                if es_problema {
                    salida.push(Hallazgo {
                        severidad: "grave".to_string(),
                        titulo: format!("Presupuestos difieren entre {tipo} y el pliego"),
                        detalle: format!(
                            "{tipo} {} vs pliego {} ({}%).",
                            formato_dinero(monto_ref),
                            formato_dinero(monto_p),
                            numero_contexto(porcentaje_1dec(pct))
                        ),
                        evidencia: Some(truncar_en(oracion_ref.trim(), 240)),
                        referencia: None,
                        base_legal: None,
                        correccion: Some(format!(
                            "Unificar el presupuesto referencial entre el {tipo} y el pliego con un mismo sustento de estudio de mercado."
                        )),
                    });
                }
            }
        }
        // Oferta vs pliego: debe acreditar cada requisito que el pliego
        // exige (Fase 3). Un hallazgo por requisito no cubierto, con la
        // oración del pliego como evidencia. Cubierto si la oferta menciona
        // la marca del requisito o la mayoría de sus palabras clave.
        if *tipo == "Oferta" {
            let oferta_norm = crate::sercop::sin_tildes(cuerpo_ref).to_lowercase();
            for fragmento in requisitos_basicos(cuerpo_pliego) {
                let frag_norm = crate::sercop::sin_tildes(&fragmento).to_lowercase();
                let marca_cubierta = MARCAS_REQUISITO
                    .iter()
                    .any(|m| frag_norm.contains(m) && oferta_norm.contains(m));
                if marca_cubierta {
                    continue;
                }
                let claves: Vec<&str> = frag_norm
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|t| t.len() >= 5)
                    .collect();
                let presentes = claves
                    .iter()
                    .filter(|t| oferta_norm.contains(**t))
                    .count();
                if !claves.is_empty() && (presentes as f64) / (claves.len() as f64) >= 0.6 {
                    continue;
                }
                salida.push(Hallazgo {
                    severidad: "medio".to_string(),
                    titulo: format!(
                        "La oferta no cubre el requisito: {}",
                        truncar_en(&fragmento, 60)
                    ),
                    detalle: format!(
                        "El pliego exige «{fragmento}» y la Oferta no lo acredita en el texto analizado."
                    ),
                    evidencia: Some(truncar_en(&fragmento, 240)),
                    referencia: None,
                    base_legal: None,
                    correccion: Some(
                        "Incorporar en la oferta la acreditación de este requisito antes de presentarla."
                            .to_string(),
                    ),
                });
            }
            if presupuesto_de_seccion(cuerpo_ref).is_none() {
                salida.push(Hallazgo {
                    severidad: "leve".to_string(),
                    titulo: "La oferta no indica monto".to_string(),
                    detalle: "No se encontró el monto de la oferta; debe constar para compararlo con el presupuesto referencial.".to_string(),
                    evidencia: None,
                    referencia: None,
                    base_legal: None,
                    correccion: Some(
                        "Incluir el monto total de la oferta con su detalle.".to_string(),
                    ),
                });
            }
        }
        let cpc_ref = cpc_seccion(cuerpo_ref);
        if !cpc_ref.is_empty()
            && !cpc_pliego.is_empty()
            && !cpc_ref.iter().any(|c| cpc_pliego.contains(c))
        {
            let evidencia_cpc = oraciones_legibles(cuerpo_ref)
                .into_iter()
                .find(|o| crate::sercop::sin_tildes(o).to_lowercase().contains("cpc"));
            salida.push(Hallazgo {
                severidad: "grave".to_string(),
                titulo: format!("CPC no coincide entre {tipo} y el pliego"),
                detalle: format!(
                    "{tipo} [{}] vs pliego [{}].",
                    cpc_ref.join(", "),
                    cpc_pliego.join(", ")
                ),
                evidencia: evidencia_cpc.map(|o| truncar_en(o.trim(), 240)),
                referencia: None,
                base_legal: None,
                correccion: Some(format!(
                    "Alinear el CPC del pliego con el del {tipo} y verificar su coincidencia con la certificación PAC."
                )),
            });
        }
        if let (Some((oracion_obj, _)), Some(objeto_p)) =
            (objeto_seccion(cuerpo_ref), &objeto_pliego)
        {
            let toks_ref = tokens_objeto(&oracion_obj);
            if jaccard(&toks_ref, objeto_p) < 0.4 {
                salida.push(Hallazgo {
                    severidad: "medio".to_string(),
                    titulo: format!("Objeto de contratación difiere entre {tipo} y el pliego"),
                    detalle: format!(
                        "El objeto descrito en el {tipo} y en el pliego difiere sustancialmente en el texto analizado."
                    ),
                    evidencia: Some(truncar_en(oracion_obj.trim(), 240)),
                    referencia: None,
                    base_legal: None,
                    correccion: Some(format!(
                        "Alinear el objeto de contratación del pliego con el descrito en el {tipo}."
                    )),
                });
            }
        }
    }
    // Cronología ilógica: estudio de mercado posterior al pliego.
    let fecha_estudio = secciones
        .iter()
        .find(|(t, _)| t == "Estudio de Mercado")
        .and_then(|(_, c)| fecha_seccion(c));
    let fecha_pliego = fecha_seccion(cuerpo_pliego);
    if let (Some((iso_estudio, oracion_estudio)), Some((iso_pliego, _))) =
        (fecha_estudio, fecha_pliego)
    {
        if iso_estudio > iso_pliego {
            salida.push(Hallazgo {
                severidad: "medio".to_string(),
                titulo:
                    "Cronología documental ilógica: el Estudio de Mercado es posterior al pliego"
                        .to_string(),
                detalle: format!(
                    "Estudio de Mercado {iso_estudio} posterior al pliego {iso_pliego} en el texto analizado."
                ),
                evidencia: Some(truncar_en(oracion_estudio.trim(), 240)),
                referencia: None,
                base_legal: None,
                correccion: Some(
                    "Rehacer la secuencia documental: el estudio de mercado debe preceder a la certificación presupuestaria y al pliego."
                        .to_string(),
                ),
            });
        }
    }
    salida
}

/// Convierte los hallazgos crudos del modelo a [`Hallazgo`] tolerantes:
/// severidad normalizada a grave/medio/leve (otra ⇒ "medio"), titulo y
/// detalle recortados y no vacíos, textos ≤400 caracteres, tope 12.
fn hallazgos_desde_modelo(valores: Vec<HallazgoParcial>) -> Vec<Hallazgo> {
    let mut salida: Vec<Hallazgo> = Vec::new();
    for h in valores {
        if salida.len() >= 12 {
            break;
        }
        let titulo = h.titulo.trim().to_string();
        let detalle = h.detalle.trim().to_string();
        if titulo.is_empty() || detalle.is_empty() {
            continue;
        }
        let severidad = match h.severidad.trim().to_lowercase().as_str() {
            "grave" => "grave",
            "leve" => "leve",
            _ => "medio",
        };
        let limpio = |v: Option<String>| -> Option<String> {
            v.map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(|s| truncar_en(&s, 400))
        };
        salida.push(Hallazgo {
            severidad: severidad.to_string(),
            titulo: truncar_en(&titulo, 400),
            detalle: truncar_en(&detalle, 400),
            evidencia: limpio(h.evidencia),
            referencia: limpio(h.referencia),
            base_legal: limpio(h.base_legal),
            correccion: limpio(h.correccion),
        });
    }
    salida
}

// ---------------------------------------------------------------------------
// IA local (Ollama en loopback)
// ---------------------------------------------------------------------------

const DETALLE_NO_DETECTADO: &str = "No se detectó Ollama en esta PC (127.0.0.1:11434). Instala Ollama y descarga un modelo Qwen (ej. qwen3:4b) para análisis con IA.";
const DETALLE_DETECTADO: &str = "Ollama local detectado con modelos Qwen";

/// Modelos instalados en Ollama según `GET {base}/api/tags`. Cualquier
/// fallo (red, timeout, HTTP no-2xx, JSON inválido) ⇒ lista vacía.
async fn modelos_en(base: &str) -> Vec<String> {
    let base = base.trim_end_matches('/');
    let cliente = match reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
    {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    let respuesta = match cliente.get(format!("{base}/api/tags")).send().await {
        Ok(r) if r.status().is_success() => r,
        _ => return Vec::new(),
    };
    // Sin feature `json` de reqwest: se parsea el cuerpo como texto.
    let texto_cuerpo = match respuesta.text().await {
        Ok(t) => t,
        Err(_) => return Vec::new(),
    };
    let valor: serde_json::Value = match serde_json::from_str(&texto_cuerpo) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    valor
        .get("models")
        .and_then(|m| m.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m.get("name").and_then(|n| n.as_str()))
                .map(|s| s.to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Detecta Ollama en `base` (producción: [`OLLAMA_BASE`]). Nunca devuelve
/// `Err`: sin Ollama la app sigue funcionando con el resumen básico.
async fn detectar_ia_en(base: &str) -> InfoIA {
    let modelos = modelos_en(base).await;
    if modelos.is_empty() {
        // Distinguir "sin Ollama" de "Ollama sin modelos" haría una
        // segunda petición; basta el detalle honesto de no-detectado
        // cuando la lista viene vacía por red, y el de sin-modelos solo
        // se afirma cuando el servidor respondió OK (lo sabemos porque
        // `modelos_en` vacío también cubre fallo de red). Para no mentir
        // se usa el mensaje de no-detectado ante cualquier lista vacía,
        // que sigue siendo accionable (instalar/descargar).
        return InfoIA {
            disponible: false,
            modelos: Vec::new(),
            detalle: DETALLE_NO_DETECTADO.to_string(),
        };
    }
    InfoIA {
        disponible: true,
        modelos,
        detalle: DETALLE_DETECTADO.to_string(),
    }
}

/// Detecta Ollama en loopback (`http://127.0.0.1:11434`).
pub async fn detectar_ia() -> InfoIA {
    detectar_ia_en(OLLAMA_BASE).await
}

/// Primer modelo que mencione `qwen`, o el primero de la lista.
fn elegir_modelo(modelos: &[String]) -> Option<String> {
    modelos
        .iter()
        .find(|m| m.to_lowercase().contains("qwen"))
        .cloned()
        .or_else(|| modelos.first().cloned())
}

/// Guarda `analisis.json` del documento y refleja `tiene_analisis` en el
/// índice (best-effort: `listar` lo recalcula desde el disco).
fn guardar_analisis(
    app_data: &Path,
    doc_id: &str,
    analisis: &AnalisisIA,
) -> Result<(), CommandError> {
    let dir_doc = dir_destino(app_data, DestinoAnalisis::Analisis).join(doc_id);
    let json = serde_json::to_string_pretty(analisis).map_err(|_| error_local())?;
    fs::write(dir_doc.join("analisis.json"), json).map_err(|_| error_local())?;
    let mut indice = cargar_indice(app_data, DestinoAnalisis::Analisis);
    for entrada in &mut indice {
        if entrada.id == doc_id {
            entrada.tiene_analisis = true;
        }
    }
    let _ = guardar_indice(app_data, DestinoAnalisis::Analisis, &indice);
    Ok(())
}

/// Hallazgo crudo del modelo (forma tolerante de [`Hallazgo`]).
#[derive(Debug, Default, Deserialize)]
struct HallazgoParcial {
    #[serde(default)]
    severidad: String,
    #[serde(default)]
    titulo: String,
    #[serde(default)]
    detalle: String,
    #[serde(default)]
    evidencia: Option<String>,
    #[serde(default)]
    referencia: Option<String>,
    #[serde(default)]
    base_legal: Option<String>,
    #[serde(default)]
    correccion: Option<String>,
}

/// Forma parcial devuelta por el modelo: claves del JSON pedido en el
/// prompt, todas con default vacío si el modelo las omite.
#[derive(Debug, Default, Deserialize)]
struct AnalisisParcial {
    #[serde(default)]
    resumen: String,
    #[serde(default)]
    puntos_clave: Vec<String>,
    #[serde(default)]
    riesgos: Vec<String>,
    #[serde(default)]
    plazos: Vec<String>,
    #[serde(default)]
    montos: Vec<String>,
    #[serde(default)]
    requisitos_minimos: Vec<String>,
    #[serde(default)]
    comparacion_contrato: Vec<String>,
    #[serde(default)]
    hallazgos: Vec<HallazgoParcial>,
    #[serde(default)]
    aspectos_correctos: Vec<String>,
    #[serde(default)]
    contraste_documentos: Vec<String>,
    #[serde(default)]
    checklist_faltantes: Vec<String>,
}

fn limpiar_lista_modelo_n(valores: Vec<String>, tope: usize) -> Vec<String> {
    valores
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .take(tope)
        .collect()
}

/// Limpia una lista del modelo: recorta, descarta vacíos, tope 10.
fn limpiar_lista_modelo(valores: Vec<String>) -> Vec<String> {
    limpiar_lista_modelo_n(valores, 10)
}

/// Código visible de un proceso (espejo de `codigoProcesoVisible` en el
/// frontend): quita el prefijo conocido del publicador SERCOP
/// (`ocds-5wno2w-`, sin distinción de mayúsculas) y también el segmento
/// final `-{dígitos}` cuando es todo dígitos ASCII de longitud ≥ 4 (el ID
/// interno de solicompra, no parte del código publicado; p. ej.
/// `SIE-DP13S-2026-014-479937` → `SIE-DP13S-2026-014`,
/// `SIE-HPDA-2025-026-2728` → `SIE-HPDA-2025-026`). Con <4 dígitos el
/// segmento se conserva, y los códigos `CE-…` nunca se recortan (su orden
/// de catálogo es parte del código). Vacío ⇒ vacío.
fn codigo_visible(codigo: &str) -> String {
    let limpio = codigo.trim();
    let prefijo = "ocds-5wno2w-";
    // `.get(..)` en vez de indexar: jamás entra en pánico con texto no ASCII.
    let sin_prefijo = match limpio.get(prefijo.len()..) {
        Some(resto)
            if limpio
                .get(..prefijo.len())
                .is_some_and(|p| p.eq_ignore_ascii_case(prefijo)) =>
        {
            resto
        }
        _ => limpio,
    };
    let es_catalogo = sin_prefijo
        .get(..3)
        .is_some_and(|p| p.eq_ignore_ascii_case("ce-"));
    if !es_catalogo {
        if let Some(pos) = sin_prefijo.rfind('-') {
            let ultimo = &sin_prefijo[pos + 1..];
            if pos > 0 && ultimo.len() >= 4 && ultimo.bytes().all(|b| b.is_ascii_digit()) {
                return sin_prefijo[..pos].to_string();
            }
        }
    }
    sin_prefijo.to_string()
}

/// Normaliza un código/OCID parcial al OCID completo del registro: si
/// (en minúsculas) ya empieza con `ocds-` se usa tal cual (recortado);
/// si no, se antepone el prefijo del publicador SERCOP.
fn ocid_completo(ocid: &str) -> String {
    let limpio = ocid.trim();
    if limpio.to_lowercase().starts_with("ocds-") {
        limpio.to_string()
    } else {
        format!("ocds-5wno2w-{limpio}")
    }
}

/// Número para los resúmenes de contexto: `Display` de f64 ya imprime
/// enteros sin decimales (`12345.0` → `12345`) y decimales tal cual.
fn numero_contexto(valor: f64) -> String {
    format!("{valor}")
}

/// Dinero para los resúmenes de contexto: `$` + entero agrupado por
/// miles con dos decimales (`$170,000.00`), sin dependencia de locale.
fn formato_dinero(valor: f64) -> String {
    let negativo = valor < 0.0;
    let centavos = (valor.abs() * 100.0).round() as u64;
    let entero = (centavos / 100).to_string();
    let decimales = centavos % 100;
    let mut agrupado = String::with_capacity(entero.len() + entero.len() / 3);
    for (i, c) in entero.chars().enumerate() {
        if i > 0 && (entero.len() - i) % 3 == 0 {
            agrupado.push(',');
        }
        agrupado.push(c);
    }
    format!(
        "{}{}.{:02}",
        if negativo { "-$" } else { "$" },
        agrupado,
        decimales
    )
}

/// Recorta a `max` caracteres por borde de palabra, con `…` si cortó.
fn truncar_palabra(texto: &str, max: usize) -> String {
    if texto.chars().count() <= max {
        return texto.to_string();
    }
    let corte: String = texto.chars().take(max).collect();
    let recortado = match corte.rfind(' ') {
        Some(i) if i > 0 => &corte[..i],
        _ => corte.as_str(),
    };
    format!("{}…", recortado.trim_end())
}

/// Contexto oficial del proceso listo para el prompt y para el fallback.
struct ContextoProceso {
    /// Resumen acotado (≤2500 caracteres) para la sección DATOS DEL PROCESO.
    resumen: String,
    /// Prefijo breve (`Proceso {codigo}: … `) para anteponer al resumen
    /// extractivo cuando no hay IA.
    prefijo: String,
    /// Divergencias pliego↔contrato calculadas del registro (vacío sin
    /// contrato firmado o sin diferencias de precio/cantidad).
    comparacion: Vec<String>,
}

/// Comparación pliego↔contrato desde el detalle. Lado pliego:
/// `detalle.items` (tender) o, si viene vacío, `detalle.items_adjudicados`.
/// Lado contrato: `contratos[0].items` o, solo si el lado pliego vino del
/// tender, `items_adjudicados` (si ambos lados quedaran del mismo origen
/// las diferencias serían vacías y solo va la línea de monto). Cruce por
/// `id` exacto o clave descripción+CPC normalizada. Con contrato firmado
/// el resultado NUNCA es vacío: líneas de diferencia (tope 10 con la de
/// monto), línea de monto siempre que haya monto del contrato (explícito
/// o suma de subtotales de sus ítems), o la línea honesta final.
fn comparacion_desde_detalle(detalle: &ProcesoDetalle) -> Vec<String> {
    use crate::sercop::ItemProceso;
    let Some(contrato) = detalle.contratos.first() else {
        return Vec::new();
    };
    let vienen_del_tender = !detalle.items.is_empty();
    let pliego_items: &[ItemProceso] = if vienen_del_tender {
        &detalle.items
    } else {
        &detalle.items_adjudicados
    };
    let contrato_items: &[ItemProceso] = if !contrato.items.is_empty() {
        &contrato.items
    } else if vienen_del_tender {
        &detalle.items_adjudicados
    } else {
        &[]
    };
    let mismo_origen = !vienen_del_tender && contrato.items.is_empty();

    let monto_contrato = contrato.monto.or_else(|| {
        let mut suma = 0.0;
        let mut hay = false;
        for it in contrato_items {
            if let (Some(precio), Some(cant)) = (it.precio_unitario, it.cantidad) {
                suma += precio * cant;
                hay = true;
            }
        }
        if hay { Some(suma) } else { None }
    });
    let presupuesto = detalle.presupuesto_referencial.or(detalle.monto_usd);
    let linea_monto = match (monto_contrato, presupuesto) {
        (Some(cm), Some(pm)) if pm > 0.0 => {
            if (cm - pm).abs() / pm > 0.005 {
                let pct = ((cm - pm) / pm * 1000.0).round() / 10.0;
                Some(format!(
                    "Monto contrato {} vs presupuesto referencial {} ({}%)",
                    formato_dinero(cm),
                    formato_dinero(pm),
                    numero_contexto(pct)
                ))
            } else {
                Some(format!(
                    "Monto contrato {} (sin variación frente al presupuesto referencial {})",
                    formato_dinero(cm),
                    formato_dinero(pm)
                ))
            }
        }
        (Some(cm), _) => Some(format!("Monto contrato {}", formato_dinero(cm))),
        _ => None,
    };
    let tope_items = if linea_monto.is_some() { 9 } else { 10 };
    let clave = |it: &ItemProceso| -> String {
        format!(
            "{}|{}",
            it.descripcion
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_lowercase(),
            it.codigo_cpc.as_deref().unwrap_or("").trim().to_lowercase()
        )
    };
    let fmt_pc = |precio: Option<f64>, cant: Option<f64>| -> String {
        format!(
            "${} x{}",
            precio
                .map(numero_contexto)
                .unwrap_or_else(|| "—".to_string()),
            cant.map(numero_contexto).unwrap_or_else(|| "—".to_string())
        )
    };
    let mut usados: Vec<bool> = vec![false; contrato_items.len()];
    let mut lineas: Vec<String> = Vec::new();
    if !mismo_origen {
        for pliego in pliego_items {
            if lineas.len() >= tope_items {
                break;
            }
            let id_pliego = pliego.id.as_deref().unwrap_or("").trim();
            let mut hallado: Option<usize> = None;
            if !id_pliego.is_empty() {
                for (j, c) in contrato_items.iter().enumerate() {
                    if !usados[j] && c.id.as_deref().unwrap_or("").trim() == id_pliego {
                        hallado = Some(j);
                        break;
                    }
                }
            }
            if hallado.is_none() {
                let clave_pliego = clave(pliego);
                if clave_pliego != "|" {
                    for (j, c) in contrato_items.iter().enumerate() {
                        if !usados[j] && clave(c) == clave_pliego {
                            hallado = Some(j);
                            break;
                        }
                    }
                }
            }
            let Some(idx) = hallado else {
                continue;
            };
            usados[idx] = true;
            let del_contrato = &contrato_items[idx];
            // Precio del contrato: el del ítem; si falta y el contrato
            // tiene UN solo ítem con monto explícito, se deriva
            // monto/cantidad. Sin precio del contrato NO hay línea de
            // diferencia para este ítem (jamás un "contrato $— xN").
            let precio_contrato = del_contrato.precio_unitario.or_else(|| {
                if contrato_items.len() == 1 {
                    match (contrato.monto, del_contrato.cantidad) {
                        (Some(m), Some(c)) if c > 0.0 => Some(m / c),
                        _ => None,
                    }
                } else {
                    None
                }
            });
            let Some(precio_contrato) = precio_contrato else {
                continue;
            };
            let precio_difiere = pliego
                .precio_unitario
                .map(|a| a != precio_contrato)
                .unwrap_or(true);
            let cantidad_difiere = match (pliego.cantidad, del_contrato.cantidad) {
                (Some(a), Some(b)) => a != b,
                (Some(_), None) | (None, Some(_)) => true,
                (None, None) => false,
            };
            if !precio_difiere && !cantidad_difiere {
                continue;
            }
            let desc = pliego
                .descripcion
                .as_deref()
                .map(|d| {
                    let limpio = d.split_whitespace().collect::<Vec<_>>().join(" ");
                    truncar_palabra(&limpio, 70)
                })
                .filter(|d| !d.is_empty())
                .unwrap_or_else(|| "Ítem".to_string());
            lineas.push(format!(
                "{}: pliego {} → contrato {}",
                desc,
                fmt_pc(pliego.precio_unitario, pliego.cantidad),
                fmt_pc(Some(precio_contrato), del_contrato.cantidad)
            ));
        }
    }
    if let Some(lm) = linea_monto {
        lineas.push(lm);
    }
    if lineas.is_empty() {
        lineas.push(
            "Existe contrato firmado; el registro no trae montos ni ítems para comparar."
                .to_string(),
        );
    }
    lineas
}

/// Construye el contexto del proceso desde su detalle OCDS. Líneas con
/// datos ausentes se omiten; a lo sumo 20 ítems; total acotado a 2500
/// caracteres. Función pura (testeable sin red).
fn contexto_desde_detalle(detalle: &ProcesoDetalle) -> ContextoProceso {
    let codigo = detalle
        .codigo_proceso
        .as_deref()
        .map(codigo_visible)
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| codigo_visible(&detalle.ocid));
    let tipo_o_metodo = detalle
        .tipo_proceso
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| detalle.metodo.as_deref().filter(|s| !s.trim().is_empty()));

    let mut lineas: Vec<String> = Vec::new();
    if !codigo.is_empty() {
        lineas.push(format!("Código: {codigo}"));
    }
    if let Some(titulo) = detalle.titulo.as_deref().filter(|s| !s.trim().is_empty()) {
        lineas.push(format!("Título: {}", titulo.trim()));
    }
    if let Some(entidad) = detalle.entidad.as_deref().filter(|s| !s.trim().is_empty()) {
        match detalle
            .entidad_ruc
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            Some(ruc) => lineas.push(format!("Entidad: {} (RUC {})", entidad.trim(), ruc.trim())),
            None => lineas.push(format!("Entidad: {}", entidad.trim())),
        }
    }
    if let Some(tipo) = tipo_o_metodo {
        lineas.push(format!("Tipo/Método: {}", tipo.trim()));
    }
    if let Some(monto) = detalle.monto_usd {
        lineas.push(format!("Monto: {}", formato_dinero(monto)));
    }
    if let Some(estado) = detalle.estado.as_deref().filter(|s| !s.trim().is_empty()) {
        lineas.push(format!("Estado: {}", estado.trim()));
    }
    if let Some(cierre) = detalle
        .fecha_fin
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        lineas.push(format!("Cierre: {}", cierre.trim()));
    }
    if detalle.items.is_empty() {
        lineas.push("Ítems: (sin ítems en el record)".to_string());
    } else {
        lineas.push("Ítems:".to_string());
        for item in detalle.items.iter().take(20) {
            let mut partes: Vec<String> = Vec::new();
            if let Some(desc) = item.descripcion.as_deref().filter(|s| !s.trim().is_empty()) {
                partes.push(desc.trim().to_string());
            }
            if let Some(cpc) = item.codigo_cpc.as_deref().filter(|s| !s.trim().is_empty()) {
                partes.push(format!("CPC {}", cpc.trim()));
            }
            if let Some(cantidad) = item.cantidad {
                partes.push(format!("Cantidad {}", numero_contexto(cantidad)));
            }
            if let Some(precio) = item.precio_unitario {
                partes.push(format!("Precio {}", numero_contexto(precio)));
            }
            lineas.push(format!("- {}", partes.join(" | ")));
        }
    }
    let resumen = truncar_en(&lineas.join("\n"), 2500);

    // Prefijo del fallback: "Proceso {codigo}: {entidad} · {tipo} · Monto {monto}. "
    let mut segmentos: Vec<String> = Vec::new();
    if let Some(entidad) = detalle.entidad.as_deref().filter(|s| !s.trim().is_empty()) {
        segmentos.push(entidad.trim().to_string());
    }
    if let Some(tipo) = tipo_o_metodo {
        segmentos.push(tipo.trim().to_string());
    }
    if let Some(monto) = detalle.monto_usd {
        segmentos.push(format!("Monto {}", formato_dinero(monto)));
    }
    let prefijo = if codigo.is_empty() && segmentos.is_empty() {
        String::new()
    } else if segmentos.is_empty() {
        format!("Proceso {codigo}. ")
    } else if codigo.is_empty() {
        format!("Proceso: {}. ", segmentos.join(" · "))
    } else {
        format!("Proceso {codigo}: {}. ", segmentos.join(" · "))
    };

    ContextoProceso {
        resumen,
        prefijo,
        comparacion: comparacion_desde_detalle(detalle),
    }
}

/// Obtiene el contexto oficial del proceso si hay cliente SERCOP y un
/// código no vacío. CUALQUIER error del registro (404, red, parseo) ⇒
/// `None`: el análisis continúa sin contexto, jamás falla por esto.
async fn contexto_del_proceso(
    sercop: Option<&SercopClient>,
    ocid: Option<&str>,
) -> Option<ContextoProceso> {
    let cliente = sercop?;
    let codigo = ocid?.trim();
    if codigo.is_empty() {
        return None;
    }
    match cliente.record(&ocid_completo(codigo)).await {
        Ok(outcome) => Some(contexto_desde_detalle(&outcome.detalle)),
        Err(_) => None,
    }
}

/// Corpus legal local: texto de cada documento de la base legal (los que
/// fallen al leerse se saltan en silencio).
fn cargar_corpus_legal(app_data: &Path) -> Vec<(String, String)> {
    let mut corpus: Vec<(String, String)> = Vec::new();
    for entrada in cargar_indice(app_data, DestinoAnalisis::Legal) {
        if !id_valido(&entrada.id) {
            continue;
        }
        let ruta_texto = dir_destino(app_data, DestinoAnalisis::Legal)
            .join(&entrada.id)
            .join("texto.txt");
        if let Ok(texto_legal) = fs::read_to_string(&ruta_texto) {
            corpus.push((entrada.nombre_original, texto_legal));
        }
    }
    corpus
}

/// Analiza un documento contra Ollama en `base` (producción:
/// [`OLLAMA_BASE`]). Sin modelo disponible devuelve el resumen básico
/// extractivo (nunca `Err` por ausencia de IA).
async fn analizar_en(
    app_data: &Path,
    doc_id: &str,
    modelo: Option<String>,
    sercop: Option<&SercopClient>,
    ocid: Option<&str>,
    base: &str,
    ia_remota: Option<&IaRemotaConfig>,
) -> Result<AnalisisIA, CommandError> {
    let texto_doc = leer_texto(app_data, DestinoAnalisis::Analisis, doc_id)?;
    if texto_doc.trim().chars().count() < MIN_TEXTO_CHARS {
        return Err(error_sin_texto());
    }

    // Corpus legal opcional: texto de cada documento de la base legal
    // (los que fallen al leerse se saltan en silencio).
    let corpus = cargar_corpus_legal(app_data);
    let pasajes = pasajes_ampliados(&texto_doc, &corpus);

    // Contexto oficial del proceso (opcional): si el registro OCDS se
    // puede leer, el análisis contrasta el documento contra él; si no,
    // se continúa sin contexto (nunca es motivo de error).
    let contexto = contexto_del_proceso(sercop, ocid).await;

    let resultado = analizar_texto(&texto_doc, pasajes, modelo, base, contexto, ia_remota).await?;
    guardar_analisis(app_data, doc_id, &resultado)?;
    Ok(resultado)
}

/// Arma (instrucción de sistema, contenido de usuario) compartidos por
/// Ollama y la API remota. Con contexto agrega la contrastación y la
/// sección COMPARACIÓN PLIEGO-CONTRATO cuando hay divergencias calculadas.
fn construir_prompt(
    texto: &str,
    pasajes: &[String],
    contexto: Option<&ContextoProceso>,
) -> (String, String) {
    let pasajes_texto = if pasajes.is_empty() {
        "(sin base legal cargada)".to_string()
    } else {
        pasajes.join("\n\n")
    };
    let mut instruccion_sistema = "Actúa como Auditor Experto en Contratación Pública del Ecuador (LOSNCP, RGLOSNCP, Normativa Secundaria SERCOP, COA, PGE y NCI grupo 406). Audita el expediente: 1) resumen ejecutivo y nivel de riesgo justificado; 2) matriz de consistencia entre documentos (objeto/CPC, presupuesto con/sin IVA, plazo, forma de pago, cronología y firmas: reporta solo discrepancias); 3) hallazgos con evidencia exacta (documento y texto), base legal SOLO si consta en los pasajes o el contexto entregados (nunca inventes artículos; sin respaldo en ese material, descríbela genérica sin número) y corrección recomendada; 4) checklist de documentos faltantes. Si un dato no consta, escribe 'NO CONSTA EN EL EXPEDIENTE'. Sé técnico y directo, sin glosas. Responde SOLO JSON válido con claves: resumen (string), puntos_clave (array de strings), riesgos (array), plazos (array), montos (array), requisitos_minimos (array: requisitos mínimos o habilitantes exigidos en el pliego — experiencia, patrimonio, personal, certificaciones, equipo, plazos mínimos — solo lo que el texto diga), comparacion_contrato (array: SOLO si el contexto trae contrato firmado, divergencias concretas pliego vs contrato en precios, cantidades, montos o plazos; vacío si no hay contrato), hallazgos (array de objetos {severidad: \"grave\"|\"medio\"|\"leve\", titulo, detalle, evidencia (fragmento textual del documento y su sección, si aplica), referencia (pasaje [P#] relacionado, si aplica), base_legal (norma/artículo SOLO si consta en los pasajes o el contexto entregados; nunca inventes artículos), correccion (acción correctiva recomendada concreta)}: errores u omisiones del pliego frente a la normativa vigente y a sus propios requisitos — graves: omisiones críticas como garantías ausentes, anticipo sin garantía que lo respalde, plazos imposibles o ausentes, requisitos imposibles de cumplir o excluyentes sin sustento, criterios de evaluación ausentes o discriminatorios, multas desproporcionadas; medios: garantía de fiel cumplimiento, plazo de ejecución, forma de pago, multas o presupuesto referencial no mencionados; leves: vigencia de la oferta, criterios de evaluación o cronograma no mencionados. Cita la evidencia textual exacta cuando exista; no afirmes incumplimientos que el texto no sustente), aspectos_correctos (array: aspectos del pliego que cumplen lo exigible según el propio texto — garantías, plazos, forma de pago, presupuesto, requisitos y demás menciones correctas — solo lo que el texto diga), contraste_documentos (array: cotejo del pliego contra las secciones presentes encabezadas === [Tipo] — Informe de Necesidad, Estudio de Mercado, Especificaciones Técnicas y Términos de Referencia — en objeto, cantidades y especificaciones/valores técnicos, presupuesto, plazos y requisitos; formato de línea \"{Tipo} vs pliego: ...\"; las diferencias de presupuesto, objeto o cantidades también deben ir como hallazgos graves), checklist_faltantes (array: documentos del expediente no encontrados entre los analizados — PAC, Informe de Necesidad, Estudio de Mercado, Términos de Referencia, Especificaciones Técnicas, Certificación Presupuestaria, Resolución, Pliego — con el formato \"No se encontró entre los documentos analizados: {Tipo}.\"). Básate únicamente en el texto del documento y los pasajes legales citados [P#]; no inventes normas ni cifras. En riesgos cita el pasaje [P#] cuando aplique.".to_string();
    let contenido_usuario = match contexto {
        Some(ctx) => {
            instruccion_sistema.push_str(
                " Contrasta el documento contra los datos del proceso (montos, ítems, plazos) y menciónalo en riesgos si hay inconsistencias. Si hay sección COMPARACIÓN PLIEGO-CONTRATO, úsala para comparacion_contrato sin inventar divergencias nuevas.",
            );
            let seccion_comparacion = if ctx.comparacion.is_empty() {
                String::new()
            } else {
                format!(
                    "\n\nCOMPARACIÓN PLIEGO-CONTRATO (registro oficial):\n{}",
                    ctx.comparacion.join("\n")
                )
            };
            format!(
                "DOCUMENTO:\n{}\n\nDATOS DEL PROCESO (registro oficial OCDS):\n{}{}\n\nPASAJES LEGALES:\n{}",
                truncar_en(texto, 12000),
                ctx.resumen,
                seccion_comparacion,
                pasajes_texto
            )
        }
        None => format!(
            "DOCUMENTO:\n{}\n\nPASAJES LEGALES:\n{}",
            truncar_en(texto, 12000),
            pasajes_texto
        ),
    };
    (instruccion_sistema, contenido_usuario)
}

/// Parsea el contenido textual del modelo (JSON tolerante: primer `{`…
/// último `}`) a `AnalisisIA`. Errores con `error_respuesta_ia`.
fn analisis_desde_contenido(
    contenido: &str,
    modelo: String,
    pasajes: &[String],
    contexto: &Option<ContextoProceso>,
) -> Result<AnalisisIA, CommandError> {
    let inicio = contenido.find('{').ok_or_else(error_respuesta_ia)?;
    let fin = contenido.rfind('}').ok_or_else(error_respuesta_ia)?;
    if fin < inicio {
        return Err(error_respuesta_ia());
    }
    let fragmento = contenido.get(inicio..=fin).ok_or_else(error_respuesta_ia)?;
    let parcial: AnalisisParcial =
        serde_json::from_str(fragmento).map_err(|_| error_respuesta_ia())?;
    if parcial.resumen.trim().is_empty() {
        return Err(error_respuesta_ia());
    }
    let comparacion_modelo = limpiar_lista_modelo(parcial.comparacion_contrato);
    let hallazgos = hallazgos_desde_modelo(parcial.hallazgos);
    let veredicto = veredicto_desde_hallazgos(&hallazgos);
    let aspectos_correctos = limpiar_lista_modelo(parcial.aspectos_correctos);
    let contraste_documentos = limpiar_lista_modelo_n(parcial.contraste_documentos, 12);
    let checklist_modelo = limpiar_lista_modelo_n(parcial.checklist_faltantes, 12);
    let normalizado = crate::sercop::sin_tildes(parcial.resumen.trim()).to_lowercase();
    let mut criterios: Vec<String> = Vec::new();
    if normalizado.contains("certific") {
        criterios.push("certificación".to_string());
    }
    if normalizado.contains("poa") || normalizado.contains("plan anual") {
        criterios.push("POA".to_string());
    }
    if normalizado.contains("especificacion") || normalizado.contains("especificaciones") {
        criterios.push("especificaciones técnicas".to_string());
    }
    if normalizado.contains("termino") || normalizado.contains("terminos") {
        criterios.push("términos del proceso".to_string());
    }
    if normalizado.contains("informe") || normalizado.contains("informes") {
        criterios.push("informes".to_string());
    }
    if normalizado.contains("estudio de mercado") || normalizado.contains("estudios de mercado") {
        criterios.push("estudios de mercado".to_string());
    }
    if normalizado.contains("resolucion") || normalizado.contains("resoluciones") {
        criterios.push("resoluciones".to_string());
    }
    if normalizado.contains("garantia") || normalizado.contains("garantía") {
        criterios.push("garantía de fiel cumplimiento".to_string());
    }
    if normalizado.contains("anticipo") {
        criterios.push("anticipos y garantías".to_string());
    }
    if normalizado.contains("plazo") {
        criterios.push("plazos de ejecución".to_string());
    }
    if normalizado.contains("presupuest") {
        criterios.push("datos presupuestarios".to_string());
    }
    let criterios_analisis = if criterios.is_empty() {
        vec!["revisión general".to_string()]
    } else {
        criterios
    };

    let mut caras: Vec<String> = Vec::new();
    if normalizado.contains("pliego") || normalizado.contains("pliegos") {
        caras.push("pliego".to_string());
    }
    if normalizado.contains("contrato") || normalizado.contains("contratos") {
        caras.push("contrato".to_string());
    }
    if normalizado.contains("et") || normalizado.contains("tdr") {
        caras.push("ET/TDR".to_string());
    }
    if normalizado.contains("presupuest") || normalizado.contains("budget") {
        caras.push("presupuesto".to_string());
    }
    if normalizado.contains("garant") {
        caras.push("garantías".to_string());
    }
    if normalizado.contains("anticipo") {
        caras.push("anticipos".to_string());
    }
    if normalizado.contains("cronograma") || normalizado.contains("calendario") {
        caras.push("cronograma".to_string());
    }
    if normalizado.contains("evaluaci") {
        caras.push("criterios de evaluación".to_string());
    }
    let caras_analisis = if caras.is_empty() {
        vec!["general".to_string()]
    } else {
        caras
    };

    let mut fases: Vec<String> = Vec::new();
    if normalizado.contains("fase preparatoria") || normalizado.contains("preparatoria") {
        fases.push("preparatoria".to_string());
        fases.push("requisitos legales mínimos".to_string());
    }
    if normalizado.contains("fase de ejec") || normalizado.contains("ejecución") {
        fases.push("ejecución".to_string());
    }
    if normalizado.contains("fase de cierre") || normalizado.contains("cierre") {
        fases.push("cierre".to_string());
    }
    if normalizado.contains("resolucion") || normalizado.contains("resoluciones") {
        fases.push("resoluciones".to_string());
    }
    if normalizado.contains("certific") {
        fases.push("certificaciones".to_string());
    }
    if normalizado.contains("anticipo") && normalizado.contains("garant") {
        fases.push("anticipo con garantía".to_string());
    }
    let fases_proceso = if fases.is_empty() {
        vec!["desconocida".to_string()]
    } else {
        fases
    };

    Ok(AnalisisIA {
        resumen: parcial.resumen,
        puntos_clave: parcial.puntos_clave,
        riesgos: parcial.riesgos,
        plazos: parcial.plazos,
        montos: parcial.montos,
        modelo,
        generado_en: ahora_rfc3339(),
        fundamento: !pasajes.is_empty(),
        con_contexto_proceso: contexto.is_some(),
        requisitos_minimos: limpiar_lista_modelo(parcial.requisitos_minimos),
        comparacion_contrato: if comparacion_modelo.is_empty() {
            contexto
                .as_ref()
                .map(|ctx| ctx.comparacion.clone())
                .unwrap_or_default()
        } else {
            comparacion_modelo
        },
        hallazgos,
        veredicto,
        aspectos_correctos,
        contraste_documentos,
        checklist_faltantes: checklist_modelo,
        comparativa_items: Vec::new(),
        comparativa_resumen: String::new(),
        criterios_analisis,
        caras_analisis,
        fases_proceso,
        garantias_exigidas: vec![],
        parametros_calificacion: vec![],
        equipo_tecnico: vec![],
        experiencia_equipo: vec![],
    })
}

/// Llama al chat de un proveedor remoto compatible con OpenAI. Cualquier
/// falla (red, HTTP, forma inesperada) ⇒ `IA_REMOTA_ERROR` genérico, sin
/// eco de clave/URL: en modo remoto NO hay fallback extractivo silencioso.
async fn analizar_remoto_chat(
    cfg: &IaRemotaConfig,
    sistema: &str,
    usuario: &str,
    pasajes: &[String],
    contexto: &Option<ContextoProceso>,
) -> Result<AnalisisIA, CommandError> {
    let cliente = cliente_ia_remota(cfg, Duration::from_secs(90))?;
    let cuerpo = serde_json::json!({
        "model": cfg.modelo,
        "temperature": 0.2,
        "messages": [
            {"role": "system", "content": sistema},
            {"role": "user", "content": usuario}
        ]
    });
    let cuerpo_texto = serde_json::to_string(&cuerpo).map_err(|_| error_ia_remota())?;
    let respuesta = cliente
        .post(format!("{}/chat/completions", cfg.base_url))
        .bearer_auth(&cfg.api_key)
        .header("content-type", "application/json")
        .body(cuerpo_texto)
        .send()
        .await
        .map_err(|_| error_ia_remota())?;
    if !respuesta.status().is_success() {
        return Err(error_ia_remota());
    }
    let texto_respuesta = respuesta.text().await.map_err(|_| error_ia_remota())?;
    let valor: serde_json::Value =
        serde_json::from_str(&texto_respuesta).map_err(|_| error_ia_remota())?;
    let contenido = valor
        .get("choices")
        .and_then(|c| c.as_array())
        .and_then(|a| a.first())
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .ok_or_else(error_ia_remota)?;
    analisis_desde_contenido(contenido, cfg.modelo.clone(), pasajes, contexto)
        .map_err(|_| error_ia_remota())
}

/// Prueba la conexión con un proveedor remoto: `GET {base}/models` con la
/// clave; ante 404 reintenta con un chat mínimo. Mensajes genéricos sin
/// eco de la clave ni de la URL.
pub async fn probar_ia_remota(cfg: &IaRemotaConfig) -> Result<String, CommandError> {
    let cfg = validar_ia_remota(cfg)?;
    let cliente = cliente_ia_remota(&cfg, Duration::from_secs(15))?;
    let respuesta = cliente
        .get(format!("{}/models", cfg.base_url))
        .bearer_auth(&cfg.api_key)
        .send()
        .await
        .map_err(|_| error_ia_remota())?;
    let estado = respuesta.status();
    if estado.is_success() {
        let texto = respuesta.text().await.unwrap_or_default();
        let conteo = serde_json::from_str::<serde_json::Value>(&texto)
            .ok()
            .and_then(|v| v.get("data").and_then(|d| d.as_array()).map(|a| a.len()));
        return Ok(match conteo {
            Some(n) => format!("Conexión correcta: {n} modelos disponibles."),
            None => "Conexión correcta.".to_string(),
        });
    }
    if estado.as_u16() == 404 {
        let cuerpo = serde_json::json!({
            "model": cfg.modelo,
            "messages": [{"role": "user", "content": "ping"}],
            "max_tokens": 1
        });
        let cuerpo_texto = serde_json::to_string(&cuerpo).map_err(|_| error_ia_remota())?;
        let chat = cliente
            .post(format!("{}/chat/completions", cfg.base_url))
            .bearer_auth(&cfg.api_key)
            .header("content-type", "application/json")
            .body(cuerpo_texto)
            .send()
            .await
            .map_err(|_| error_ia_remota())?;
        if chat.status().is_success() {
            return Ok("Conexión correcta por chat.".to_string());
        }
    }
    Err(error_ia_remota())
}

/// Fallback extractivo compartido: resumen básico + prefijo del proceso
/// y comparación calculada cuando hay contexto. Es la salida honesta sin
/// IA (Ollama ausente/caído): jamás un error de conexión disfrazado.
fn extractivo_con_contexto(
    texto: &str,
    contexto: &Option<ContextoProceso>,
    pasajes: &[String],
) -> AnalisisIA {
    let mut basico = resumen_basico(texto);
    if let Some(ctx) = contexto {
        basico.con_contexto_proceso = true;
        basico.comparacion_contrato = ctx.comparacion.clone();
        basico.resumen = truncar_en(&format!("{}{}", ctx.prefijo, basico.resumen), 1000);
    }
    // Con pasajes reales las referencias de los hallazgos se resuelven
    // contra la base legal (resumen_basico las deja vacías).
    basico.hallazgos = hallazgos_basicos(texto, pasajes, &basico.requisitos_minimos, None);
    // Cotejo determinista entre documentos del bundle (si hay secciones)
    // y sus hallazgos graves de presupuesto ANTES de derivar el veredicto.
    basico.contraste_documentos = contraste_basico(texto);
    basico.checklist_faltantes = checklist_faltantes(&secciones_del_texto(texto));
    basico.hallazgos.extend(hallazgos_contraste(texto));
    basico.veredicto = veredicto_desde_hallazgos(&basico.hallazgos);
    basico
}

/// Núcleo de análisis compartido (documento local y pliego completo):
/// elige el modelo efectivo, llama a Ollama en `ollama_base` y, sin modelo
/// disponible, degrada al resumen extractivo con el prefijo del proceso
/// cuando hay contexto oficial. Jamás persiste nada: eso es del llamador.
async fn analizar_texto(
    texto: &str,
    pasajes: Vec<String>,
    modelo: Option<String>,
    ollama_base: &str,
    contexto: Option<ContextoProceso>,
    ia_remota: Option<&IaRemotaConfig>,
) -> Result<AnalisisIA, CommandError> {
    // Proveedor remoto configurado: manda sobre Ollama y sobre el modelo
    // pedido; sin fallback extractivo si falla (error honesto).
    if let Some(cfg) = ia_remota {
        let cfg = validar_ia_remota(cfg)?;
        let (sistema, usuario) = construir_prompt(texto, &pasajes, contexto.as_ref());
        let mut resultado =
            analizar_remoto_chat(&cfg, &sistema, &usuario, &pasajes, &contexto).await?;
        if resultado.hallazgos.is_empty() {
            resultado.hallazgos = hallazgos_basicos(texto, &pasajes, &resultado.requisitos_minimos, None);
        }
        if resultado.aspectos_correctos.is_empty() {
            resultado.aspectos_correctos = aspectos_basicos(texto, &resultado.requisitos_minimos);
        }
        if resultado.contraste_documentos.is_empty() {
            resultado.contraste_documentos = contraste_basico(texto);
        }
        // Checklist determinista: manda sobre la salida del modelo.
        resultado.checklist_faltantes = checklist_faltantes(&secciones_del_texto(texto));
        completar_ficha_determinista(&mut resultado, texto);
        extender_hallazgos_contraste(&mut resultado.hallazgos, texto);
        resultado.veredicto = veredicto_desde_hallazgos(&resultado.hallazgos);
        return Ok(resultado);
    }
    // Modelo efectivo: el pedido (sin tocar la red para detectarlo), o el
    // Qwen detectado, o el primero detectado, o ninguno ⇒ extractivo.
    let modelo_efectivo: Option<String> = match modelo {
        Some(pedido) if !pedido.trim().is_empty() => Some(pedido.trim().to_string()),
        _ => {
            let info = detectar_ia_en(ollama_base).await;
            if info.disponible {
                elegir_modelo(&info.modelos)
            } else {
                None
            }
        }
    };

    let resultado = match modelo_efectivo {
        None => extractivo_con_contexto(texto, &contexto, &pasajes),
        Some(modelo_usado) => {
            let (instruccion_sistema, contenido_usuario) =
                construir_prompt(texto, &pasajes, contexto.as_ref());
            let cuerpo = serde_json::json!({
                "model": modelo_usado,
                "stream": false,
                "messages": [
                    {
                        "role": "system",
                        "content": instruccion_sistema
                    },
                    {
                        "role": "user",
                        "content": contenido_usuario
                    }
                ]
            });
            // Modo local (sin remota): cualquier falla de transporte o
            // HTTP de Ollama degrada al extractivo — jamás el error
            // «contactar el modelo local» como resultado del análisis.
            let cliente = match reqwest::Client::builder()
                .timeout(Duration::from_secs(90))
                .build()
            {
                Ok(c) => c,
                Err(_) => return Ok(extractivo_con_contexto(texto, &contexto, &pasajes)),
            };
            let base_limpia = ollama_base.trim_end_matches('/');
            let cuerpo_texto = match serde_json::to_string(&cuerpo) {
                Ok(ct) => ct,
                Err(_) => return Ok(extractivo_con_contexto(texto, &contexto, &pasajes)),
            };
            let respuesta = match cliente
                .post(format!("{base_limpia}/api/chat"))
                .header("content-type", "application/json")
                .body(cuerpo_texto)
                .send()
                .await
            {
                Ok(r) => r,
                Err(_) => return Ok(extractivo_con_contexto(texto, &contexto, &pasajes)),
            };
            if !respuesta.status().is_success() {
                return Ok(extractivo_con_contexto(texto, &contexto, &pasajes));
            }
            let texto_respuesta = respuesta.text().await.map_err(|_| error_respuesta_ia())?;
            let valor: serde_json::Value =
                serde_json::from_str(&texto_respuesta).map_err(|_| error_respuesta_ia())?;
            let contenido = valor
                .get("message")
                .and_then(|m| m.get("content"))
                .and_then(|c| c.as_str())
                .ok_or_else(error_respuesta_ia)?;
            analisis_desde_contenido(contenido, modelo_usado, &pasajes, &contexto)?
        }
    };

    // Punto único de cierre: si el modelo no trajo hallazgos se usan las
    // comprobaciones deterministas y el veredicto siempre se deriva de
    // los hallazgos finales (camino IA local; el extractivo ya lo trae).
    let mut resultado = resultado;
    if resultado.hallazgos.is_empty() {
        resultado.hallazgos = hallazgos_basicos(texto, &pasajes, &resultado.requisitos_minimos, None);
    }
    if resultado.aspectos_correctos.is_empty() {
        resultado.aspectos_correctos = aspectos_basicos(texto, &resultado.requisitos_minimos);
    }
    if resultado.contraste_documentos.is_empty() {
        resultado.contraste_documentos = contraste_basico(texto);
    }
    // Checklist determinista: manda sobre la salida del modelo.
    resultado.checklist_faltantes = checklist_faltantes(&secciones_del_texto(texto));
    completar_ficha_determinista(&mut resultado, texto);
    extender_hallazgos_contraste(&mut resultado.hallazgos, texto);
    resultado.veredicto = veredicto_desde_hallazgos(&resultado.hallazgos);
    Ok(resultado)
}

/// Analiza un documento con el modelo local de Ollama (loopback) o, si no
/// hay ninguno, con el resumen básico extractivo. Si se pasa un cliente
/// SERCOP y un código/OCID de proceso, el análisis contrasta además el
/// documento contra el registro oficial OCDS de ese proceso (best-effort:
/// si el registro no se puede leer, se analiza sin contexto).
pub async fn analizar(
    app_data: &Path,
    doc_id: &str,
    modelo: Option<&str>,
    sercop: Option<&SercopClient>,
    ocid: Option<&str>,
    ia_remota: Option<&IaRemotaConfig>,
) -> Result<AnalisisIA, CommandError> {
    analizar_en(
        app_data,
        doc_id,
        modelo.map(|m| m.to_string()),
        sercop,
        ocid,
        OLLAMA_BASE,
        ia_remota,
    )
    .await
}

/// Puntaje de relevancia de un anexo para el pliego completo: nombre y
/// categoría mandan (pliego/ushay/tdr/términos/estudio/anexo) y la
/// extensión legible suma (ushay > pdf/docx > xlsx/txt).
fn puntaje_relevancia(doc: &crate::soce::DocumentoSorce) -> i64 {
    let nombre = doc.nombre.to_lowercase();
    let categoria = doc.categoria.as_deref().unwrap_or("").to_lowercase();
    let texto = format!("{nombre} {categoria}");
    let mut puntos: i64 = 0;
    for (clave, valor) in [
        ("pliego", 100),
        ("ushay", 90),
        ("tdr", 80),
        ("termino", 70),
        ("término", 70),
        ("estudio", 60),
        ("anexo", 40),
    ] {
        if texto.contains(clave) {
            puntos += valor;
        }
    }
    let ext = if nombre.contains('.') {
        nombre.rsplit('.').next().unwrap_or("")
    } else {
        ""
    };
    puntos += match ext {
        "ushay" => 50,
        "pdf" | "docx" => 30,
        "xlsx" | "txt" => 10,
        _ => 0,
    };
    puntos
}

/// Analiza el pliego COMPLETO de un proceso: descarga sus documentos
/// anexos públicos del SOCE (`soce_base`), extrae su texto y lo analiza
/// contra el registro oficial y la base legal local, sin persistir el
/// resultado (no es un documento del índice de análisis). Producción:
/// Ollama en loopback vía [`analizar_pliego_en`].
pub async fn analizar_pliego(
    app_data: &Path,
    codigo: &str,
    modelo: Option<&str>,
    sercop: &SercopClient,
    soce_base: &str,
    ia_remota: Option<&IaRemotaConfig>,
) -> Result<AnalisisIA, CommandError> {
    analizar_pliego_en(
        app_data,
        codigo,
        modelo,
        sercop,
        soce_base,
        OLLAMA_BASE,
        ia_remota,
    )
    .await
}

/// Selección de anexos para el cotejo (hasta 6): primero el mejor doc
/// (por prioridad actual) de cada tipo presente entre Pliego, Informe
/// de Necesidad, Estudio de Mercado, Especificaciones Técnicas y
/// Términos de Referencia; luego se rellena por prioridad hasta 6
/// (dedupe por URL). Sin ningún Pliego, comportamiento previo (primeros
/// 6 por prioridad).
fn seleccionar_cotejo<'a>(
    ordenados: &'a [crate::soce::DocumentoSorce],
) -> Vec<&'a crate::soce::DocumentoSorce> {
    const TIPOS: [&str; 5] = [
        "Pliego",
        "Informe de Necesidad",
        "Estudio de Mercado",
        "Especificaciones Técnicas",
        "Términos de Referencia",
    ];
    let hay_pliego = ordenados
        .iter()
        .any(|d| clasificar_tipo_documento(&d.nombre, d.categoria.as_deref()) == "Pliego");
    if !hay_pliego {
        return ordenados.iter().take(6).collect();
    }
    let mut elegidos: Vec<&crate::soce::DocumentoSorce> = Vec::new();
    let mut vistos: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for tipo in TIPOS {
        if let Some(d) = ordenados.iter().find(|d| {
            clasificar_tipo_documento(&d.nombre, d.categoria.as_deref()) == tipo
                && !vistos.contains(d.url.as_str())
        }) {
            vistos.insert(d.url.as_str());
            elegidos.push(d);
        }
    }
    for d in ordenados {
        if elegidos.len() >= 6 {
            break;
        }
        if !vistos.contains(d.url.as_str()) {
            vistos.insert(d.url.as_str());
            elegidos.push(d);
        }
    }
    elegidos
}

/// Como [`analizar_pliego`] pero con bases configurables (tests con mock).
/// Selecciona hasta 6 anexos por relevancia (pliego/TDR primero), descarga
/// cada uno saltando los que fallen, extrae su texto (20000 caracteres por
/// documento, 60000 en total) y analiza el conjunto con el núcleo
/// compartido [`analizar_texto`]. Sin texto legible ⇒ `SIN_TEXTO`.
pub(crate) async fn analizar_pliego_en(
    app_data: &Path,
    codigo: &str,
    modelo: Option<&str>,
    sercop: &SercopClient,
    soce_base: &str,
    ollama_base: &str,
    ia_remota: Option<&IaRemotaConfig>,
) -> Result<AnalisisIA, CommandError> {
    let docs = crate::soce::documentos_soce_en(soce_base, codigo).await?;
    let mut ordenados = docs;
    // Orden estable descendente: en empate se conserva el orden del SOCE.
    ordenados.sort_by(|a, b| puntaje_relevancia(b).cmp(&puntaje_relevancia(a)));

    let seleccion = seleccionar_cotejo(&ordenados);
    let mut partes: Vec<String> = Vec::new();
    let mut ilegibles: Vec<String> = Vec::new();
    for doc in seleccion {
        let ext = if doc.nombre.contains('.') {
            doc.nombre
                .rsplit('.')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
        } else {
            String::new()
        };
        // Se descarga SIEMPRE: el SERCOP entrega nombres numéricos sin
        // extensión y el tipo real se detecta por la firma de los bytes.
        let bytes = match crate::soce::descargar_en(soce_base, &doc.url).await {
            Ok(b) => b,
            Err(_) => {
                ilegibles.push(format!("{} (no se pudo descargar)", doc.nombre));
                continue;
            }
        };
        let texto = match texto_de_anexo(app_data, &bytes, &ext) {
            Ok(t) => t,
            Err(motivo) => {
                ilegibles.push(format!("{} ({})", doc.nombre, motivo));
                continue;
            }
        };
        let categoria = doc
            .categoria
            .as_deref()
            .filter(|c| !c.trim().is_empty())
            .unwrap_or("SOCE");
        let tipo = clasificar_tipo_documento(&doc.nombre, Some(categoria));
        partes.push(format!(
            "=== [{tipo}] {} ({}) ===\n{}",
            doc.nombre,
            categoria,
            truncar_en(texto.trim(), 20_000)
        ));
    }
    let bundle = truncar_en(&partes.join("\n\n"), 60_000);
    // Con muy poco texto no se analiza: los hallazgos de ausencia serían
    // falsos (el pliego puede estar en un anexo ilegible).
    if bundle.trim().chars().count() < MIN_TEXTO_PLIEGO {
        return Err(err(
            "SIN_TEXTO",
            "No se encontró texto legible en los documentos del proceso.",
        ));
    }

    // Contexto oficial (best-effort, como en el análisis de un documento).
    let contexto = contexto_del_proceso(Some(sercop), Some(codigo)).await;
    let corpus = cargar_corpus_legal(app_data);
    let pasajes = pasajes_ampliados(&bundle, &corpus);
    let mut resultado = analizar_texto(
        &bundle,
        pasajes,
        modelo.map(|m| m.to_string()),
        ollama_base,
        contexto,
        ia_remota,
    )
    .await?;
    // Cobertura incompleta declarada: lo ilegible no se cuenta como ausente.
    if !ilegibles.is_empty() {
        resultado.hallazgos.push(Hallazgo {
            severidad: "medio".to_string(),
            titulo: format!(
                "{} documentos del proceso no legibles",
                ilegibles.len()
            ),
            detalle: format!(
                "No se pudo extraer texto de: {}. El análisis NO cubre su contenido: revísalos a mano antes de concluir que algo falta.",
                truncar_en(&ilegibles.join("; "), 500)
            ),
            evidencia: None,
            referencia: None,
            base_legal: None,
            correccion: Some(
                "Abrir esos documentos (p. ej. un PDF escaneado necesita OCR) y revisar su contenido."
                    .to_string(),
            ),
        });
        resultado.veredicto = veredicto_desde_hallazgos(&resultado.hallazgos);
    }
    Ok(resultado)
}

/// Texto de un anexo del SOCE a partir de sus bytes: si es un comprimido
/// (RAR/ZIP/USHAY) se desempaqueta y se extrae el texto de cada entrada
/// soportada; si es un documento, se extrae directamente. `Err` con el
/// motivo legible cuando no aporta texto (nunca se afirma una ausencia
/// por un documento que no se pudo leer).
fn texto_de_anexo(
    app_data: &Path,
    bytes: &[u8],
    ext_nombre: &str,
) -> Result<String, String> {
    // 1) Extensión del nombre soportada (ushay, docx, pdf…): manda el
    //    extractor de documentos (el del USHAY entiende manifiesto y
    //    proceso.xml). 2) Si no hay texto o el nombre no dice nada
    //    (numérico del SERCOP), se decide por la firma de los bytes y un
    //    comprimido se desempaqueta entrada por entrada.
    let ext_nombre_soportada =
        matches!(ext_nombre, "pdf" | "docx" | "xlsx" | "xls" | "doc" | "txt" | "ushay");
    if ext_nombre_soportada {
        if let Ok(t) = extraer_texto_bytes_seguro(bytes, ext_nombre) {
            if !t.trim().is_empty() {
                return Ok(t);
            }
        }
    }
    let ext_detectada = crate::explorador::extension_detectada(bytes);
    let es_comprimido =
        crate::explorador::es_rar(bytes) || matches!(ext_detectada, Some("zip"));
    if !es_comprimido {
        let ext = ext_detectada.unwrap_or(ext_nombre);
        if ext.is_empty() {
            return Err("tipo desconocido".to_string());
        }
        return match extraer_texto_bytes_seguro(bytes, ext) {
            Ok(t) if !t.trim().is_empty() => Ok(t),
            Ok(_) => Err(format!("sin texto extraíble ({ext})")),
            Err(_) => Err(format!("no se pudo leer ({ext})")),
        };
    }
    let entradas = crate::explorador::listar_entradas(app_data, bytes)
        .map_err(|_| "comprimido ilegible".to_string())?;
    let mut textos: Vec<String> = Vec::new();
    for entrada in entradas.iter().take(MAX_ENTRADAS_ANEXO) {
        let ext = entrada
            .nombre
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let Ok(datos) = crate::explorador::extraer_entrada(app_data, bytes, &entrada.nombre)
        else {
            continue;
        };
        let texto = match ext.as_str() {
            "pdf" | "docx" | "xlsx" | "xls" | "doc" | "txt" | "xml" | "json" => {
                extraer_texto_bytes_seguro(&datos, &ext).unwrap_or_default()
            }
            _ if parece_texto(&datos) => String::from_utf8_lossy(&datos).into_owned(),
            _ => String::new(),
        };
        if !texto.trim().is_empty() {
            textos.push(format!(
                "-- {} --\n{}",
                entrada.nombre,
                truncar_en(texto.trim(), 15_000)
            ));
        }
    }
    if textos.is_empty() {
        return Err("comprimido sin documentos de texto".to_string());
    }
    Ok(textos.join("\n\n"))
}

/// Analiza UN documento remoto del portal SOCE (el que se está
/// previsualizando): valida la URL, lo descarga, extrae su texto y lo
/// analiza con el núcleo compartido contra el registro del proceso
/// (`codigo`) y la base legal local. Sin persistir (no es documento del
/// índice local). Producción: Ollama en loopback vía
/// [`analizar_documento_remoto_en`].
pub async fn analizar_documento_remoto(
    app_data: &Path,
    url: &str,
    nombre: &str,
    codigo: Option<&str>,
    modelo: Option<&str>,
    sercop: &SercopClient,
    ia_remota: Option<&IaRemotaConfig>,
) -> Result<AnalisisIA, CommandError> {
    analizar_documento_remoto_en(
        app_data,
        url,
        nombre,
        codigo,
        modelo,
        sercop,
        crate::soce::HOST_BASE_PROD,
        OLLAMA_BASE,
        ia_remota,
    )
    .await
}

/// Como [`analizar_documento_remoto`] pero con bases configurables
/// (tests). La extensión sale del nombre (`.ushay`/`.docx`/`.pdf`/…);
/// sin texto legible ⇒ `SIN_TEXTO` genérico.
pub(crate) async fn analizar_documento_remoto_en(
    app_data: &Path,
    url: &str,
    nombre: &str,
    codigo: Option<&str>,
    modelo: Option<&str>,
    sercop: &SercopClient,
    soce_base: &str,
    ollama_base: &str,
    ia_remota: Option<&IaRemotaConfig>,
) -> Result<AnalisisIA, CommandError> {
    // descargar_en valida sesión/host efectivos; en producción la URL
    // debe ser https del SOCE (mismo criterio que la vista previa).
    let es_base_prod = soce_base == crate::soce::HOST_BASE_PROD;
    if es_base_prod && !crate::soce::url_soce_permitida_pub(url) {
        return Err(err("INVALID_FILE_TYPE", "URL no permitida."));
    }
    let bytes = crate::soce::descargar_en(soce_base, url).await?;
    let ext = extension_de_nombre(nombre);
    let texto = extraer_texto_bytes_seguro(&bytes, &ext)?;
    if texto.trim().chars().count() < MIN_TEXTO_CHARS {
        return Err(error_sin_texto());
    }
    let contexto = contexto_del_proceso(Some(sercop), codigo).await;
    let corpus = cargar_corpus_legal(app_data);
    let pasajes = pasajes_ampliados(&texto, &corpus);
    analizar_texto(
        &texto,
        pasajes,
        modelo.map(|m| m.to_string()),
        ollama_base,
        contexto,
        ia_remota,
    )
    .await
}

/// Un documento local a cotejar (ruta en disco + tipo elegido por el
/// usuario; tipo fuera del conjunto conocido ⇒ "Otro").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentoCotejo {
    pub ruta: String,
    pub tipo: String,
}

/// Coteja documentos locales (pliego + referencias) sin persistir: lee
/// cada archivo (tope [`MAX_BYTES`] por doc; el que no se pueda leer,
/// exceda el tope o no extraiga texto se salta), arma el bundle con
/// encabezados `=== [Tipo] nombre ===` (30000 chars/doc, 120000 total)
/// y lo analiza con el núcleo compartido SIN contexto de proceso.
/// Si ningún documento aporta texto ⇒ `SIN_TEXTO`.
pub async fn cotejar_documentos(
    app_data: &Path,
    documentos: &[DocumentoCotejo],
    modelo: Option<&str>,
    ia_remota: Option<&IaRemotaConfig>,
) -> Result<AnalisisIA, CommandError> {
    cotejar_en(app_data, documentos, modelo, OLLAMA_BASE, ia_remota).await
}

/// Como [`cotejar_documentos`] pero con base Ollama configurable (tests).
pub(crate) async fn cotejar_en(
    app_data: &Path,
    documentos: &[DocumentoCotejo],
    modelo: Option<&str>,
    ollama_base: &str,
    ia_remota: Option<&IaRemotaConfig>,
) -> Result<AnalisisIA, CommandError> {
    const TIPOS_PERMITIDOS: [&str; 9] = [
        "Pliego",
        "Informe de Necesidad",
        "Estudio de Mercado",
        "Especificaciones Técnicas",
        "Términos de Referencia",
        "PAC",
        "Garantía",
        "Oferta",
        "Otro",
    ];
    let mut partes: Vec<String> = Vec::new();
    for doc in documentos {
        let tipo = if TIPOS_PERMITIDOS.contains(&doc.tipo.as_str()) {
            doc.tipo.as_str()
        } else {
            "Otro"
        };
        let ruta = Path::new(&doc.ruta);
        let Ok(meta) = fs::metadata(ruta) else {
            continue;
        };
        if meta.len() > MAX_BYTES {
            continue;
        }
        let Ok(bytes) = fs::read(ruta) else {
            continue;
        };
        let nombre = ruta
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| doc.ruta.clone());
        let ext = extension_de_nombre(&nombre);
        let texto = match extraer_texto_bytes_seguro(&bytes, &ext) {
            Ok(t) => t,
            Err(_) => continue,
        };
        if texto.trim().is_empty() {
            continue;
        }
        partes.push(format!(
            "=== [{tipo}] {nombre} ===\n{}",
            truncar_en(texto.trim(), 30_000)
        ));
    }
    let bundle = truncar_en(&partes.join("\n\n"), 120_000);
    if bundle.trim().chars().count() < MIN_TEXTO_CHARS {
        return Err(error_sin_texto());
    }
    let corpus = cargar_corpus_legal(app_data);
    let pasajes = pasajes_ampliados(&bundle, &corpus);
    analizar_texto(
        &bundle,
        pasajes,
        modelo.map(|m| m.to_string()),
        ollama_base,
        None,
        ia_remota,
    )
    .await
}

/// Extensión en minúsculas y sin punto desde un nombre de archivo
/// (`"pliego.USHAY"` → `"ushay"`); `""` si no trae.
fn extension_de_nombre(nombre: &str) -> String {
    match nombre.rsplit('.').next() {
        Some(ext) if nombre.contains('.') => ext.trim().to_ascii_lowercase(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const TEXTO_LARGO: &str = "Pliego de contratación para la adquisición de insumos médicos. El presupuesto referencial es de USD 50000 dólares. La garantía de fiel cumplimiento equivale al diez por ciento del monto. El plazo de entrega es de treinta días calendario desde la firma del contrato. La multa por incumplimiento asciende al uno por ciento diario. El pago se realizará contra entrega total a satisfacción. Está prohibido ceder el contrato sin autorización escrita de la entidad.";

    fn dir_temporal() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn umbral_garantia_fiel_es_5pct_plano_losncp_art85() {
        // Art. 85 LOSNCP: 5% plano del valor del contrato, sin tramos.
        assert_eq!(umbral_garantia_fiel(500.0), 0.05);
        assert_eq!(umbral_garantia_fiel(1_000.0), 0.05);
        assert_eq!(umbral_garantia_fiel(10_000.0), 0.05);
        assert_eq!(umbral_garantia_fiel(50_000.0), 0.05);
        assert_eq!(umbral_garantia_fiel(1_000_000.0), 0.05);
    }

    #[test]
    fn garantia_por_monto_sin_mencion_es_grave() {
        let h = hallazgo_garantia_fiel_por_monto("Pliego sin cláusulas de garantía.", Some(10_000.0))
            .expect("hallazgo de garantía");
        assert_eq!(h.severidad, "grave");
        assert!(h.titulo.contains("Garantía de fiel cumplimiento"));
        assert!(h.detalle.contains("5%"), "{}", h.detalle);
        assert!(
            h.base_legal.as_deref().unwrap_or("").contains("Art. 85"),
            "{h:?}"
        );
    }

    #[test]
    fn garantia_por_monto_con_porcentaje_no_marca_grave() {
        let h = hallazgo_garantia_fiel_por_monto(
            "La garantía de fiel cumplimiento será del 5% del monto adjudicado.",
            Some(10_000.0),
        );
        assert!(h.is_none(), "{h:?}");
    }

    #[test]
    fn garantia_por_monto_porcentaje_insuficiente_es_medio() {
        let h = hallazgo_garantia_fiel_por_monto(
            "La garantía de fiel cumplimiento será del 2% del monto adjudicado.",
            Some(10_000.0),
        )
        .expect("hallazgo de garantía insuficiente");
        assert_eq!(h.severidad, "medio");
        assert!(h.titulo.contains("insuficiente"), "{}", h.titulo);
    }

    #[test]
    fn garantia_por_monto_superior_al_5pct_es_leve() {
        // >5% solo procede en EPC (hasta 20%) o por oferta baja (Art. 85):
        // observación leve, no «mayor a la legal».
        let h = hallazgo_garantia_fiel_por_monto(
            "La garantía de fiel cumplimiento será del 10% del monto adjudicado.",
            Some(10_000.0),
        )
        .expect("hallazgo de garantía superior");
        assert_eq!(h.severidad, "leve");
        assert!(h.titulo.contains("superior al 5%"), "{}", h.titulo);
    }

    #[test]
    fn garantia_por_monto_sin_monto_no_hay_hallazgo() {
        assert!(hallazgo_garantia_fiel_por_monto("Texto cualquiera.", None).is_none());
    }

    #[test]
    fn monto_referencial_texto_parsea_formatos() {
        assert_eq!(
            monto_referencial_texto("Presupuesto: $1.200,50"),
            Some(1200.5)
        );
        assert_eq!(
            monto_referencial_texto("El valor es USD 50000"),
            Some(50000.0)
        );
        assert_eq!(monto_referencial_texto("sin montos"), None);
    }

    /// DOCX mínimo válido (un `word/document.xml`) en memoria.
    fn docx_bytes(parrafos_docx: &[&str]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opciones = zip::write::SimpleFileOptions::default();
        zip.start_file("word/document.xml", opciones).unwrap();
        let mut xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><w:document xmlns:w=\"urn:x\">\
             <w:body>",
        );
        for p in parrafos_docx {
            xml.push_str(&format!("<w:p><w:r><w:t>{p}</w:t></w:r></w:p>"));
        }
        xml.push_str("</w:body></w:document>");
        zip.write_all(xml.as_bytes()).unwrap();
        zip.finish().unwrap().into_inner()
    }

    /// Crea un DOCX mínimo válido (un `word/document.xml`) en `ruta`.
    fn crear_docx(ruta: &Path, parrafos_docx: &[&str]) {
        fs::write(ruta, docx_bytes(parrafos_docx)).unwrap();
    }

    /// PDF mínimo uncomprimido con una línea de texto y xref correcto.
    fn pdf_minimo(texto: &str) -> Vec<u8> {
        let escapado = texto
            .replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)");
        let flujo = format!("BT /F1 24 Tf 100 700 Td ({escapado}) Tj ET");
        let objetos: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
            format!("<< /Length {} >>\nstream\n{}\nendstream", flujo.len(), flujo),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        ];
        let mut salida = String::from("%PDF-1.4\n");
        let mut offsets: Vec<usize> = Vec::new();
        for (i, cuerpo) in objetos.iter().enumerate() {
            offsets.push(salida.len());
            salida.push_str(&format!("{} 0 obj\n{}\nendobj\n", i + 1, cuerpo));
        }
        let xref_pos = salida.len();
        salida.push_str(&format!("xref\n0 {}\n", objetos.len() + 1));
        salida.push_str("0000000000 65535 f \n");
        for off in &offsets {
            salida.push_str(&format!("{:010} 00000 n \n", off));
        }
        salida.push_str(&format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            objetos.len() + 1,
            xref_pos
        ));
        salida.into_bytes()
    }

    #[test]
    fn extraer_txt_y_docx() {
        let dir = dir_temporal();
        let txt = dir.path().join("t.txt");
        fs::write(&txt, "texto plano de prueba").unwrap();
        assert_eq!(extraer_texto(&txt, "txt").unwrap(), "texto plano de prueba");

        let docx = dir.path().join("t.docx");
        crear_docx(
            &docx,
            &["Primera linea del pliego", "Segunda linea del pliego"],
        );
        let texto = extraer_texto(&docx, "docx").unwrap();
        assert!(texto.contains("Primera linea del pliego"), "{texto}");
        assert!(texto.contains("Segunda linea del pliego"), "{texto}");
        assert!(
            texto.contains('\n'),
            "párrafos separados por salto: {texto:?}"
        );
    }

    #[test]
    fn extraer_pdf_minimo_contiene_texto() {
        let dir = dir_temporal();
        let pdf = dir.path().join("t.pdf");
        fs::write(&pdf, pdf_minimo("Hola mundo pliegos")).unwrap();
        let texto = extraer_texto(&pdf, "pdf").unwrap();
        assert!(
            texto.contains("Hola mundo"),
            "el PDF mínimo debe extraerse: {texto:?}"
        );
    }

    #[test]
    fn extraer_pdf_basura_es_error() {
        let dir = dir_temporal();
        let pdf = dir.path().join("basura.pdf");
        fs::write(&pdf, b"esto no es un pdf en absoluto").unwrap();
        let err = extraer_texto(&pdf, "pdf").unwrap_err();
        assert_eq!(err.codigo, "INVALID_FILE");
    }

    #[test]
    fn celdas_a_texto_une_no_vacias() {
        let celdas = vec![
            calamine::Data::String("Presupuesto".to_string()),
            calamine::Data::Float(50000.0),
            calamine::Data::Empty,
            calamine::Data::String(" USD ".to_string()),
        ];
        let linea = celdas_a_texto(&celdas);
        assert!(linea.contains("Presupuesto"), "{linea}");
        assert!(linea.contains("50000"), "{linea}");
        assert!(linea.contains("USD"), "{linea}");
        assert_eq!(linea.matches(" | ").count(), 2, "{linea}");
    }

    /// XLSX mínimo válido (workbook + una hoja con shared strings).
    fn crear_xlsx(ruta: &Path) {
        let archivo = fs::File::create(ruta).unwrap();
        let mut zip = zip::ZipWriter::new(archivo);
        let opciones = zip::write::SimpleFileOptions::default();
        let entradas: [(&str, &str); 6] = [
            (
                "[Content_Types].xml",
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/><Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml\"/></Types>",
            ),
            (
                "_rels/.rels",
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>",
            ),
            (
                "xl/workbook.xml",
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"Presupuesto\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
            ),
            (
                "xl/_rels/workbook.xml.rels",
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>",
            ),
            (
                "xl/sharedStrings.xml",
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" count=\"2\" uniqueCount=\"2\"><si><t>Presupuesto referencial</t></si><si><t>USD 50000</t></si></sst>",
            ),
            (
                "xl/worksheets/sheet1.xml",
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData><row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"B1\" t=\"s\"><v>1</v></c></row></sheetData></worksheet>",
            ),
        ];
        for (nombre, contenido) in entradas {
            zip.start_file(nombre, opciones).unwrap();
            zip.write_all(contenido.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn extraer_xlsx_minimo_contiene_celdas() {
        let dir = dir_temporal();
        let xlsx = dir.path().join("t.xlsx");
        crear_xlsx(&xlsx);
        let texto = extraer_texto(&xlsx, "xlsx").unwrap();
        assert!(texto.contains("Hoja: Presupuesto"), "{texto}");
        assert!(texto.contains("Presupuesto referencial"), "{texto}");
        assert!(texto.contains("USD 50000"), "{texto}");
    }

    #[test]
    fn agregar_txt_y_docx_crea_manifiesto_y_texto() {
        let dir = dir_temporal();
        let app_data = dir.path().join("app");
        let origen_txt = dir.path().join("pliego.txt");
        fs::write(&origen_txt, TEXTO_LARGO).unwrap();
        let origen_docx = dir.path().join("tdr.docx");
        crear_docx(&origen_docx, &[TEXTO_LARGO]);

        let agregados = agregar_documentos(
            &app_data,
            &[origen_txt, origen_docx],
            DestinoAnalisis::Analisis,
        )
        .unwrap();
        assert_eq!(agregados.len(), 2);

        let listados = listar(&app_data, DestinoAnalisis::Analisis);
        assert_eq!(listados.len(), 2);
        for entrada in &listados {
            assert!(
                entrada.ruta_relativa.starts_with("analisis/"),
                "{}",
                entrada.ruta_relativa
            );
            assert!(entrada.texto_chars >= MIN_TEXTO_CHARS);
            assert!(!entrada.tiene_analisis);
            let dir_doc = app_data.join("analisis").join(&entrada.id);
            assert!(dir_doc.join("texto.txt").exists());
            let texto = fs::read_to_string(dir_doc.join("texto.txt")).unwrap();
            assert!(texto.contains("presupuesto referencial"), "{texto}");
        }
        // El original copiado existe con la extensión esperada.
        assert!(
            listados
                .iter()
                .any(|e| e.ruta_relativa.ends_with("original.txt"))
        );
        assert!(
            listados
                .iter()
                .any(|e| e.ruta_relativa.ends_with("original.docx"))
        );
    }

    #[test]
    fn agregar_rechaza_exe_sin_crear_carpeta() {
        let dir = dir_temporal();
        let app_data = dir.path().join("app");
        let origen = dir.path().join("malo.exe");
        fs::write(&origen, TEXTO_LARGO).unwrap();
        let err = agregar_documentos(&app_data, &[origen], DestinoAnalisis::Analisis).unwrap_err();
        assert_eq!(err.codigo, "INVALID_FILE_TYPE");
        assert!(listar(&app_data, DestinoAnalisis::Analisis).is_empty());
        let base = app_data.join("analisis");
        if base.exists() {
            assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
        }
    }

    #[test]
    fn agregar_rechaza_grande() {
        let dir = dir_temporal();
        let app_data = dir.path().join("app");
        let origen = dir.path().join("grande.txt");
        let f = fs::File::create(&origen).unwrap();
        f.set_len(MAX_BYTES + 1).unwrap();
        drop(f);
        let err = agregar_documentos(&app_data, &[origen], DestinoAnalisis::Analisis).unwrap_err();
        assert_eq!(err.codigo, "TOO_LARGE_FILE");
        assert!(listar(&app_data, DestinoAnalisis::Analisis).is_empty());
    }

    #[test]
    fn agregar_sin_texto_legible_no_deja_huerfanos() {
        let dir = dir_temporal();
        let app_data = dir.path().join("app");
        let origen = dir.path().join("corto.txt");
        fs::write(&origen, "  corto ").unwrap();
        let err = agregar_documentos(&app_data, &[origen], DestinoAnalisis::Analisis).unwrap_err();
        assert_eq!(err.codigo, "SIN_TEXTO");
        assert!(listar(&app_data, DestinoAnalisis::Analisis).is_empty());
        let base = app_data.join("analisis");
        if base.exists() {
            assert_eq!(
                fs::read_dir(&base).unwrap().count(),
                0,
                "sin carpetas huérfanas"
            );
        }
    }

    #[test]
    fn pasajes_relevantes_elige_el_relevante() {
        let doc = "La garantía de fiel cumplimiento equivale al diez por ciento del monto \
                   y la multa por incumplimiento genera sanción económica diaria.";
        let irrelevante = "Las vacaciones anuales del personal administrativo se regulan \
                           en el reglamento interno de recursos humanos de la entidad.";
        let relevante = "La garantía de fiel cumplimiento cubre el monto del contrato \
                         y su incumplimiento genera multa y sanción diaria.";
        let corpus = vec![
            ("Reglamento interno".to_string(), irrelevante.to_string()),
            ("Ley de contratación".to_string(), relevante.to_string()),
        ];
        let pasajes = pasajes_relevantes(doc, &corpus, 6, 6000);
        assert_eq!(pasajes.len(), 1, "{pasajes:?}");
        assert!(
            pasajes[0].starts_with("[P1] (Ley de contratación)"),
            "{}",
            pasajes[0]
        );
        assert!(pasajes[0].contains("garantía"), "{}", pasajes[0]);
    }

    #[test]
    fn pasajes_ampliados_agrega_temas_y_respeta_base() {
        let doc =
            "El objeto es la contratación del servicio de limpieza institucional de oficinas.";
        let garantia = "La garantía de fiel cumplimiento garantiza la seriedad de la oferta \
                        y el cumplimiento de las obligaciones del contratista adjudicado.";
        let corpus = vec![("Norma de garantías".to_string(), garantia.to_string())];
        let ampl = pasajes_ampliados(doc, &corpus);
        assert!(
            ampl.iter()
                .any(|p| p.contains("garantía de fiel cumplimiento")),
            "{ampl:?}"
        );
        // Sin corpus ni temas: igual a la base.
        let vacio: Vec<(String, String)> = Vec::new();
        assert_eq!(
            pasajes_ampliados(doc, &vacio),
            pasajes_relevantes(doc, &vacio, 6, 6000)
        );
    }

    #[test]
    fn legibles_rechaza_hex_y_scraps_cortos() {
        let texto = "El codigo 3af2000fd065e2d7e14275a4e247a09e MA== MQ== fue \
                     registrado en el sistema. \
                     La garantía de fiel cumplimiento será del diez por ciento.";
        let leg = oraciones_legibles(texto);
        assert_eq!(leg.len(), 1, "{leg:?}");
        assert!(leg[0].contains("garantía"), "{leg:?}");
    }

    #[test]
    fn decodificar_tokens_cortos_con_relleno() {
        let t = decodificar_tokens_base64("valores MA== MQ== MDM= fin");
        assert!(t.contains(" 0 "), "{t}");
        assert!(t.contains(" 1 "), "{t}");
        assert!(t.contains("03 fin"), "{t}");
        assert!(!t.contains("MA=="), "{t}");
    }

    #[test]
    fn resumen_basico_sin_scraps_ni_glifos() {
        let texto = "=== x.ushay (Archivo Pliego USHAY) ===\n== proceso.xml ==\n\
                     1.16.0 3af2000fd065e2d7e14275a4e247a09e MA== MQ== 0360007590001 \
                     DIRECCIÓN PROVINCIAL DE COMPRAS\n\n== anexo.docx ==\n\
                     \u{F0D8} La garantía de fiel cumplimiento será equivalente al diez \
                     por ciento (10%) del monto total del contrato. \
                     El plazo de ejecución es de treinta días.";
        let a = resumen_basico(texto);
        assert!(
            !a.resumen.contains("3af2000fd065e2d7e14275a4e247a09e"),
            "{}",
            a.resumen
        );
        assert!(!a.resumen.contains("=="), "{}", a.resumen);
        assert!(
            !a.resumen
                .chars()
                .any(|c| ('\u{E000}'..='\u{F8FF}').contains(&c)),
            "{}",
            a.resumen
        );
        assert!(
            a.resumen.to_lowercase().contains("garantía"),
            "{}",
            a.resumen
        );
        assert!(
            a.puntos_clave.iter().any(|p| p.contains("garantía")),
            "{:?}",
            a.puntos_clave
        );
    }

    #[test]
    fn referencia_centrada_y_por_nombre_de_archivo() {
        let relleno =
            "Antecedente general aplicable a todos los procedimientos de contratación pública. "
                .repeat(6);
        let mono = format!(
            "[P1] (CÓDIGO ORGÁNICO MONETARIO Y FINANCIERO) {relleno}\
             La Junta Bancaria continuará regulando la garantía exigida a las entidades. Fin."
        );
        let rg = format!(
            "[P2] (REGLAMENTO GENERAL A LA LOSNCP) {relleno}\
             En el procedimiento de contratación, la garantía de fiel cumplimiento \
             cubre el monto adjudicado. Fin."
        );
        let pasajes = vec![mono, rg];
        let hs = hallazgos_basicos("Un pliego breve sin las menciones buscadas.", &pasajes, &[], None);
        let g = hs
            .iter()
            .find(|h| h.titulo.starts_with("Garantía"))
            .expect("hallazgo de garantía");
        let referencia = g.referencia.as_deref().unwrap_or("");
        assert!(
            referencia.to_lowercase().contains("garantía"),
            "{referencia}"
        );
        assert!(
            referencia.contains("procedimiento de contratación"),
            "{referencia}"
        );
        assert!(!referencia.starts_with("[P"), "{referencia}");
        assert!(referencia.chars().count() <= 240, "{referencia}");
    }

    #[test]
    fn aspectos_basicos_positivos() {
        let texto = "La garantía de fiel cumplimiento será del 10% del monto total. \
                     El plazo de ejecución es de 90 días. \
                     La forma de pago es contra entrega total. \
                     Se impondrán multas por atraso en la entrega. \
                     El presupuesto referencial es de USD 5000. \
                     La vigencia de la oferta será de 90 días. \
                     Los criterios de evaluación incluyen el precio. \
                     El cronograma está publicado en el portal. \
                     Se entregará un anticipo con garantía de anticipo equivalente.";
        let req = vec!["a".to_string(), "b".to_string()];
        let asp = aspectos_basicos(texto, &req);
        assert!(
            asp.iter()
                .any(|a| a.contains("Garantía de fiel cumplimiento") && a.contains("10%")),
            "{asp:?}"
        );
        assert!(
            asp.iter().any(|a| a == "Plazo de ejecución: mencionado"),
            "{asp:?}"
        );
        assert!(
            asp.iter()
                .any(|a| a.contains("Requisitos mínimos: identificados (2 fragmentos)")),
            "{asp:?}"
        );
        assert!(
            asp.iter()
                .any(|a| a.contains("Anticipo: con garantía de anticipo mencionada")),
            "{asp:?}"
        );
        assert!(asp.len() <= 10, "{asp:?}");
    }

    #[test]
    fn clasificar_tipo_documento_tabla() {
        assert_eq!(
            clasificar_tipo_documento("contratacion_pli_subinv.ushay", None),
            "Pliego"
        );
        assert_eq!(
            clasificar_tipo_documento("ESTUDIO DE MERCADO LAVADORA.pdf", None),
            "Estudio de Mercado"
        );
        assert_eq!(
            clasificar_tipo_documento("TDR SERVICIO LIMPIEZA.docx", None),
            "Términos de Referencia"
        );
        assert_eq!(
            clasificar_tipo_documento("ESPECIFICACIONES TECNICAS.pdf", None),
            "Especificaciones Técnicas"
        );
        assert_eq!(
            clasificar_tipo_documento("INFORME DE NECESIDAD 001.pdf", None),
            "Informe de Necesidad"
        );
        assert_eq!(clasificar_tipo_documento("ANEXO 1.pdf", None), "Otro");
        // Categoría SOCE también manda (nombre genérico).
        assert_eq!(
            clasificar_tipo_documento("doc1.pdf", Some("Estudio de Mercado")),
            "Estudio de Mercado"
        );
        assert_eq!(
            clasificar_tipo_documento("CERTIFICACION PRESUPUESTARIA 2026.pdf", None),
            "Certificación Presupuestaria"
        );
        assert_eq!(
            clasificar_tipo_documento("PLAN ANUAL DE CONTRATACION.pdf", None),
            "PAC"
        );
        assert_eq!(
            clasificar_tipo_documento("certificacion_pac.pdf", None),
            "PAC"
        );
        assert_eq!(
            clasificar_tipo_documento("RESOLUCION DE INICIO.pdf", None),
            "Resolución"
        );
    }

    #[test]
    fn secciones_del_texto_parsea_bundle() {
        let texto = "=== [Pliego] pliego.ushay (SOCE) ===\nCuerpo del pliego.\n\
                     === [Términos de Referencia] tdr.docx (SOCE) ===\nCuerpo TDR.";
        let secciones = secciones_del_texto(texto);
        assert_eq!(secciones.len(), 2, "{secciones:?}");
        assert_eq!(secciones[0].0, "Pliego");
        assert!(secciones[0].1.contains("Cuerpo del pliego."));
        assert_eq!(secciones[1].0, "Términos de Referencia");
        // Sin encabezados: una sola sección Otro con todo el texto.
        let plano = secciones_del_texto("texto plano sin encabezados");
        assert_eq!(
            plano,
            vec![(
                "Otro".to_string(),
                "texto plano sin encabezados".to_string()
            )]
        );
    }

    const BUNDLE_COTEJO: &str = "=== [Pliego] pliego.ushay (SOCE) ===\n\
        El presupuesto referencial es de $100000. \
        El plazo de ejecución es de 30 días. \
        Objeto: adquisición de insumos médicos.\n\
        === [Estudio de Mercado] estudio.pdf (SOCE) ===\n\
        El presupuesto estimado es de $120000. \
        El plazo de entrega es de 30 días.\n\
        === [Informe de Necesidad] informe.pdf (SOCE) ===\n\
        El presupuesto referencial es de $100000.";

    const BUNDLE_MATRIZ: &str = "=== [Pliego] pliego.ushay (SOCE) ===\n\
        Objeto: adquisición de lavandería industrial e insumos hospitalarios. \
        El CPC referencial es 381221115. \
        El presupuesto referencial es de $100000. \
        El plazo de ejecución es de 30 días. \
        La forma de pago es contra entrega total.\n\
        === [Estudio de Mercado] estudio.pdf (SOCE) ===\n\
        Objeto: adquisición de mobiliario de oficina y estaciones de trabajo. \
        El CPC referencial es 999999999. \
        El presupuesto estimado es de $120000. \
        El plazo de entrega es de 30 días. \
        Se prevé anticipo del 40% al contratista.\n\
        === [Informe de Necesidad] informe.pdf (SOCE) ===\n\
        El CPC referencial es 381221115. \
        El presupuesto referencial es de $100000.";

    #[test]
    fn contraste_matriz_multicampo() {
        let lineas = contraste_basico(BUNDLE_MATRIZ);
        assert!(
            lineas.iter().any(|l| l.contains(
                "Estudio de Mercado vs pliego: CPC difiere — Estudio de Mercado [999999999], pliego [381221115]."
            )),
            "{lineas:?}"
        );
        assert!(
            lineas
                .iter()
                .any(|l| l.contains("Informe de Necesidad vs pliego: CPC coincide (381221115).")),
            "{lineas:?}"
        );
        assert!(
            lineas
                .iter()
                .any(|l| l.contains("objeto difiere sustancialmente")),
            "{lineas:?}"
        );
        assert!(
            lineas
                .iter()
                .any(|l| l.contains("plazo coincide (30 días)")),
            "{lineas:?}"
        );
        assert!(
            lineas.iter().any(|l| l.contains("forma de pago difiere")),
            "{lineas:?}"
        );
        let hallazgos = hallazgos_contraste(BUNDLE_MATRIZ);
        assert!(
            hallazgos.iter().any(|h| h.severidad == "grave"
                && h.titulo
                    .contains("CPC no coincide entre Estudio de Mercado")),
            "{hallazgos:?}"
        );
        assert!(
            hallazgos.iter().any(|h| h.severidad == "medio"
                && h.titulo
                    .contains("Objeto de contratación difiere entre Estudio de Mercado")),
            "{hallazgos:?}"
        );
    }

    #[test]
    fn contraste_cronologia_anacronica() {
        let bundle = "=== [Estudio de Mercado] e.pdf (SOCE) ===\n\
            Estudio elaborado con fecha 2026-03-01 para el proceso.\n\
            === [Pliego] p.ushay (SOCE) ===\n\
            Pliego publicado el 15 de enero de 2026 con presupuesto referencial de $50000.";
        let lineas = contraste_basico(bundle);
        assert!(
            lineas
                .iter()
                .any(|l| l.starts_with("Cronología documental:")
                    && l.contains("Estudio de Mercado 2026-03-01")
                    && l.contains("Pliego 2026-01-15")),
            "{lineas:?}"
        );
        let hallazgos = hallazgos_contraste(bundle);
        assert!(
            hallazgos
                .iter()
                .any(|h| h.severidad == "medio"
                    && h.titulo.contains("Cronología documental ilógica")),
            "{hallazgos:?}"
        );
        // Checklist: faltantes con solo Estudio+Pliego.
        let faltantes = checklist_faltantes(&secciones_del_texto(bundle));
        assert!(
            faltantes.iter().any(|l| l.ends_with(": PAC.")),
            "{faltantes:?}"
        );
        assert!(
            !faltantes.iter().any(|l| l.ends_with(": Pliego.")),
            "{faltantes:?}"
        );
        // Documento único: sin checklist.
        assert!(checklist_faltantes(&secciones_del_texto("texto plano")).is_empty());
    }

    #[test]
    fn contraste_basico_coteja_presupuestos_y_plazos() {
        let lineas = contraste_basico(BUNDLE_COTEJO);
        assert!(
            lineas
                .iter()
                .any(|l| l.starts_with("Documentos cotejados contra el pliego:")),
            "{lineas:?}"
        );
        assert!(
            lineas.iter().any(
                |l| l.contains("Estudio de Mercado vs pliego: presupuesto difiere")
                    && l.contains("20%")
            ),
            "{lineas:?}"
        );
        assert!(
            lineas.iter().any(|l| l
                .contains("Informe de Necesidad vs pliego: presupuesto coincide ($100,000.00)")),
            "{lineas:?}"
        );
        assert!(
            lineas
                .iter()
                .any(|l| l.contains("Estudio de Mercado vs pliego: plazo coincide (30 días)")),
            "{lineas:?}"
        );
        assert!(
            lineas
                .iter()
                .any(|l| l.contains("No se encontró en los documentos:")
                    && l.contains("Especificaciones Técnicas")
                    && l.contains("Términos de Referencia")),
            "{lineas:?}"
        );
        // Hallazgo grave por presupuesto >10% distinto.
        let graves = hallazgos_contraste(BUNDLE_COTEJO);
        assert_eq!(
            graves.iter().filter(|h| h.severidad == "grave").count(),
            1,
            "{graves:?}"
        );
        let grave_presupuesto = graves
            .iter()
            .find(|h| h.severidad == "grave")
            .expect("hallazgo grave de presupuesto");
        assert!(
            grave_presupuesto
                .titulo
                .contains("Presupuestos difieren entre Estudio de Mercado y el pliego"),
            "{graves:?}"
        );
        // Sin secciones (documento único): sin cotejo.
        assert!(contraste_basico("Texto plano con presupuesto $5 y plazo de 3 días.").is_empty());
    }

    #[test]
    fn oferta_cubre_requisitos_del_pliego_con_evidencia() {
        let texto = "=== [Pliego] pliego.txt ===\n\
            El presupuesto referencial es de USD 50000. \
            Se exige experiencia minima de 3 años en contratos similares. \
            El oferente debe acreditar un patrimonio minimo de USD 20000. \
            Se requiere equipo minimo consistente en una volqueta.\n\
            === [Oferta] oferta.txt ===\n\
            El presupuesto de la oferta es de USD 48000. \
            Ofrezco entregar los bienes en el plazo indicado.";
        let hallazgos = hallazgos_contraste(texto);
        let cobertura: Vec<_> = hallazgos
            .iter()
            .filter(|h| h.titulo.starts_with("La oferta no cubre el requisito:"))
            .collect();
        assert_eq!(cobertura.len(), 3, "{hallazgos:?}");
        assert!(
            cobertura.iter().all(|h| h.severidad == "medio"
                && h.evidencia.as_deref().is_some_and(|e| !e.is_empty())),
            "{cobertura:?}"
        );
        // Oferta que sí acredita las marcas exigidas: sin hallazgos.
        let texto2 = "=== [Pliego] pliego.txt ===\n\
            El presupuesto referencial es de USD 50000. \
            Se exige experiencia minima de 3 años en contratos similares. \
            El oferente debe acreditar un patrimonio minimo de USD 20000. \
            Se requiere equipo minimo consistente en una volqueta.\n\
            === [Oferta] oferta.txt ===\n\
            Acredito experiencia minima en contratos similares, patrimonio minimo \
            de USD 20000 y equipo minimo con volqueta. \
            El presupuesto de la oferta es de USD 48000.";
        assert_eq!(
            hallazgos_contraste(texto2)
                .iter()
                .filter(|h| h.titulo.starts_with("La oferta no cubre el requisito:"))
                .count(),
            0,
            "{:?}",
            hallazgos_contraste(texto2)
        );
    }

    #[test]
    fn checklist_ushay_faltantes_por_nombre_interno() {
        let nombres = vec![
            "contratacion.ushay » 01-Pliego.pdf".to_string(),
            "12-Anexo-TDR.docx".to_string(),
            "03-Oferta.pdf".to_string(),
            "proceso.xml".to_string(),
        ];
        let faltantes = checklist_ushay_faltantes(&nombres);
        assert!(!faltantes.contains(&"Pliego".to_string()), "{faltantes:?}");
        assert!(
            !faltantes.contains(&"Términos de Referencia".to_string()),
            "{faltantes:?}"
        );
        assert!(!faltantes.contains(&"Oferta".to_string()), "{faltantes:?}");
        assert!(faltantes.contains(&"PAC".to_string()), "{faltantes:?}");
        assert!(faltantes.contains(&"Garantía".to_string()), "{faltantes:?}");
        // El padre `.ushay` no debe sesgar a «Pliego» un interno sin marca.
        let solo = checklist_ushay_faltantes(&["contratacion.ushay » proceso.xml".to_string()]);
        assert!(solo.contains(&"Pliego".to_string()), "{solo:?}");
    }

    #[tokio::test]
    async fn cotejar_en_con_oferta_cubrimiento() {
        let dir = dir_temporal();
        let app_data = dir.path().join("app");
        let ruta_pliego = dir.path().join("pliego.txt");
        let ruta_oferta = dir.path().join("oferta.txt");
        fs::write(
            &ruta_pliego,
            "Pliego de contratación. El presupuesto referencial es de $100000. \
             Se exige experiencia minima de 3 años en contratos similares. \
             La garantía de fiel cumplimiento será del 5% del monto total.",
        )
        .unwrap();
        fs::write(
            &ruta_oferta,
            "Oferta económica. El presupuesto de la oferta es de $90000. \
             Me comprometo a entregar en el plazo indicado.",
        )
        .unwrap();
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "models": []
            })))
            .mount(&server)
            .await;
        let documentos = vec![
            DocumentoCotejo {
                ruta: ruta_pliego.to_string_lossy().into_owned(),
                tipo: "Pliego".to_string(),
            },
            DocumentoCotejo {
                ruta: ruta_oferta.to_string_lossy().into_owned(),
                tipo: "Oferta".to_string(),
            },
        ];
        let analisis = cotejar_en(&app_data, &documentos, None, &server.uri(), None)
            .await
            .unwrap();
        assert!(
            analisis
                .hallazgos
                .iter()
                .any(|h| h.titulo.starts_with("La oferta no cubre el requisito:")),
            "{:?}",
            analisis.hallazgos
        );
    }

    #[tokio::test]
    async fn cotejar_en_dos_archivos_locales() {
        let dir = dir_temporal();
        let app_data = dir.path().join("app");
        let ruta_pliego = dir.path().join("pliego.txt");
        let ruta_estudio = dir.path().join("estudio_mercado.txt");
        fs::write(
            &ruta_pliego,
            "Pliego de contratación. El presupuesto referencial es de $100000. \
             El plazo de ejecución es de 30 días. \
             La garantía de fiel cumplimiento será del 10% del monto total.",
        )
        .unwrap();
        fs::write(
            &ruta_estudio,
            "Estudio de mercado del proceso. El presupuesto estimado es de $120000. \
             El plazo de entrega es de 30 días.",
        )
        .unwrap();
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "models": []
            })))
            .mount(&server)
            .await;
        let documentos = vec![
            DocumentoCotejo {
                ruta: ruta_pliego.to_string_lossy().into_owned(),
                tipo: "Pliego".to_string(),
            },
            DocumentoCotejo {
                ruta: ruta_estudio.to_string_lossy().into_owned(),
                tipo: "Estudio de Mercado".to_string(),
            },
        ];
        let analisis = cotejar_en(&app_data, &documentos, None, &server.uri(), None)
            .await
            .unwrap();
        assert!(
            analisis
                .contraste_documentos
                .iter()
                .any(|l| l.contains("presupuesto difiere") && l.contains("20%")),
            "{:?}",
            analisis.contraste_documentos
        );
        assert!(
            analisis.hallazgos.iter().any(|h| h.severidad == "grave"
                && h.titulo
                    .contains("Presupuestos difieren entre Estudio de Mercado")),
            "{:?}",
            analisis.hallazgos
        );
        assert_eq!(analisis.veredicto, "CON ERRORES GRAVES");
    }

    #[test]
    fn hallazgos_basicos_marca_requisitos_y_certificacion_faltantes() {
        let texto = "El plazo de ejecución es de 30 días. La forma de pago es contra entrega. \
                     Se impondrán multas. El presupuesto referencial es USD 1000. \
                     La vigencia de la oferta es 30 días. Criterios de evaluación: precio. \
                     Cronograma del proceso. La garantía de fiel cumplimiento será del 5%.";
        let hallazgos = hallazgos_basicos(texto, &[], &[], Some(1000.0));
        assert!(
            hallazgos
                .iter()
                .any(|h| h.titulo == "Requisitos mínimos incompletos"),
            "{hallazgos:?}"
        );
        assert!(
            hallazgos
                .iter()
                .any(|h| h.titulo == "Certificación presupuestaria no mencionada"),
            "{hallazgos:?}"
        );
        assert!(
            hallazgos
                .iter()
                .any(|h| h.titulo == "Criterios de mejor valor por dinero no mencionados"),
            "{hallazgos:?}"
        );
        // 5% cumple el Art. 85 de la LOSNCP (5% plano): sin hallazgo de garantía.
        assert!(
            !hallazgos
                .iter()
                .any(|h| h.titulo.contains("Garantía de fiel cumplimiento")),
            "{hallazgos:?}"
        );
    }

    #[test]
    fn certificado_integridad_aprobado_y_observado() {
        let completo = "Oferente: CONSTRUCTORA ABC S.A. RUC 0160048390001. Entidad: GAD X. \
            Codigo del procedimiento: LICO-1. Objeto: obra vial. Representante legal: Juan Pérez. \
            Firma electrónica (FirmaEC). Licitación de Obra - Versión Modelo LICO-2026-001. \
            Declaración 1, declaración 2, declaración 3 y declaración 4. Me comprometo a denunciar ante Fiscalía.";
        let cert = revisar_perfil_integridad(completo);
        assert!(cert.aprobado, "{cert:?}");
        assert!(cert.veredicto.contains("APROBADO"));

        let cert = revisar_perfil_integridad("Texto sin datos del oferente.");
        assert!(!cert.aprobado);
        assert!(cert.veredicto.contains("OBSERVADO"));
        assert!(cert.items.iter().any(|i| !i.ok));
    }

    #[test]
    fn hallazgos_basicos_texto_completo_sin_ausencias() {        let texto = "La garantía de fiel cumplimiento será del 10% del monto total. \
                     El plazo de ejecución es de 90 días. \
                     La forma de pago es contra entrega total. \
                     Se impondrán multas por atraso en la entrega. \
                     El presupuesto referencial es de USD 50000. \
                     La vigencia de la oferta será de 90 días. \
                     Los criterios de evaluación incluyen mejor valor por dinero, precio y experiencia. \
                     El cronograma incluye las fechas de preguntas y respuestas. \
                     Se exige equipo mínimo, personal técnico, apoyo tecnológico, vigencia tecnológica y experiencia mínima de 2 años. \
                     La certificación presupuestaria consta en el expediente.";
        let pasajes = vec!["[P1] (RGLOSNCP) Art. 1.- Objeto y ámbito.".to_string()];
        let requisitos = vec!["Experiencia mínima de 2 años".to_string()];
        let hallazgos = hallazgos_basicos(texto, &pasajes, &requisitos, None);
        assert!(hallazgos.is_empty(), "{hallazgos:?}");
        assert_eq!(
            veredicto_desde_hallazgos(&hallazgos),
            "SIN ERRORES GRAVES DETECTADOS"
        );
    }

    #[test]
    fn hallazgos_basicos_anticipo_sin_garantia_es_grave() {
        let texto = "Se entregará un anticipo del 50% del monto a la firma del contrato. \
                     El plazo de ejecución es de 60 días.";
        let pasajes = vec![
            "[P1] (Ley) El anticipo debe respaldarse con garantía del anticipo por igual valor."
                .to_string(),
        ];
        let hallazgos = hallazgos_basicos(texto, &pasajes, &[], None);
        let grave = hallazgos
            .iter()
            .find(|h| h.severidad == "grave")
            .expect("debe haber un hallazgo grave");
        assert_eq!(grave.titulo, "Anticipo sin garantía de anticipo");
        assert!(
            grave
                .evidencia
                .as_deref()
                .unwrap_or("")
                .to_lowercase()
                .contains("anticipo"),
            "{grave:?}"
        );
        assert!(
            grave
                .referencia
                .as_deref()
                .unwrap_or("")
                .to_lowercase()
                .contains("anticipo"),
            "{grave:?}"
        );
        assert!(
            grave
                .correccion
                .as_deref()
                .unwrap_or("")
                .to_lowercase()
                .contains("garantía de anticipo"),
            "{grave:?}"
        );
        assert_eq!(veredicto_desde_hallazgos(&hallazgos), "CON ERRORES GRAVES");
        // Solo medios ⇒ observaciones.
        let solo_medios =
            hallazgos_basicos("Un texto sin ninguna de las menciones buscadas.", &[], &[], None);
        assert!(solo_medios.iter().all(|h| h.severidad != "grave"));
        assert_eq!(veredicto_desde_hallazgos(&solo_medios), "CON OBSERVACIONES");
    }

    #[test]
    fn ficha_determinista_completa_lo_que_el_modelo_no_trajo() {
        let mut analisis: AnalisisIA = serde_json::from_str(
            r#"{"resumen":"x","puntos_clave":[],"riesgos":[],"plazos":[],"montos":[],"modelo":"m","generado_en":"f","fundamento":false}"#,
        )
        .unwrap();
        analisis.garantias_exigidas = vec!["fiel cumplimiento 5%".to_string()];
        let texto = "=== [Pliego] pliego.txt ===\n\
             El presupuesto referencial es USD 50000. \
             La garantía de fiel cumplimiento será del 5% del contrato. \
             Se exige equipo mínimo y personal técnico con experiencia. \
             La calificación otorga un puntaje de 30 por experiencia.";
        completar_ficha_determinista(&mut analisis, texto);
        // El valor del modelo se respeta…
        assert_eq!(analisis.garantias_exigidas, vec!["fiel cumplimiento 5%"]);
        // …y lo vacío se completa con la ficha determinista.
        assert!(!analisis.parametros_calificacion.is_empty(), "{analisis:?}");
        assert!(!analisis.equipo_tecnico.is_empty(), "{analisis:?}");
        assert!(!analisis.criterios_analisis.is_empty(), "{analisis:?}");
        assert!(!analisis.fases_proceso.is_empty(), "{analisis:?}");
    }

    #[test]
    fn analisisia_viejo_deserializa_sin_hallazgos() {
        let viejo = r#"{"resumen":"x","puntos_clave":[],"riesgos":[],"plazos":[],"montos":[],"modelo":"m","generado_en":"f","fundamento":false}"#;
        let a: AnalisisIA = serde_json::from_str(viejo).unwrap();
        assert!(a.hallazgos.is_empty());
        assert!(a.veredicto.is_empty());
        assert!(!a.con_contexto_proceso);
    }

    #[test]
    fn resumen_basico_extrae_por_claves() {
        let analisis = resumen_basico(TEXTO_LARGO);
        assert!(!analisis.resumen.is_empty());
        assert!(analisis.resumen.chars().count() <= 600);
        assert!(
            analisis
                .puntos_clave
                .iter()
                .any(|s| s.to_lowercase().contains("plazo")),
            "{:?}",
            analisis.puntos_clave
        );
        assert!(
            analisis
                .riesgos
                .iter()
                .any(|s| s.to_lowercase().contains("multa")),
            "{:?}",
            analisis.riesgos
        );
        assert!(
            analisis
                .plazos
                .iter()
                .any(|s| s.to_lowercase().contains("días")),
            "{:?}",
            analisis.plazos
        );
        assert!(
            analisis.montos.iter().any(|s| s.contains("USD")),
            "{:?}",
            analisis.montos
        );
        assert_eq!(analisis.modelo, "extractivo (sin IA)");
        assert!(!analisis.fundamento);
    }

    #[tokio::test]
    async fn detectar_ia_con_modelos_mock() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "models": [{"name": "llama3:8b"}, {"name": "qwen3:4b"}]
            })))
            .mount(&server)
            .await;
        let info = detectar_ia_en(&server.uri()).await;
        assert!(info.disponible);
        assert_eq!(info.modelos, vec!["llama3:8b", "qwen3:4b"]);
        assert_eq!(info.detalle, DETALLE_DETECTADO);
        // La elección prefiere Qwen aunque no sea el primero.
        assert_eq!(elegir_modelo(&info.modelos).as_deref(), Some("qwen3:4b"));
    }

    #[tokio::test]
    async fn detectar_ia_sin_ollama_es_no_disponible() {
        // Puerto 9 (discard): conexión rechazada de inmediato.
        let info = detectar_ia_en("http://127.0.0.1:9").await;
        assert!(!info.disponible);
        assert!(info.modelos.is_empty());
        assert!(
            info.detalle.contains("No se detectó Ollama"),
            "{}",
            info.detalle
        );
    }

    /// Siembra un documento de análisis y uno legal en un app_data temporal.
    fn sembrar_app(dir: &tempfile::TempDir) -> (PathBuf, String) {
        let app_data = dir.path().join("app");
        let origen = dir.path().join("pliego.txt");
        fs::write(&origen, TEXTO_LARGO).unwrap();
        let agregados =
            agregar_documentos(&app_data, &[origen], DestinoAnalisis::Analisis).unwrap();
        let id = agregados[0].id.clone();

        let origen_legal = dir.path().join("ley.txt");
        fs::write(
            &origen_legal,
            "La garantía de fiel cumplimiento equivale al diez por ciento del monto \
             del contrato y su incumplimiento genera multa diaria y sanción \
             económica conforme a la ley.",
        )
        .unwrap();
        agregar_documentos(&app_data, &[origen_legal], DestinoAnalisis::Legal).unwrap();
        (app_data, id)
    }

    #[tokio::test]
    async fn analizar_con_mock_y_fundamento() {
        let dir = dir_temporal();
        let (app_data, id) = sembrar_app(&dir);
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "models": [{"name": "qwen3:4b"}]
            })))
            .mount(&server)
            .await;
        let contenido_ia = serde_json::json!({
            "resumen": "Resumen del pliego de prueba.",
            "puntos_clave": ["Presupuesto USD 50000"],
            "riesgos": ["Multa diaria por incumplimiento [P1]"],
            "plazos": ["Entrega en treinta días"],
            "montos": ["USD 50000"]
        })
        .to_string();
        Mock::given(method("POST"))
            .and(path("/api/chat"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "message": {"content": contenido_ia}
            })))
            .mount(&server)
            .await;

        let analisis = analizar_en(&app_data, &id, None, None, None, &server.uri(), None)
            .await
            .unwrap();
        assert_eq!(analisis.modelo, "qwen3:4b");
        assert_eq!(analisis.resumen, "Resumen del pliego de prueba.");
        assert_eq!(analisis.montos, vec!["USD 50000".to_string()]);
        assert!(
            analisis.fundamento,
            "con pasaje legal citado hay fundamento"
        );

        let ruta_json = app_data.join("analisis").join(&id).join("analisis.json");
        assert!(ruta_json.exists(), "analisis.json guardado");
        let listados = listar(&app_data, DestinoAnalisis::Analisis);
        assert!(listados[0].tiene_analisis);
    }

    #[tokio::test]
    async fn analizar_chat_500_cae_a_extractivo_sin_error() {
        let dir = dir_temporal();
        let (app_data, id) = sembrar_app(&dir);
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "models": [{"name": "qwen3:4b"}]
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/chat"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        // Sin remota y con Ollama caído: extractivo honesto, jamás el
        // error «contactar el modelo local» como resultado.
        let analisis = analizar_en(&app_data, &id, None, None, None, &server.uri(), None)
            .await
            .expect("sin remota, un 500 de Ollama degrada a extractivo");
        assert_eq!(analisis.modelo, "extractivo (sin IA)");
        assert!(!analisis.resumen.is_empty());
    }

    #[tokio::test]
    async fn analizar_sin_modelos_cae_a_extractivo() {
        let dir = dir_temporal();
        let (app_data, id) = sembrar_app(&dir);
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "models": []
            })))
            .mount(&server)
            .await;
        let analisis = analizar_en(&app_data, &id, None, None, None, &server.uri(), None)
            .await
            .unwrap();
        assert_eq!(analisis.modelo, "extractivo (sin IA)");
        assert!(!analisis.fundamento);
        assert!(!analisis.con_contexto_proceso);
        assert!(
            analisis.resumen.contains("presupuesto referencial"),
            "{}",
            analisis.resumen
        );
    }

    // --- Contexto del proceso (registro OCDS vía SERCOP) -------------------

    const RECORD_JSON: &str = r#"{"releases":[{"ocid":"ocds-5wno2w-SIE-TEST-001","buyer":{"id":"EC-RUC-1799999999001","name":"ENTIDAD DE PRUEBA"},"tender":{"id":"SIE-TEST-001","title":"Adquisición de insumos de prueba","procurementMethod":"sie","procurementMethodDetails":"Subasta Inversa Electrónica","status":"active","value":{"amount":12345},"procuringEntity":{"id":"EC-RUC-1799999999001","name":"ENTIDAD DE PRUEBA"},"tenderPeriod":{"endDate":"2026-03-01T00:00:00Z"}},"awards":[{"items":[{"description":"Insumo médico A","quantity":10,"classification":{"id":"3310000000"},"unit":{"value":{"amount":100.5}}},{"description":"Insumo médico B","quantity":5,"classification":{"id":"3310000001"},"unit":{"value":{"amount":200}}}]}]}]}"#;

    /// Cliente SERCOP de test contra el mismo MockServer (base `{uri}/api`,
    /// así el record se pide en `/api/record`).
    fn cliente_sercop_mock(
        server: &MockServer,
    ) -> (tempfile::TempDir, crate::sercop::SercopClient) {
        let dir = dir_temporal();
        let store = crate::store::Store::open_en(&dir.path().join("test.db")).unwrap();
        let cliente = crate::sercop::SercopClient::en_test(
            format!("{}/api", server.uri()),
            std::sync::Arc::new(std::sync::Mutex::new(store)),
            std::time::Duration::from_secs(300),
            vec![std::time::Duration::from_millis(1)],
            crate::sercop::MAX_BYTES_PROD,
        )
        .unwrap();
        (dir, cliente)
    }

    async fn montar_ollama_ok(server: &MockServer) {
        Mock::given(method("GET"))
            .and(path("/api/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "models": [{"name": "qwen3:4b"}]
            })))
            .mount(server)
            .await;
        let contenido_ia = serde_json::json!({
            "resumen": "Resumen con contexto.",
            "puntos_clave": ["Presupuesto USD 50000"],
            "riesgos": [],
            "plazos": ["Entrega en treinta días"],
            "montos": ["USD 50000"]
        })
        .to_string();
        Mock::given(method("POST"))
            .and(path("/api/chat"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "message": {"content": contenido_ia}
            })))
            .mount(server)
            .await;
    }

    async fn montar_record_ok(server: &MockServer) {
        Mock::given(method("GET"))
            .and(path("/api/record"))
            .and(query_param("ocid", "ocds-5wno2w-SIE-TEST-001"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(RECORD_JSON.to_string(), "application/json"),
            )
            .mount(server)
            .await;
    }

    #[test]
    fn codigo_visible_quita_sufijo_solicompra_largo() {
        // ≥4 dígitos: se quita (con o sin prefijo ocds-).
        assert_eq!(
            codigo_visible("SIE-DP13S-2026-014-479937"),
            "SIE-DP13S-2026-014"
        );
        assert_eq!(
            codigo_visible("ocds-5wno2w-SIE-DP13S-2026-014-479937"),
            "SIE-DP13S-2026-014"
        );
        assert_eq!(
            codigo_visible("SIE-HGLPS-2026-020-2038476"),
            "SIE-HGLPS-2026-020"
        );
        assert_eq!(
            codigo_visible("SIE-HPDA-2025-026-2728"),
            "SIE-HPDA-2025-026"
        );
        assert_eq!(
            codigo_visible("ocds-5wno2w-SIE-HPDA-2025-026-2728"),
            "SIE-HPDA-2025-026"
        );
        // 5 dígitos también se quita ahora (antes el umbral era ≥6).
        assert_eq!(
            codigo_visible("SIE-GADCM-2025-005-21126"),
            "SIE-GADCM-2025-005"
        );
        // CE-… nunca se recorta; <4 dígitos se conserva.
        assert_eq!(
            codigo_visible("CE-20260002969199-2455"),
            "CE-20260002969199-2455"
        );
        assert_eq!(
            codigo_visible("ocds-5wno2w-CE-20260002969199-2455"),
            "CE-20260002969199-2455"
        );
        assert_eq!(
            codigo_visible("SIE-CNT-005-2009-001"),
            "SIE-CNT-005-2009-001"
        );
        assert_eq!(codigo_visible(""), "");
        assert_eq!(codigo_visible("479937"), "479937");
    }

    #[test]
    fn resumen_proceso_omite_partes_ausentes_y_normaliza_ocid() {
        assert_eq!(ocid_completo("SIE-1"), "ocds-5wno2w-SIE-1");
        assert_eq!(
            ocid_completo("  OCDS-5wno2w-SIE-1 "),
            "OCDS-5wno2w-SIE-1",
            "ya completo: se usa tal cual (recortado)"
        );

        let detalle = ProcesoDetalle {
            ocid: "ocds-5wno2w-X-1".to_string(),
            codigo_proceso: None,
            titulo: Some("  Título X ".to_string()),
            entidad: Some("ENTIDAD X".to_string()),
            entidad_ruc: None,
            metodo: Some("sie".to_string()),
            tipo_proceso: None,
            estado: None,
            monto_usd: None,
            fecha_fin: None,
            fecha_publicacion: None,
            fecha_preguntas_hasta: None,
            fecha_ofertas_hasta: None,
            fecha_respuestas_hasta: None,
            fecha_adjudicacion_estimada: None,
            subasta_inicio: None,
            subasta_fin: None,
            categoria_principal: None,
            numero_oferentes: None,
            proveedor_adjudicado: None,
            proveedor_ruc: None,
            monto_adjudicado: None,
            fecha_adjudicacion: None,
            presupuesto_referencial: None,
            direccion_entidad: None,
            provincia_entidad: None,
            canton_entidad: None,
            participantes: Vec::new(),
            contratos: Vec::new(),
            items: Vec::new(),
            items_adjudicados: Vec::new(),
            documentos: Vec::new(),
        };
        let ctx = contexto_desde_detalle(&detalle);
        assert!(ctx.resumen.contains("Código: X-1"), "{}", ctx.resumen);
        assert!(ctx.resumen.contains("Título: Título X"), "{}", ctx.resumen);
        assert!(
            ctx.resumen.contains("Entidad: ENTIDAD X"),
            "{}",
            ctx.resumen
        );
        assert!(
            !ctx.resumen.contains("RUC"),
            "sin RUC si es None: {}",
            ctx.resumen
        );
        assert!(ctx.resumen.contains("Tipo/Método: sie"), "{}", ctx.resumen);
        assert!(!ctx.resumen.contains("Monto:"), "{}", ctx.resumen);
        assert!(
            ctx.resumen.contains("Ítems: (sin ítems en el record)"),
            "{}",
            ctx.resumen
        );
        assert_eq!(ctx.prefijo, "Proceso X-1: ENTIDAD X · sie. ");
    }

    /// Detalle mínimo para las pruebas de comparación (sin contrato).
    fn detalle_para_comparacion() -> ProcesoDetalle {
        ProcesoDetalle {
            ocid: "ocds-5wno2w-X-1".to_string(),
            codigo_proceso: None,
            titulo: None,
            entidad: None,
            entidad_ruc: None,
            metodo: None,
            tipo_proceso: None,
            estado: None,
            monto_usd: None,
            fecha_fin: None,
            fecha_publicacion: None,
            fecha_preguntas_hasta: None,
            fecha_ofertas_hasta: None,
            fecha_respuestas_hasta: None,
            fecha_adjudicacion_estimada: None,
            subasta_inicio: None,
            subasta_fin: None,
            categoria_principal: None,
            numero_oferentes: None,
            proveedor_adjudicado: None,
            proveedor_ruc: None,
            monto_adjudicado: None,
            fecha_adjudicacion: None,
            presupuesto_referencial: None,
            direccion_entidad: None,
            provincia_entidad: None,
            canton_entidad: None,
            participantes: Vec::new(),
            contratos: Vec::new(),
            items: Vec::new(),
            items_adjudicados: Vec::new(),
            documentos: Vec::new(),
        }
    }

    fn item_prueba(
        id: &str,
        descripcion: &str,
        cantidad: f64,
        precio: f64,
    ) -> crate::sercop::ItemProceso {
        crate::sercop::ItemProceso {
            id: Some(id.to_string()),
            codigo_cpc: None,
            descripcion: Some(descripcion.to_string()),
            cantidad: Some(cantidad),
            unidad: None,
            precio_unitario: Some(precio),
        }
    }

    fn contrato_prueba(
        monto: Option<f64>,
        items: Vec<crate::sercop::ItemProceso>,
    ) -> crate::sercop::ContratoProceso {
        crate::sercop::ContratoProceso {
            id: None,
            monto,
            estado: None,
            fecha_firma: None,
            inicio: None,
            fin: None,
            duracion_dias: None,
            items,
            facturas: Vec::new(),
        }
    }

    #[test]
    fn comparacion_solo_adjudicados_y_monto() {
        let mut d = detalle_para_comparacion();
        d.monto_usd = Some(200.0);
        d.items_adjudicados = vec![item_prueba("X", "ARMARIO METALICO", 2.0, 90.0)];
        d.contratos = vec![contrato_prueba(Some(190.0), vec![])];
        let ctx = contexto_desde_detalle(&d);
        assert!(!ctx.comparacion.is_empty(), "{:?}", ctx.comparacion);
        assert!(
            ctx.comparacion
                .iter()
                .any(|l| l.contains("Monto contrato $190")),
            "{:?}",
            ctx.comparacion
        );
        assert!(
            ctx.comparacion
                .iter()
                .any(|l| l.contains("presupuesto referencial $200")),
            "{:?}",
            ctx.comparacion
        );
    }

    #[test]
    fn comparacion_con_items_del_contrato_muestra_diferencia() {
        let mut d = detalle_para_comparacion();
        d.items_adjudicados = vec![item_prueba("X", "ARMARIO METALICO", 2.0, 90.0)];
        d.contratos = vec![contrato_prueba(
            None,
            vec![item_prueba("X", "ARMARIO METALICO", 2.0, 95.0)],
        )];
        let ctx = contexto_desde_detalle(&d);
        assert!(
            ctx.comparacion
                .iter()
                .any(|l| l.contains("pliego $90 x2") && l.contains("contrato $95 x2")),
            "{:?}",
            ctx.comparacion
        );
        // Sin monto explícito: suma de subtotales del contrato (95×2).
        assert!(
            ctx.comparacion
                .iter()
                .any(|l| l.contains("Monto contrato $190")),
            "{:?}",
            ctx.comparacion
        );
    }

    #[test]
    fn comparacion_precio_contrato_derivado_del_monto() {
        let mut d = detalle_para_comparacion();
        d.items = vec![item_prueba(
            "X",
            "MAQUINAS PARA LAVAR ROPA INDUSTRIAL",
            1.0,
            100.0,
        )];
        let mut it = item_prueba("X", "MAQUINAS PARA LAVAR ROPA INDUSTRIAL", 1.0, 0.0);
        it.precio_unitario = None;
        d.contratos = vec![contrato_prueba(Some(170000.0), vec![it])];
        let ctx = contexto_desde_detalle(&d);
        assert!(
            ctx.comparacion
                .iter()
                .any(|l| l.contains("contrato $170000 x1")),
            "{:?}",
            ctx.comparacion
        );
        assert!(
            !ctx.comparacion.iter().any(|l| l.contains("$—")),
            "{:?}",
            ctx.comparacion
        );
    }

    #[test]
    fn comparacion_sin_precio_contrato_no_emite_diferencia() {
        let mut d = detalle_para_comparacion();
        d.items = vec![item_prueba("X", "LAVADORA INDUSTRIAL", 1.0, 90.0)];
        let mut it = item_prueba("X", "LAVADORA INDUSTRIAL", 1.0, 0.0);
        it.precio_unitario = None;
        d.contratos = vec![contrato_prueba(None, vec![it])];
        let ctx = contexto_desde_detalle(&d);
        assert!(
            !ctx.comparacion.iter().any(|l| l.contains("→ contrato")),
            "{:?}",
            ctx.comparacion
        );
        assert!(
            ctx.comparacion
                .iter()
                .any(|l| l.contains("Existe contrato firmado")),
            "{:?}",
            ctx.comparacion
        );
    }

    #[test]
    fn comparacion_sin_contrato_vacia_y_contrato_sin_datos_honesta() {
        let d = detalle_para_comparacion();
        assert!(contexto_desde_detalle(&d).comparacion.is_empty());
        let mut d2 = detalle_para_comparacion();
        d2.contratos = vec![contrato_prueba(None, vec![])];
        let ctx = contexto_desde_detalle(&d2);
        assert_eq!(
            ctx.comparacion,
            vec![
                "Existe contrato firmado; el registro no trae montos ni ítems para comparar."
                    .to_string()
            ]
        );
    }

    #[test]
    fn truncar_y_extraer_no_panican_con_tildes_en_el_borde() {
        // Regresión: cortar un String por bytes en un borde multibyte entra
        // en pánico; con panic=abort eso cerraba toda la app al analizar.
        let largo = "á".repeat(15_000);
        let cortado = truncar_en(&largo, 12_000);
        assert_eq!(cortado.chars().count(), 12_000);
        // El prefijo ocds- tampoco debe cortar caracteres multibyte.
        assert_eq!(codigo_visible("áéíóúáéíóúáéí"), "áéíóúáéíóúáéí");
        // PDF basura vía el wrapper con hilo: error normal, nunca pánico.
        let dir = dir_temporal();
        let pdf = dir.path().join("basura.pdf");
        fs::write(&pdf, b"esto no es un pdf en absoluto").unwrap();
        let err = extraer_texto_seguro(&pdf, "pdf").unwrap_err();
        assert_eq!(err.codigo, "INVALID_FILE");
    }

    #[tokio::test]
    async fn analizar_con_contexto_proceso_usa_record_y_marca_contexto() {
        let dir = dir_temporal();
        let (app_data, id) = sembrar_app(&dir);
        let server = MockServer::start().await;
        montar_ollama_ok(&server).await;
        montar_record_ok(&server).await;
        let (_dir_sercop, cliente) = cliente_sercop_mock(&server);

        // Código corto → se normaliza a ocds-5wno2w-SIE-TEST-001 al pedir
        // el record (el mock solo casa con query_param exacto).
        let analisis = analizar_en(
            &app_data,
            &id,
            None,
            Some(&cliente),
            Some("SIE-TEST-001"),
            &server.uri(),
            None,
        )
        .await
        .unwrap();
        assert_eq!(analisis.modelo, "qwen3:4b");
        assert!(analisis.con_contexto_proceso);
        assert!(analisis.fundamento, "la base legal sembrada aporta pasajes");

        // El cuerpo enviado al chat incluye la sección del proceso.
        let recibidas = server.received_requests().await.unwrap();
        let chat = recibidas
            .iter()
            .find(|r| r.url.path() == "/api/chat")
            .expect("debe haber una petición al chat");
        let cuerpo = String::from_utf8_lossy(&chat.body).into_owned();
        assert!(
            cuerpo.contains("DATOS DEL PROCESO (registro oficial OCDS)"),
            "{cuerpo}"
        );
        assert!(cuerpo.contains("ENTIDAD DE PRUEBA"), "{cuerpo}");
        assert!(cuerpo.contains("$12,345"), "{cuerpo}");
        assert!(cuerpo.contains("Insumo médico A"), "{cuerpo}");
        assert!(
            cuerpo.contains("Contrasta el documento contra los datos del proceso"),
            "{cuerpo}"
        );
    }

    #[tokio::test]
    async fn analizar_contexto_404_continua_sin_contexto() {
        let dir = dir_temporal();
        let (app_data, id) = sembrar_app(&dir);
        let server = MockServer::start().await;
        montar_ollama_ok(&server).await;
        Mock::given(method("GET"))
            .and(path("/api/record"))
            .and(query_param("ocid", "ocds-5wno2w-SIE-TEST-001"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        let (_dir_sercop, cliente) = cliente_sercop_mock(&server);

        let analisis = analizar_en(
            &app_data,
            &id,
            None,
            Some(&cliente),
            Some("SIE-TEST-001"),
            &server.uri(),
            None,
        )
        .await
        .unwrap();
        assert_eq!(
            analisis.modelo, "qwen3:4b",
            "el análisis no falla por el 404"
        );
        assert!(!analisis.con_contexto_proceso);

        let recibidas = server.received_requests().await.unwrap();
        let chat = recibidas
            .iter()
            .find(|r| r.url.path() == "/api/chat")
            .expect("debe haber una petición al chat");
        let cuerpo = String::from_utf8_lossy(&chat.body).into_owned();
        assert!(!cuerpo.contains("DATOS DEL PROCESO"), "{cuerpo}");
    }

    #[tokio::test]
    async fn analizar_fallback_con_contexto_antepone_proceso() {
        let dir = dir_temporal();
        let (app_data, id) = sembrar_app(&dir);
        let server = MockServer::start().await;
        // Sin modelos en Ollama ⇒ fallback extractivo, pero con contexto.
        Mock::given(method("GET"))
            .and(path("/api/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "models": []
            })))
            .mount(&server)
            .await;
        montar_record_ok(&server).await;
        let (_dir_sercop, cliente) = cliente_sercop_mock(&server);

        let analisis = analizar_en(
            &app_data,
            &id,
            None,
            Some(&cliente),
            Some("SIE-TEST-001"),
            &server.uri(),
            None,
        )
        .await
        .unwrap();
        assert_eq!(analisis.modelo, "extractivo (sin IA)");
        assert!(analisis.con_contexto_proceso);
        assert!(!analisis.fundamento);
        assert!(
            analisis
                .resumen
                .starts_with("Proceso SIE-TEST-001: ENTIDAD DE PRUEBA"),
            "{}",
            analisis.resumen
        );
        assert!(
            analisis.resumen.contains("Monto $12,345"),
            "{}",
            analisis.resumen
        );
        assert!(
            analisis.resumen.contains("presupuesto referencial"),
            "{}",
            analisis.resumen
        );
    }

    #[test]
    fn eliminar_y_leer_texto() {
        let dir = dir_temporal();
        let app_data = dir.path().join("app");
        let origen = dir.path().join("pliego.txt");
        fs::write(&origen, TEXTO_LARGO).unwrap();
        let agregados =
            agregar_documentos(&app_data, &[origen], DestinoAnalisis::Analisis).unwrap();
        let id = agregados[0].id.clone();

        let texto = leer_texto(&app_data, DestinoAnalisis::Analisis, &id).unwrap();
        assert!(texto.contains("garantía de fiel cumplimiento"), "{texto}");

        // Id con traversal: jamás sale de la carpeta del destino.
        let err = eliminar(&app_data, DestinoAnalisis::Analisis, "../fuera").unwrap_err();
        assert_eq!(err.codigo, "NOT_FOUND");
        assert_eq!(listar(&app_data, DestinoAnalisis::Analisis).len(), 1);

        eliminar(&app_data, DestinoAnalisis::Analisis, &id).unwrap();
        assert!(listar(&app_data, DestinoAnalisis::Analisis).is_empty());
        assert!(!app_data.join("analisis").join(&id).exists());
        let err = leer_texto(&app_data, DestinoAnalisis::Analisis, &id).unwrap_err();
        assert_eq!(err.codigo, "NOT_FOUND");
    }

    // --- Pliego completo (anexos SOCE descargados) ---------------------------

    /// Fixture de la pestaña SOCE (HGLPS: primer doc = pliego .ushay).
    const FIXTURE_TAB: &str = include_str!("../tests/fixtures/soce_tab_documentos.html");

    /// USHAY sintético: `proceso.xml` + un `.docx` anexo + basura ignorable.
    fn ushay_bytes_sintetico() -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opciones = zip::write::SimpleFileOptions::default();
        zip.start_file("proceso.xml", opciones).unwrap();
        zip.write_all(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><proceso><objeto>\
             La garantía de fiel cumplimiento es del 10 por ciento del monto. \
             El plazo de entrega es de 150 días calendario.\
             </objeto></proceso>"
                .as_bytes(),
        )
        .unwrap();
        zip.start_file("12-Anexo-TDR.docx", opciones).unwrap();
        zip.write_all(&docx_bytes(&[
            "Términos de referencia del anexo: el presupuesto referencial es de USD 7777.",
        ]))
        .unwrap();
        zip.start_file("zip.info", opciones).unwrap();
        zip.write_all(b"NO DEBE APARECER").unwrap();
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn une_partes_descartando_manifiesto() {
        let datos = b"PK\x03\x04DATOS-DEL-ZIP".to_vec();
        let manifiesto = b"part0.ushay:abc;part1.ushay:def;".to_vec();
        let mut p0 = manifiesto.clone();
        p0.extend_from_slice(&datos[..6]);
        let mut p1 = manifiesto.clone();
        p1.extend_from_slice(&datos[6..]);
        let unido = unir_partes(&[p0, p1, manifiesto]);
        assert_eq!(unido, datos);
    }

    #[test]
    fn desempaqueta_ushay_en_documentos_internos() {
        let dir = dir_temporal();
        let app_data = dir.path();
        let ruta = app_data.join("pliego.ushay");
        std::fs::write(&ruta, ushay_bytes_sintetico()).unwrap();
        // El .ushay ya es aceptado al agregarse (allowlist de extensiones).
        let agregados =
            agregar_documentos(app_data, &[ruta], DestinoAnalisis::Analisis).unwrap();
        assert_eq!(agregados.len(), 1);
        let nuevos = desempaquetar_ushay(
            app_data,
            DestinoAnalisis::Analisis,
            &[agregados[0].id.clone()],
        )
        .unwrap();
        // proceso.xml + el anexo DOCX (zip.info se ignora).
        assert_eq!(nuevos.len(), 2, "{nuevos:?}");
        assert!(nuevos
            .iter()
            .any(|d| d.nombre_original.contains("proceso.xml")));
        assert!(nuevos
            .iter()
            .any(|d| d.nombre_original.contains("12-Anexo-TDR.docx")));
        for d in &nuevos {
            assert!(d.texto_chars > 0);
            assert!(d.nombre_original.starts_with("pliego.ushay"));
            assert!(!leer_texto(app_data, DestinoAnalisis::Analisis, &d.id)
                .unwrap()
                .is_empty());
        }
        let indice = listar(app_data, DestinoAnalisis::Analisis);
        assert_eq!(indice.len(), 1 + nuevos.len());
        // Un id inexistente devuelve error genérico, sin pánico.
        assert!(desempaquetar_ushay(
            app_data,
            DestinoAnalisis::Analisis,
            &["no-existe".to_string()]
        )
        .is_err());
    }

    /// Monta en UN mock server: pestaña SOCE del fixture, la descarga del
    /// USHAY sintético, el record OCDS y Ollama (con modelos o vacío).
    async fn montar_pliego_mocks(server: &MockServer, con_modelos: bool) {
        Mock::given(method("GET"))
            .and(path("/ProcesoContratacion/tab.php"))
            .and(query_param("tab", "6"))
            .and(query_param("id", "2038476,"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(FIXTURE_TAB.to_string(), "text/html; charset=utf-8"),
            )
            .mount(server)
            .await;
        Mock::given(method("GET"))
            .and(path("/ProcesoContratacion/compras/PC/bajarArchivo.cpe"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(ushay_bytes_sintetico(), "application/octet-stream"),
            )
            .mount(server)
            .await;
        // Record sin matcher de query: el OCID pedido es el del pliego de
        // prueba (HGLPS…), no el SIE-TEST-001 que fija `montar_record_ok`.
        Mock::given(method("GET"))
            .and(path("/api/record"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(RECORD_JSON.to_string(), "application/json"),
            )
            .mount(server)
            .await;
        if con_modelos {
            montar_ollama_ok(server).await;
        } else {
            Mock::given(method("GET"))
                .and(path("/api/tags"))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "models": []
                })))
                .mount(server)
                .await;
        }
    }

    #[test]
    fn extraer_bytes_ushay_pdf_y_txt() {
        let texto = extraer_texto_bytes(&ushay_bytes_sintetico(), "ushay").unwrap();
        assert!(texto.contains("== proceso.xml =="), "{texto}");
        assert!(texto.contains("garantía de fiel cumplimiento"), "{texto}");
        assert!(texto.contains("150 días"), "{texto}");
        assert!(texto.contains("== 12-Anexo-TDR.docx =="), "{texto}");
        assert!(texto.contains("USD 7777"), "{texto}");
        assert!(!texto.contains("NO DEBE APARECER"), "{texto}");

        let pdf = pdf_minimo("Hola mundo pliegos");
        let texto_pdf = extraer_texto_bytes(&pdf, "pdf").unwrap();
        assert!(texto_pdf.contains("Hola mundo"), "{texto_pdf}");
        assert_eq!(
            extraer_texto_bytes(b"texto plano", "txt").unwrap(),
            "texto plano"
        );
    }

    #[test]
    fn ushay_decodifica_base64_de_proceso_xml() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opciones = zip::write::SimpleFileOptions::default();
        zip.start_file("proceso.xml", opciones).unwrap();
        let razon =
            crate::soce::base64_codificar(b"EMPRESA PUBLICA MUNICIPAL DE SERVICIOS DE RASTRO");
        zip.write_all(
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><proceso>\
                 <entidad>{razon}</entidad>\
                 <cargo>R0VSRU5URSBHRU5FUkFM</cargo>\
                 <archivo>QU1PUiBQT1IgQ1VFTkNBIEVNVVJQTEFHLmpwZw==</archivo>\
                 <fecha>MDEtMDEtMTU=</fecha><ruc>0160048390001</ruc></proceso>"
            )
            .as_bytes(),
        )
        .unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        let texto = extraer_texto_bytes(&bytes, "ushay").unwrap();
        assert!(
            texto.contains("EMPRESA PUBLICA MUNICIPAL DE SERVICIOS DE RASTRO"),
            "{texto}"
        );
        assert!(texto.contains("GERENTE GENERAL"), "{texto}");
        assert!(texto.contains("AMOR POR CUENCA EMURPLAG.jpg"), "{texto}");
        assert!(texto.contains("01-01-15"), "{texto}");
        // El RUC (13 dígitos) no es base64 válido: queda intacto.
        assert!(texto.contains("0160048390001"), "{texto}");
        assert!(!texto.contains("R0VSRU5URSBHRU5FUkFM"), "{texto}");
        assert!(
            !texto.contains("QU1PUiBQT1IgQ1VFTkNBIEVNVVJQTEFHLmpwZw=="),
            "{texto}"
        );
    }

    #[test]
    fn salida_del_ocr_se_limpia_de_marcadores() {
        let salida = "PAGINAS=2\n=== PAGINA 1 ===\nContrato de obra civil.\n=== PAGINA 2 ===\nGarantía de fiel cumplimiento.\n";
        let texto = limpiar_salida_ocr(salida).unwrap();
        assert_eq!(texto, "Contrato de obra civil.\nGarantía de fiel cumplimiento.");
        assert!(limpiar_salida_ocr("PAGINAS=0\n").is_none());
        assert!(limpiar_salida_ocr("SIN_MOTOR_OCR\n").is_some());
    }

    #[test]
    fn decodificar_tokens_no_toca_espanol_plano() {
        // Palabras ≥8 del alfabeto base64 cuya decodificación no es
        // UTF-8 imprimible (verificado): deben quedar verbatim.
        let frase = "La adjudicacion y la contratacion exigen cumplimiento de las estimaciones";
        assert_eq!(decodificar_tokens_base64(frase), frase);
    }

    #[test]
    fn resumen_basico_ignora_basura_base64() {
        let texto = "== proceso.xml ==\nMS4xNi4w \
            OTIzNjE2NjdhODYxNTMzOWYzYzkyOTRjNjQ4ODMwNTc= MA== MQ== \
            QU1PUiBQT1IgQ1VFTkNBIEVNVVJQTEFHLmpwZw== R0VSRU5URSBHRU5FUkFM.\n\n\
            == anexo.docx ==\n\
            La garantía de fiel cumplimiento será equivalente al diez por ciento (10%) \
            del monto total del contrato. \
            El plazo de entrega es de treinta días calendario desde la firma.";
        let analisis = resumen_basico(texto);
        assert!(
            !analisis.resumen.split_whitespace().any(token_parece_basura),
            "{}",
            analisis.resumen
        );
        assert!(!analisis.resumen.contains("=="), "{}", analisis.resumen);
        assert!(
            analisis.resumen.to_lowercase().contains("garantía"),
            "{}",
            analisis.resumen
        );
        assert!(
            analisis
                .puntos_clave
                .iter()
                .any(|s| s.to_lowercase().contains("garantía")),
            "{:?}",
            analisis.puntos_clave
        );
    }

    #[tokio::test]
    async fn analizar_pliego_completo_usa_ushay_y_contexto() {
        let dir = dir_temporal();
        let app_data = dir.path().join("app");
        let server = MockServer::start().await;
        montar_pliego_mocks(&server, true).await;
        let (_dir_sercop, cliente) = cliente_sercop_mock(&server);

        let analisis = analizar_pliego_en(
            &app_data,
            "SIE-HGLPS-2026-020-2038476",
            None,
            &cliente,
            &server.uri(),
            &server.uri(),
            None,
        )
        .await
        .unwrap();
        assert_eq!(analisis.modelo, "qwen3:4b");
        assert_eq!(analisis.resumen, "Resumen con contexto.");
        assert!(analisis.con_contexto_proceso);

        let recibidas = server.received_requests().await.unwrap();
        let chat = recibidas
            .iter()
            .find(|r| r.url.path() == "/api/chat")
            .expect("debe haber una petición al chat");
        let cuerpo = String::from_utf8_lossy(&chat.body).into_owned();
        assert!(
            cuerpo.contains("garantía de fiel cumplimiento"),
            "el prompt incluye el texto del USHAY descargado: {cuerpo}"
        );
        assert!(
            cuerpo.contains("ENTIDAD DE PRUEBA"),
            "el prompt incluye la entidad del record: {cuerpo}"
        );
        // Sin persistencia: nada quedó en el índice de análisis.
        assert!(listar(&app_data, DestinoAnalisis::Analisis).is_empty());
    }

    #[tokio::test]
    async fn analizar_pliego_sin_modelos_cae_a_extractivo_con_prefijo() {
        let dir = dir_temporal();
        let app_data = dir.path().join("app");
        let server = MockServer::start().await;
        montar_pliego_mocks(&server, false).await;
        let (_dir_sercop, cliente) = cliente_sercop_mock(&server);

        let analisis = analizar_pliego_en(
            &app_data,
            "SIE-HGLPS-2026-020-2038476",
            None,
            &cliente,
            &server.uri(),
            &server.uri(),
            None,
        )
        .await
        .unwrap();
        assert_eq!(analisis.modelo, "extractivo (sin IA)");
        assert!(analisis.con_contexto_proceso);
        assert!(!analisis.fundamento);
        assert!(
            analisis
                .resumen
                .starts_with("Proceso SIE-TEST-001: ENTIDAD DE PRUEBA"),
            "{}",
            analisis.resumen
        );
    }

    /// ZIP con una entrada de texto (anexo comprimido del SOCE en la prueba).
    fn zip_con_texto(nombre: &str, contenido: &str) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opciones = zip::write::SimpleFileOptions::default();
        zip.start_file(nombre, opciones).unwrap();
        zip.write_all(contenido.as_bytes()).unwrap();
        zip.finish().unwrap().into_inner()
    }

    /// HTML de tab de documentos con UNA fila de nombre dado (como el SOCE);
    /// incluye el código visible del proceso (la guarda de pertenencia
    /// rechaza el HTML de otro proceso).
    fn tab_con_documento(nombre: &str, token: &str) -> String {
        format!(
            "<fieldset id=cuadro><table border=0 width=100%><tr><td align=left>\
             <div class=\"frontal\" >Documentos Anexos</div></td>\
             <td align=right><div class=\"frontal\" >SIE-HGLPS-2026-020</div></td></tr></table>\
             <table width=\"100%\" border=\"0\"><tr><td width=\"100%\">\
             <div align=\"left\">{nombre}</div></td><td>\
             <a href='../PC/bajarArchivo.cpe?Archivo={token},' \
             onmouseover=\"return overlib('<strong>Fecha:</strong> 2026-12-10 15:00:01', ABOVE);\">\
             <img src='../img/bajar.gif' /></a></td></tr></table></fieldset>"
        )
    }

    /// Mocks de tab (un anexo), su descarga y el record; Ollama sin modelos.
    async fn montar_pliego_un_anexo(server: &MockServer, nombre: &str, cuerpo: Vec<u8>) {
        let tab = tab_con_documento(nombre, "TOKENPRUEBA");
        Mock::given(method("GET"))
            .and(path("/ProcesoContratacion/tab.php"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(tab, "text/html; charset=utf-8"))
            .mount(server)
            .await;
        Mock::given(method("GET"))
            .and(path("/ProcesoContratacion/compras/PC/bajarArchivo.cpe"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(cuerpo, "application/octet-stream"))
            .mount(server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/record"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(RECORD_JSON.to_string(), "application/json"),
            )
            .mount(server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "models": []
            })))
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn analizar_pliego_desempaqueta_anexo_numerico_y_no_afirma_ausencias() {
        let dir = dir_temporal();
        let app_data = dir.path().join("app");
        let server = MockServer::start().await;
        let interno = "El presupuesto referencial es USD 50000. \
             La garantía de fiel cumplimiento será del 5% del contrato. \
             El plazo de ejecución es de 45 días. La forma de pago es contra entrega. \
             Se aplicarán multas por atraso. La vigencia de la oferta es 60 días. \
             Criterios de evaluación: mejor valor por dinero y experiencia. \
             Cronograma con fechas por etapa. Certificación presupuestaria emitida. \
             Se exige experiencia mínima de 3 años, equipo mínimo, personal técnico, \
             apoyo tecnológico y vigencia tecnológica.";
        let cuerpo = zip_con_texto("TDR-Obligatorio.txt", interno);
        // Nombre NUMÉRICO sin extensión legible, como lo entrega el SERCOP.
        montar_pliego_un_anexo(&server, "8973862", cuerpo).await;
        let (_dir_sercop, cliente) = cliente_sercop_mock(&server);

        let analisis = analizar_pliego_en(
            &app_data,
            "SIE-HGLPS-2026-020-2038476",
            None,
            &cliente,
            &server.uri(),
            &server.uri(),
            None,
        )
        .await
        .expect("el anexo comprimido debe leerse");
        assert!(
            !analisis
                .hallazgos
                .iter()
                .any(|h| h.titulo.contains("Garantía de fiel cumplimiento no mencionada")),
            "{:?}",
            analisis.hallazgos
        );
        assert!(
            !analisis
                .hallazgos
                .iter()
                .any(|h| h.titulo == "Presupuesto referencial no mencionado"),
            "{:?}",
            analisis.hallazgos
        );
    }

    #[tokio::test]
    async fn analizar_pliego_sin_texto_legible_es_error_honesto() {
        let dir = dir_temporal();
        let app_data = dir.path().join("app");
        let server = MockServer::start().await;
        // PDF escaneado sin capa de texto (binario sin oraciones legibles).
        let cuerpo = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n1 0 obj\n<< /Type /Catalog >>\nendobj\n".to_vec();
        montar_pliego_un_anexo(&server, "escaneado.pdf", cuerpo).await;
        let (_dir_sercop, cliente) = cliente_sercop_mock(&server);

        let error = analizar_pliego_en(
            &app_data,
            "SIE-HGLPS-2026-020-2038476",
            None,
            &cliente,
            &server.uri(),
            &server.uri(),
            None,
        )
        .await
        .err()
        .expect("sin texto legible no debe haber análisis");
        assert_eq!(error.codigo, "SIN_TEXTO", "{error:?}");
    }

    // --- IA remota (OpenAI-compatible) -------------------------------------

    fn cfg_remota(server: &MockServer) -> IaRemotaConfig {
        IaRemotaConfig {
            base_url: server.uri(),
            api_key: "sk-fake-clave".to_string(),
            modelo: "modelo-remoto-x".to_string(),
        }
    }

    #[test]
    fn validar_ia_remota_reglas() {
        let ok = |base_url: &str| IaRemotaConfig {
            base_url: base_url.to_string(),
            api_key: "k".to_string(),
            modelo: "m".to_string(),
        };
        assert!(validar_ia_remota(&ok("https://api.example.com/v1")).is_ok());
        assert!(validar_ia_remota(&ok("http://127.0.0.1:1234/v1")).is_ok());
        assert!(validar_ia_remota(&ok("http://localhost:1234")).is_ok());
        // http fuera de loopback: rechazada.
        let err = validar_ia_remota(&ok("http://api.example.com/v1")).unwrap_err();
        assert_eq!(err.codigo, "IA_CONFIG_INVALIDA");
        // Clave/modelo vacíos y URL inválida: rechazados sin eco.
        let mut sin_clave = ok("https://api.example.com/v1");
        sin_clave.api_key = "  ".to_string();
        assert_eq!(
            validar_ia_remota(&sin_clave).unwrap_err().codigo,
            "IA_CONFIG_INVALIDA"
        );
        let mut sin_modelo = ok("https://api.example.com/v1");
        sin_modelo.modelo = String::new();
        assert!(validar_ia_remota(&sin_modelo).is_err());
        assert!(validar_ia_remota(&ok("no-es-url")).is_err());
        // Normaliza: trim + sin barra final.
        let normalizada = validar_ia_remota(&ok("  https://api.example.com/v1/  ")).unwrap();
        assert_eq!(normalizada.base_url, "https://api.example.com/v1");
    }

    #[tokio::test]
    async fn ia_remota_chat_ok_parsea_requisitos_y_comparacion() {
        let dir = dir_temporal();
        let (app_data, id) = sembrar_app(&dir);
        let server = MockServer::start().await;
        let contenido_ia = serde_json::json!({
            "resumen": "Resumen remoto.",
            "puntos_clave": ["Presupuesto USD 50000"],
            "riesgos": [],
            "plazos": [],
            "montos": [],
            "requisitos_minimos": ["Experiencia mínima de 3 años"],
            "aspectos_correctos": [" Garantía de fiel cumplimiento mencionada "],
            "contraste_documentos": ["Estudio de Mercado vs pliego: presupuesto difiere — Estudio $120,000.00, pliego $100,000.00 (20%)."],
            "hallazgos": [
                {"severidad": "grave", "titulo": "Anticipo sin garantía", "detalle": "Anticipo del 50% sin respaldo.", "evidencia": "anticipo del 50%", "referencia": "[P1] garantía de anticipo", "base_legal": "RGLOSNCP (pasaje P1)", "correccion": "Exigir garantía de anticipo."},
                {"severidad": "ALTA", "titulo": "Sin cronograma", "detalle": "No hay cronograma en el texto."},
                {"severidad": "leve", "titulo": "", "detalle": "sin título válido"}
            ],
            "comparacion_contrato": ["Ítem X: pliego $100 → contrato $90"]
        })
        .to_string();
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "choices": [{"message": {"content": contenido_ia}}]
            })))
            .mount(&server)
            .await;
        let cfg = cfg_remota(&server);

        let analisis = analizar_en(&app_data, &id, None, None, None, &server.uri(), Some(&cfg))
            .await
            .unwrap();
        assert_eq!(analisis.modelo, "modelo-remoto-x");
        assert_eq!(
            analisis.requisitos_minimos,
            vec!["Experiencia mínima de 3 años".to_string()]
        );
        assert_eq!(
            analisis.comparacion_contrato,
            vec!["Ítem X: pliego $100 → contrato $90".to_string()]
        );
        // Hallazgos del modelo: severidad normalizada, sin-título fuera.
        assert_eq!(analisis.hallazgos.len(), 2, "{:?}", analisis.hallazgos);
        assert_eq!(analisis.hallazgos[0].severidad, "grave");
        assert_eq!(analisis.hallazgos[0].titulo, "Anticipo sin garantía");
        assert_eq!(
            analisis.hallazgos[0].evidencia.as_deref(),
            Some("anticipo del 50%")
        );
        assert_eq!(
            analisis.hallazgos[0].base_legal.as_deref(),
            Some("RGLOSNCP (pasaje P1)")
        );
        assert_eq!(
            analisis.hallazgos[0].correccion.as_deref(),
            Some("Exigir garantía de anticipo.")
        );
        assert_eq!(analisis.hallazgos[1].severidad, "medio");
        assert_eq!(analisis.veredicto, "CON ERRORES GRAVES");
        assert_eq!(
            analisis.aspectos_correctos,
            vec!["Garantía de fiel cumplimiento mencionada".to_string()]
        );
        assert_eq!(
            analisis.contraste_documentos,
            vec![
                "Estudio de Mercado vs pliego: presupuesto difiere — Estudio $120,000.00, pliego $100,000.00 (20%)."
                    .to_string()
            ]
        );
        let recibidas = server.received_requests().await.unwrap();
        let chat = recibidas
            .iter()
            .find(|r| r.url.path() == "/chat/completions")
            .expect("debe haber POST al chat remoto");
        let auth = chat
            .headers
            .get("authorization")
            .expect("header Authorization presente");
        assert!(auth.to_str().unwrap().starts_with("Bearer "), "{auth:?}");
    }

    #[tokio::test]
    async fn ia_remota_401_error_sin_filtrar_clave() {
        let dir = dir_temporal();
        let (app_data, id) = sembrar_app(&dir);
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        let cfg = cfg_remota(&server);
        let err = analizar_en(&app_data, &id, None, None, None, &server.uri(), Some(&cfg))
            .await
            .unwrap_err();
        assert_eq!(err.codigo, "IA_REMOTA_ERROR");
        assert!(
            !err.mensaje.contains("sk-fake-clave"),
            "el error jamás debe contener la clave: {}",
            err.mensaje
        );
    }

    #[tokio::test]
    async fn probar_ia_remota_models_y_fallback_chat() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/models"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [{"id": "a"}, {"id": "b"}, {"id": "c"}]
            })))
            .mount(&server)
            .await;
        let cfg = cfg_remota(&server);
        let mensaje = probar_ia_remota(&cfg).await.unwrap();
        assert_eq!(mensaje, "Conexión correcta: 3 modelos disponibles.");

        let server2 = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/models"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server2)
            .await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "choices": [{"message": {"content": "pong"}}]
            })))
            .mount(&server2)
            .await;
        let cfg2 = cfg_remota(&server2);
        let mensaje2 = probar_ia_remota(&cfg2).await.unwrap();
        assert_eq!(mensaje2, "Conexión correcta por chat.");

        // Config inválida (clave vacía): error de configuración sin red.
        let mut mala = cfg_remota(&server2);
        mala.api_key = " ".to_string();
        let err = probar_ia_remota(&mala).await.unwrap_err();
        assert_eq!(err.codigo, "IA_CONFIG_INVALIDA");
    }

    #[test]
    fn requisitos_basicos_extractivos() {
        let texto = "Objeto: limpieza hospitalaria. Se exige experiencia mínima de 3 años en limpieza hospitalaria y título de tercer nivel en administración. El patrimonio mínimo requerido es de USD 5000. Sin requisitos aquí.";
        let reqs = requisitos_basicos(texto);
        assert!(
            reqs.iter()
                .any(|r| r.to_lowercase().contains("experiencia")),
            "{reqs:?}"
        );
        assert!(
            reqs.iter().any(|r| r.to_lowercase().contains("patrimonio")),
            "{reqs:?}"
        );
        let basico = resumen_basico(texto);
        assert_eq!(basico.modelo, "extractivo (sin IA)");
        assert!(!basico.requisitos_minimos.is_empty());
        assert!(basico.comparacion_contrato.is_empty());
    }
}
