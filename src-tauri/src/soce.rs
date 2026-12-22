//! Documentos anexos públicos del SOCE (portal transaccional).
//!
//! Verificado en vivo el 2026-12-15: la pestaña de documentos
//! `ProcesoContratacion/tab.php?tab=6&id={FULL_CODE}` devuelve solo el
//! encabezado truncado (falta contexto de sesión), pero con el ID NUMÉRICO
//! del proceso y coma final (`id=2038476%2C`) responde públicamente la
//! tabla completa «Documentos Anexos» (~30 KB, sin sesión). Cada fila
//! trae un ancla `../PC/bajarArchivo.cpe?Archivo={TOKEN},` cuyo token se
//! resuelve contra la base pública del portal.
//!
//! Estructura real de la página (muestra guardada y fixture en
//! `tests/fixtures/soce_tab_documentos.html`):
//! - Grupo/categoría: `<table id="rounded-corner"><tr><th> Archivo Pliego
//!   USHAY </th></tr></table>` (también «Archivo opcional» o «Resolución
//!   de Aprobación de Pliegos»), seguido de una tabla con columnas
//!   «Descripción del Archivo» | «Descargar Archivo».
//! - Nombre: la celda `<td><div align="left">\n NOMBRE \n</div></td>`
//!   inmediatamente anterior al ancla de descarga.
//! - Ancla: `<a href='../PC/bajarArchivo.cpe?Archivo={TOKEN},'
//!   onmouseover="return overlib('<strong>Razón Social:</strong> …<br>
//!   <strong>Usuario:</strong> …<br><strong>Fecha:</strong>
//!   2026-12-10 15:00:01', ABOVE, …"><img …></a>`.
//!
//! El parser es escaneo manual (sin regex): por cada ancla usa el segmento
//! comprendido entre el cierre del ancla anterior y el inicio de este; la
//! categoría es el último `<th>` de grupo (no de columna) del segmento, el
//! nombre es el último `<div align="left">…</div>` no vacío del segmento y
//! los datos del tooltip se buscan tras `Social:</strong>`,
//! `Usuario:</strong>` y `Fecha:</strong>` dentro del propio `<a>` (sin
//! depender de la acentuación de «Razón»).

use std::collections::HashSet;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::commands::CommandError;

/// Base pública del portal SOCE (rutas `ProcesoContratacion/…` y `PC/…`).
pub const BASE_PROD: &str = "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras";
/// Raíz del host SOCE (solo scheme+host), para reescribir URLs de descarga.
pub(crate) const HOST_BASE_PROD: &str = "https://www.compraspublicas.gob.ec";
/// Host único permitido para redirects (mismo criterio que el cliente SERCOP).
const HOST_SOCE: &str = "www.compraspublicas.gob.ec";
/// UA de navegador: el portal sirve la página pública completa a clientes
/// tipo navegador (verificado en vivo).
const USER_AGENT_SOCE: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36";
const TIMEOUT_HTTP: Duration = Duration::from_secs(20);
/// Timeout de descarga de archivos (binarios, hasta 25 MiB).
const TIMEOUT_DESCARGA: Duration = Duration::from_secs(30);
/// Máximo de documentos devueltos por proceso.
const MAX_DOCUMENTOS: usize = 100;
/// Máximo de preguntas/respuestas agregadas por proceso (todas las páginas).
const MAX_PREGUNTAS: usize = 500;
/// Máximo de páginas de preguntas seguidas (incluida la primera).
const MAX_PAGINAS_PREGUNTAS: usize = 20;
/// Tope de descarga de un archivo anexo: 25 MiB (como los adjuntos locales).
const MAX_BYTES_DESCARGA: usize = 25 * 1024 * 1024;

/// Documento anexado en el SOCE tal como se muestra en la pestaña pública
/// «Documentos Anexos». Espejo del tipo TS `DocumentoSorce`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentoSorce {
    pub nombre: String,
    pub categoria: Option<String>,
    pub fecha: Option<String>,
    pub subido_por: Option<String>,
    pub razon_social: Option<String>,
    pub url: String,
}

/// Archivo relacionado de una pregunta (ancla `bajarArchivo.cpe` del SOCE
/// o nombre plano sin enlace). Espejo del tipo TS `ArchivoPregunta`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchivoPregunta {
    pub nombre: String,
    pub url: Option<String>,
}

/// Una pregunta/respuesta pública del SOCE. Espejo del tipo TS
/// `PreguntaRespuesta`. `fecha_pregunta`/`fecha_respuesta` vienen
/// normalizadas `AAAA-MM-DDTHH:mm:ss` cuando se pudieron leer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreguntaRespuesta {
    pub pregunta: String,
    pub respuesta: Option<String>,
    pub fecha_pregunta: Option<String>,
    pub fecha_respuesta: Option<String>,
    pub archivos: Vec<ArchivoPregunta>,
}

/// ID numérico del proceso para las rutas SOCE: último segmento tras `-`
/// si es todo dígitos ASCII (p. ej. `SIE-HGLPS-2026-020-2038476` →
/// `2038476`; `CE-20260002969199-2455` → `2455`). Un código ya numérico
/// se devuelve tal cual. Recorta espacios extremos primero.
pub fn id_numerico(codigo: &str) -> Option<String> {
    let limpio = codigo.trim();
    if limpio.is_empty() {
        return None;
    }
    let ultimo = limpio.rsplit('-').next().unwrap_or(limpio);
    if !ultimo.is_empty() && ultimo.bytes().all(|b| b.is_ascii_digit()) {
        Some(ultimo.to_string())
    } else {
        None
    }
}

fn error_generico() -> CommandError {
    CommandError {
        codigo: "SOCE_ERROR".to_string(),
        mensaje: "No se pudieron obtener los documentos del SOCE.".to_string(),
    }
}

fn error_descarga() -> CommandError {
    CommandError {
        codigo: "SOCE_ERROR".to_string(),
        mensaje: "No se pudo descargar el documento del SOCE.".to_string(),
    }
}

fn error_muy_grande_descarga() -> CommandError {
    CommandError {
        codigo: "TOO_LARGE_FILE".to_string(),
        mensaje: "El archivo supera el máximo de 25 MB.".to_string(),
    }
}

/// Base del código para la guarda de pertenencia: el código completo sin el
/// último segmento si ese segmento es todo dígitos (p. ej.
/// `SIE-HGLPS-2026-020-2038476` → `SIE-HGLPS-2026-020`; si no hay sufijo
/// numérico, el código completo). El encabezado SOCE muestra el código del
/// proceso sin el ID de solicompra numérico, así que la base es lo que debe
/// aparecer literalmente en el HTML devuelto.
fn base_codigo(codigo: &str) -> String {
    let limpio = codigo.trim();
    if let Some(pos) = limpio.rfind('-') {
        let ultimo = &limpio[pos + 1..];
        if !ultimo.is_empty() && ultimo.bytes().all(|b| b.is_ascii_digit()) {
            return limpio[..pos].to_string();
        }
    }
    limpio.to_string()
}

/// ¿El código es de catálogo electrónico? (`CE-…`, sin importar caso ni
/// espacios extremos). Estos procesos no existen como pestañas SOCE.
fn es_codigo_catalogo(codigo: &str) -> bool {
    codigo
        .trim()
        .get(..3)
        .is_some_and(|prefijo| prefijo.eq_ignore_ascii_case("ce-"))
}

/// Guarda de pertenencia: el HTML pertenece al proceso si contiene la base
/// de su código. El ID numérico derivado NO siempre es el `id` global de
/// solicompra (colisiones históricas), así que sin esta comprobación se
/// podrían mostrar documentos/preguntas de OTRO proceso.
fn html_pertenece_a(html: &str, codigo: &str) -> bool {
    let base = base_codigo(codigo);
    !base.is_empty() && html.contains(&base)
}

/// Cliente HTTP del SOCE: UA de navegador, solo-https según la base
/// (http solo en tests con mock), redirects acotados al mismo host.
fn construir_cliente(
    host: &str,
    solo_https: bool,
    timeout: Duration,
) -> Result<reqwest::Client, CommandError> {
    let host_redirect = host.to_string();
    reqwest::Client::builder()
        .timeout(timeout)
        .user_agent(USER_AGENT_SOCE)
        .https_only(solo_https)
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if crate::sercop::redirect_permitido(
                attempt.url(),
                &host_redirect,
                solo_https,
                attempt.previous().len(),
            ) {
                attempt.follow()
            } else {
                attempt.error("redirect no permitido")
            }
        }))
        .build()
        .map_err(|_| error_generico())
}

/// Falla interna de una descarga acotada: distingue el tope de tamaño del
/// resto para mapear cada llamada a su error genérico correspondiente.
enum FallaDescarga {
    Generica,
    MuyGrande,
}

/// Lectura del cuerpo de una respuesta ya recibida, por chunks con tope
/// acumulativo abortable. No-2xx ⇒ `Generica`.
async fn leer_cuerpo(
    mut respuesta: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, FallaDescarga> {
    if !respuesta.status().is_success() {
        return Err(FallaDescarga::Generica);
    }
    if let Some(largo) = respuesta.content_length() {
        if largo as usize > max_bytes {
            return Err(FallaDescarga::MuyGrande);
        }
    }
    let mut acumulado: Vec<u8> = Vec::new();
    loop {
        match respuesta.chunk().await {
            Ok(Some(chunk)) => {
                if acumulado.len() + chunk.len() > max_bytes {
                    return Err(FallaDescarga::MuyGrande);
                }
                acumulado.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(_) => return Err(FallaDescarga::Generica),
        }
    }
    Ok(acumulado)
}

/// GET con lectura por chunks y tope acumulativo abortable (un servidor
/// hostil no puede forzar una descarga sin techo). No-2xx/red ⇒ `Generica`.
async fn descargar_cuerpo(
    http: &reqwest::Client,
    url: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, FallaDescarga> {
    let respuesta = http
        .get(url)
        .send()
        .await
        .map_err(|_| FallaDescarga::Generica)?;
    leer_cuerpo(respuesta, max_bytes).await
}

/// POST urlencoded (formulario) con el mismo tope de lectura. Devuelve el
/// cuerpo y, si el servidor lo trae, el header `X-JSON` (el mecanismo
/// Prototype de `interfazWeb.php`: el cuerpo viaja casi vacío y el JSON
/// real va en ese header, envuelto en paréntesis). `cookie` es el header
/// de sesión ya armado (vacío ⇒ sin header).
async fn post_form_cuerpo(
    http: &reqwest::Client,
    url: &str,
    pares: &[(String, String)],
    cookie: &str,
    max_bytes: usize,
) -> Result<(Vec<u8>, Option<String>), FallaDescarga> {
    let mut solicitud = http
        .post(url)
        .header("x-requested-with", "XMLHttpRequest")
        .form(pares);
    if !cookie.is_empty() {
        solicitud = solicitud.header(reqwest::header::COOKIE, cookie);
    }
    let respuesta = solicitud
        .send()
        .await
        .map_err(|_| FallaDescarga::Generica)?;
    // Bytes crudos + lossy: el portal puede meter UTF-8 (tildes en
    // razones sociales/objetos) en el header, y `to_str()` rechaza todo
    // valor con bytes >127 perdiendo el payload entero.
    let x_json = respuesta
        .headers()
        .get("x-json")
        .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned());
    let cuerpo = leer_cuerpo(respuesta, max_bytes).await?;
    Ok((cuerpo, x_json))
}

/// «Ceba» la sesión del portal: GET a la página del formulario y recoge
/// sus cookies `Set-Cookie` (último valor por nombre, nombres saneados)
/// como header `Cookie` para el POST siguiente. Este cliente no tiene
/// cookie-store (feature no habilitada), así que la sesión se reenvía a
/// mano SOLO al mismo host base. Best-effort: cualquier falla ⇒ `""` y el
/// POST igual se intenta (en tests el mock no setea cookies).
async fn primar_sesion(http: &reqwest::Client, url_formulario: &str) -> String {
    let Ok(respuesta) = http.get(url_formulario).send().await else {
        return String::new();
    };
    cookies_de_headers(respuesta.headers())
}

/// Arma el header `Cookie` desde los `Set-Cookie` de una respuesta:
/// último valor por nombre, nombres saneados, sin valores con `;`/saltos.
fn cookies_de_headers(headers: &reqwest::header::HeaderMap) -> String {
    let mut jar: Vec<(String, String)> = Vec::new();
    for valor in headers.get_all(reqwest::header::SET_COOKIE).iter() {
        let Ok(texto) = valor.to_str() else {
            continue;
        };
        let par = texto.split(';').next().unwrap_or("");
        let Some((nombre, valor)) = par.split_once('=') else {
            continue;
        };
        let nombre = nombre.trim();
        let valor = valor.trim();
        if nombre.is_empty()
            || valor.len() > 1024
            || !nombre
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            || valor.bytes().any(|b| b == b';' || b == b'\r' || b == b'\n')
        {
            continue;
        }
        if let Some(slot) = jar.iter_mut().find(|(n, _)| n == nombre) {
            slot.1 = valor.to_string();
        } else {
            jar.push((nombre.to_string(), valor.to_string()));
        }
    }
    if jar.is_empty() {
        return String::new();
    }
    let cookie = jar
        .iter()
        .map(|(n, v)| format!("{n}={v}"))
        .collect::<Vec<_>>()
        .join("; ");
    if cookie.len() > 4096 {
        String::new()
    } else {
        cookie
    }
}

/// Extrae el valor de un input oculto `csrf_token` del HTML del
/// formulario de búsqueda de procesos (si la página lo trae).
fn csrf_de_html(html: &str) -> Option<String> {
    let bajo = html.to_lowercase();
    let pos = bajo.find("csrf_token")?;
    let resto = &html[pos..];
    let pos_valor = resto.to_lowercase().find("value=")?;
    let tras = resto[pos_valor + "value=".len()..].trim_start();
    let tras = tras
        .strip_prefix('"')
        .or_else(|| tras.strip_prefix('\''))
        .unwrap_or(tras);
    let fin = tras
        .find(|c: char| c == '"' || c == '\'' || c == '>' || c.is_whitespace())
        .unwrap_or(tras.len());
    let valor = tras[..fin].trim();
    if valor.is_empty() {
        None
    } else {
        Some(valor.to_string())
    }
}

/// Ceba la sesión para el buscador de procesos (PC): GET a
/// `PC/buscarProceso.cpe?sg=1` recogiendo cookies (mismo criterio que
/// [`primar_sesion`]) y el `csrf_token` oculto si la página lo trae.
/// Best-effort en cookies; el cuerpo solo se lee para el csrf.
async fn primar_sesion_pc(
    http: &reqwest::Client,
    url_formulario: &str,
) -> (String, Option<String>) {
    let Ok(respuesta) = http.get(url_formulario).send().await else {
        return (String::new(), None);
    };
    let cookie = cookies_de_headers(respuesta.headers());
    let cuerpo = leer_cuerpo(respuesta, crate::sercop::MAX_BYTES_PROD)
        .await
        .unwrap_or_default();
    let csrf = csrf_de_html(&bytes_a_texto(cuerpo));
    (cookie, csrf)
}

/// Fila mínima del buscador de procesos (PC) para resolver el token de
/// solicompra desde el código visible. Claves cortas de la respuesta
/// `interfazWeb.php` (`SolicitudCompra/buscarProcesoxEntidad`):
/// `c` código visible (sin sufijo de solicompra), `i` token opaco de
/// `idSoliCompra`, `v` versión, `g` estado en texto, `p` presupuesto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilaPc {
    pub codigo: String,
    pub token: String,
    pub estado: Option<String>,
    pub presupuesto: Option<f64>,
    pub version: Option<String>,
}

/// Parsea las filas PC desde el payload `X-JSON` (JSON envuelto en
/// paréntesis externos, que se retiran UNA sola vez) o desde el cuerpo
/// como respaldo. Acepta el arreglo directo y, por tolerancia, un objeto
/// con `data`/`aaData`. Filas sin código o sin token se saltan; el token
/// queda verbatim pero sin la coma final de las URLs del portal.
pub fn parsear_filas_pc(payload: &str) -> Vec<FilaPc> {
    let limpio = payload
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')')
        .trim();
    let Ok(valor) = serde_json::from_str::<serde_json::Value>(limpio) else {
        return Vec::new();
    };
    let filas: Option<&Vec<serde_json::Value>> = match &valor {
        serde_json::Value::Array(arr) => Some(arr),
        _ => valor
            .get("data")
            .or_else(|| valor.get("aaData"))
            .and_then(|v| v.as_array()),
    };
    let Some(filas) = filas else {
        return Vec::new();
    };
    let mut salida: Vec<FilaPc> = Vec::new();
    for fila in filas {
        let (Some(codigo), Some(token_crudo)) =
            (texto_campo_json(fila, "c"), texto_campo_json(fila, "i"))
        else {
            continue;
        };
        let token = token_crudo.trim().trim_end_matches(',').trim().to_string();
        if token.is_empty() {
            continue;
        }
        salida.push(FilaPc {
            codigo,
            token,
            estado: texto_campo_json(fila, "g"),
            presupuesto: numero_campo_json(fila, "p"),
            version: texto_campo_json(fila, "v"),
        });
        if salida.len() >= 500 {
            break;
        }
    }
    salida
}

/// Caché en proceso código-visible → token resuelto (acotada: al superar
/// 256 entradas se limpia entera antes de insertar).
fn cache_tokens_pc() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn token_en_cache(visible: &str) -> Option<String> {
    let clave = visible.trim().to_uppercase();
    cache_tokens_pc().lock().ok()?.get(&clave).cloned()
}

fn guardar_token_cache(visible: &str, token: &str) {
    let clave = visible.trim().to_uppercase();
    if let Ok(mut mapa) = cache_tokens_pc().lock() {
        if mapa.len() > 256 {
            mapa.clear();
        }
        mapa.insert(clave, token.to_string());
    }
}

/// Ventana amplia del buscador PC para códigos (los repos usan ~1 año;
/// aquí ~3 años para no perder procesos cerrados antiguos — el portal
/// acepta rangos mayores que su límite de UI de 6 meses).
fn ventana_fechas_pc() -> (String, String) {
    let hoy = chrono::Utc::now().date_naive();
    let inicio = hoy - chrono::TimeDelta::days(1095);
    (
        inicio.format("%Y-%m-%d").to_string(),
        hoy.format("%Y-%m-%d").to_string(),
    )
}

/// POST al buscador PC por código exacto con UN tipo de compra dado;
/// devuelve las filas parseadas. El `count` previo (como hace la página)
/// es best-effort: si falla no se aborta, mandan las filas.
async fn buscar_filas_pc_codigo(
    http: &reqwest::Client,
    base_limpia: &str,
    cookie: &str,
    csrf: Option<&str>,
    codigo_visible: &str,
    tipo_compra: &str,
) -> Result<Vec<FilaPc>, CommandError> {
    let (f_inicio, f_fin) = ventana_fechas_pc();
    let url = format!("{base_limpia}/servicio/interfazWeb.php");
    let pares_base = |accion: &str| -> Vec<(String, String)> {
        let mut pares: Vec<(String, String)> = vec![
            ("__class".to_string(), "SolicitudCompra".to_string()),
            ("__action".to_string(), accion.to_string()),
            ("txtPalabrasClaves".to_string(), String::new()),
            ("txtEntidadContratante".to_string(), String::new()),
            ("cmbEntidad".to_string(), String::new()),
            ("txtCodigoTipoCompra".to_string(), tipo_compra.to_string()),
            ("txtCodigoProceso".to_string(), codigo_visible.to_string()),
            ("f_inicio".to_string(), f_inicio.clone()),
            ("f_fin".to_string(), f_fin.clone()),
            ("estado".to_string(), String::new()),
            ("trx".to_string(), String::new()),
            ("count".to_string(), String::new()),
            ("paginaActual".to_string(), "0".to_string()),
        ];
        if let Some(csrf) = csrf {
            pares.push(("csrf_token".to_string(), csrf.to_string()));
        }
        pares
    };
    // Conteo previo best-effort (mismo orden que la página pública).
    let _ = post_form_cuerpo(
        http,
        &url,
        &pares_base("buscarProcesoxEntidadCount"),
        cookie,
        crate::sercop::MAX_BYTES_PROD,
    )
    .await;
    let (cuerpo, x_json) = post_form_cuerpo(
        http,
        &url,
        &pares_base("buscarProcesoxEntidad"),
        cookie,
        crate::sercop::MAX_BYTES_PROD,
    )
    .await
    .map_err(|_| error_busqueda_soce())?;
    let payload = match &x_json {
        Some(x) if !x.trim().is_empty() => x.clone(),
        _ => bytes_a_texto(cuerpo),
    };
    if payload.trim().is_empty() {
        // Respuesta de desafío (sesión/captcha): el llamador re-ceba una vez.
        return Err(error_busqueda_soce());
    }
    Ok(parsear_filas_pc(&payload))
}

/// Resuelve el token PC de un código visible con una sesión ya cebada:
/// prueba tipo de compra `""` y, para códigos `SIE-`, también `386`
/// (tipo numérico de Subasta Inversa en el portal; confirmado en las
/// filas vivas `t=386`). Devuelve el token de la fila cuyo `c` coincide
/// exacto (sin importar caso).
async fn resolver_con_sesion(
    http: &reqwest::Client,
    base_limpia: &str,
    cookie: &str,
    csrf: Option<&str>,
    codigo_visible: &str,
) -> Result<Option<String>, CommandError> {
    let mut tipos: Vec<&str> = vec![""];
    if codigo_visible
        .get(..4)
        .is_some_and(|p| p.eq_ignore_ascii_case("SIE-"))
    {
        tipos.push("386");
    }
    for tipo in tipos {
        let filas =
            buscar_filas_pc_codigo(http, base_limpia, cookie, csrf, codigo_visible, tipo).await?;
        if let Some(fila) = filas
            .iter()
            .find(|f| f.codigo.trim().eq_ignore_ascii_case(codigo_visible))
        {
            return Ok(Some(fila.token.clone()));
        }
    }
    Ok(None)
}

/// Resuelve el token (`idSoliCompra`) de un código visible vía el
/// buscador público de procesos del portal, con caché en proceso por
/// código visible. Re-ceba la sesión y reintenta una vez ante
/// vacío/desafío. Errores genéricos del SOCE.
pub(crate) async fn resolver_token_con(
    http: &reqwest::Client,
    base_limpia: &str,
    codigo_visible: &str,
) -> Result<Option<String>, CommandError> {
    let visible = base_codigo(codigo_visible);
    if let Some(token) = token_en_cache(&visible) {
        return Ok(Some(token));
    }
    let mut ultimo_error: Option<CommandError> = None;
    for _intento in 0..2 {
        let (cookie, csrf) =
            primar_sesion_pc(http, &format!("{base_limpia}/PC/buscarProceso.cpe?sg=1")).await;
        match resolver_con_sesion(http, base_limpia, &cookie, csrf.as_deref(), &visible).await {
            Ok(Some(token)) => {
                guardar_token_cache(&visible, &token);
                return Ok(Some(token));
            }
            Ok(None) => ultimo_error = None,
            Err(e) => ultimo_error = Some(e),
        }
    }
    match ultimo_error {
        Some(e) => Err(e),
        None => Ok(None),
    }
}

/// Como [`resolver_token_con`] construyendo el cliente desde `base`.
// Variante testeable del resolver (el flujo productivo usa `_con` con el
// cliente ya construido para compartir sesión entre candidatos).
#[allow(dead_code)]
pub(crate) async fn resolver_token_en(
    base: &str,
    codigo_visible: &str,
) -> Result<Option<String>, CommandError> {
    let (http, base_limpia) = cliente_para_base(base, TIMEOUT_DESCARGA)?;
    resolver_token_con(&http, &base_limpia, codigo_visible).await
}

fn error_busqueda_soce() -> CommandError {
    CommandError {
        codigo: "SOCE_ERROR".to_string(),
        mensaje: "No se pudo buscar en el SOCE. Inténtalo de nuevo.".to_string(),
    }
}

/// Cliente + base limpia para las búsquedas SOCE (IC/NCO), con el error
/// genérico propio de búsqueda.
fn cliente_para_base(
    base: &str,
    timeout: Duration,
) -> Result<(reqwest::Client, String), CommandError> {
    let base_limpia = base.trim_end_matches('/').to_string();
    let url_base = reqwest::Url::parse(&base_limpia).map_err(|_| error_busqueda_soce())?;
    let host = url_base
        .host_str()
        .map(|h| h.to_string())
        .unwrap_or_else(|| HOST_SOCE.to_string());
    let solo_https = url_base.scheme() == "https";
    let http = construir_cliente(&host, solo_https, timeout).map_err(|_| error_busqueda_soce())?;
    Ok((http, base_limpia))
}

/// Bytes a texto: UTF-8 si viene así; si no, Latin-1 byte a byte (la
/// muestra viva llega en UTF-8, pero así jamás se pierden las acentuadas).
fn bytes_a_texto(bytes: Vec<u8>) -> String {
    match String::from_utf8(bytes) {
        Ok(texto) => texto,
        Err(e) => e.into_bytes().iter().map(|&b| b as char).collect(),
    }
}

/// GET de una página HTML (documentos/preguntas) con el tope de 5 MB de
/// producción y errores genéricos del SOCE.
async fn fetch_html(http: &reqwest::Client, url: &str) -> Result<String, CommandError> {
    match descargar_cuerpo(http, url, crate::sercop::MAX_BYTES_PROD).await {
        Ok(bytes) => Ok(bytes_a_texto(bytes)),
        Err(_) => Err(error_generico()),
    }
}

/// ¿La URL es https del host único del SOCE? (validación de URLs de
/// descarga y de páginas siguientes venidas del HTML del servidor).
fn url_soce_permitida(url: &str) -> bool {
    match reqwest::Url::parse(url) {
        Ok(u) => {
            u.scheme() == "https"
                && u.host_str()
                    .is_some_and(|h| h.eq_ignore_ascii_case(HOST_SOCE))
        }
        Err(_) => false,
    }
}

/// Reescribe scheme+host+puerto de `url` con los de `base`, conservando
/// path y query (las URLs del parser apuntan a producción; en tests el
/// mock hace de espejo). `None` si alguna de las dos no parsea.
fn reescribir_a_base(base: &str, url: &str) -> Option<String> {
    let base_url = reqwest::Url::parse(base.trim_end_matches('/')).ok()?;
    let mut destino = reqwest::Url::parse(url).ok()?;
    destino.set_scheme(base_url.scheme()).ok()?;
    destino.set_host(base_url.host_str()).ok()?;
    destino.set_port(base_url.port()).ok()?;
    Some(destino.to_string())
}

/// Obtiene los documentos anexos públicos del SOCE para un código de
/// proceso (deriva el ID numérico internamente). Errores genéricos en
/// español: jamás se reenvían URLs ni detalles de red.
pub async fn documentos_soce(codigo: &str) -> Result<Vec<DocumentoSorce>, CommandError> {
    documentos_soce_en(BASE_PROD, codigo).await
}

/// Como [`documentos_soce`] pero con base configurable (tests con mock).
/// Petición: `GET {base}/ProcesoContratacion/tab.php?tab=6&id={id},` con
/// la coma codificada (`%2C`) vía `query_pairs` de reqwest. Solo-https en
/// producción (http solo si la base de test lo es), redirects acotados al
/// mismo host y tope de 5 MB con lectura por chunks abortable.
pub(crate) async fn documentos_soce_en(
    base: &str,
    codigo: &str,
) -> Result<Vec<DocumentoSorce>, CommandError> {
    // Catálogo electrónico (`CE-…`): no tiene pestaña de documentos en el
    // SOCE y derivar su ID numérico puede resolver a OTRO proceso; jamás
    // se pide nada a la red para estos códigos.
    if es_codigo_catalogo(codigo) {
        return Ok(Vec::new());
    }
    // Sin pre-gate por longitud del sufijo: el portal sirve la pestaña
    // públicamente (verificado en vivo, sin sesión) y la guarda de
    // pertenencia de abajo rechaza el HTML de otro proceso cuando el
    // sufijo corto no es el ID global (p. ej. `21126` → CNT 2009).
    let id = id_numerico(codigo).ok_or_else(|| CommandError {
        codigo: "INVALID_CODE".to_string(),
        mensaje: "No se pudo obtener el código numérico del proceso.".to_string(),
    })?;
    let base_limpia = base.trim_end_matches('/');
    let url_base = reqwest::Url::parse(base_limpia).map_err(|_| error_generico())?;
    let host = url_base
        .host_str()
        .map(|h| h.to_string())
        .unwrap_or_else(|| HOST_SOCE.to_string());
    let solo_https = url_base.scheme() == "https";
    let http = construir_cliente(&host, solo_https, TIMEOUT_HTTP)?;

    // Candidato 1: el sufijo numérico derivado (histórico). Si la guarda
    // de pertenencia pasa, ese resultado manda (aunque la lista sea
    // vacía: proceso sin anexos). Candidato 2: el token verdadero del
    // buscador PC resuelto por código visible, cuando el sufijo no
    // pertenece a este proceso (p. ej. `2728` de HPDA abre SRI 2008).
    if let Some(docs) = documentos_con_token(&http, base_limpia, &id, codigo).await? {
        return Ok(docs);
    }
    if let Ok(Some(token)) = resolver_token_con(&http, base_limpia, codigo).await {
        if token != id {
            if let Some(docs) = documentos_con_token(&http, base_limpia, &token, codigo).await? {
                return Ok(docs);
            }
        }
    }
    Ok(Vec::new())
}

/// Documentos anexos de una necesidad de contratación (NIC/NC) desde su
/// página pública de detalle (`NCORegistroDetalle.cpe`): la tabla
/// «Documentos Anexos» enlaza cada archivo por
/// `ExeGENBajarArchivoGeneral.cpe?Archivo=…&idPath=…`.
pub async fn documentos_necesidad(url: &str) -> Result<Vec<DocumentoSorce>, CommandError> {
    documentos_necesidad_en(BASE_PROD, url).await
}

/// Como [`documentos_necesidad`] pero con base configurable (tests con mock).
/// Solo acepta URLs del host del SOCE.
pub(crate) async fn documentos_necesidad_en(
    base: &str,
    url: &str,
) -> Result<Vec<DocumentoSorce>, CommandError> {
    let base_limpia = base.trim_end_matches('/');
    let url_base = reqwest::Url::parse(base_limpia).map_err(|_| error_generico())?;
    let host = url_base
        .host_str()
        .map(|h| h.to_string())
        .unwrap_or_else(|| HOST_SOCE.to_string());
    let pedida = reqwest::Url::parse(url).map_err(|_| error_generico())?;
    if pedida.host_str() != Some(host.as_str()) {
        return Err(error_generico());
    }
    let solo_https = url_base.scheme() == "https";
    let http = construir_cliente(&host, solo_https, TIMEOUT_HTTP)?;
    let html = fetch_html(&http, url).await?;
    Ok(parsear_documentos_necesidad(&html, base_limpia))
}

/// Sanea el título de un anexo: corta en el tooltip del enlace («Razón
/// Social», «Usuario:», «Fecha:») o en la cabecera de columnas, y lo acota
/// a 120 caracteres.
fn sanear_titulo_anexo(titulo: &str) -> String {
    let mut t = titulo.to_string();
    for marca in [
        "Razón Social",
        "Razon Social",
        "Usuario:",
        "Fecha:",
        "Descripción del Archivo",
        "Descripcion del Archivo",
    ] {
        if let Some(pos) = t.find(marca) {
            t.truncate(pos);
        }
    }
    t.trim()
        .trim_end_matches([',', ';', ':'])
        .trim()
        .chars()
        .take(120)
        .collect()
}

/// Parsea la tabla «Documentos Anexos» de la página pública de una necesidad
/// (NIC/NC). Cada ancla `ExeGENBajarArchivoGeneral.cpe?Archivo=…` genera un
/// documento: nombre = último `<th>` de la tabla (título del grupo),
/// categoría = último `<td>` previo (p. ej. «etapa preparatoria») y fecha /
/// usuario / razón social del tooltip `overlib`. Deduplica por URL.
pub fn parsear_documentos_necesidad(html: &str, base: &str) -> Vec<DocumentoSorce> {
    const MARCA: &str = "ExeGENBajarArchivoGeneral.cpe?Archivo=";
    let inicio_anexos = html.find("Documentos Anexos").unwrap_or(0);
    let mut documentos: Vec<DocumentoSorce> = Vec::new();
    let mut vistos: HashSet<String> = HashSet::new();
    let mut desde = 0usize;
    while desde < html.len() {
        let Some(rel) = html[desde..].find(MARCA) else {
            break;
        };
        let idx = desde + rel;
        desde = idx + MARCA.len();
        if idx < inicio_anexos {
            continue;
        }
        let inicio_token = idx + MARCA.len();
        let fin_token = html[inicio_token..]
            .find(|c: char| c == '"' || c == '\'' || c == '<' || c == '&' || c.is_whitespace())
            .map(|p| inicio_token + p)
            .unwrap_or(html.len());
        let archivo = &html[inicio_token..fin_token];
        if archivo.is_empty() {
            continue;
        }
        let ventana_fin = (idx + 4096).min(html.len());
        let ventana = &html[idx..ventana_fin];
        let id_path = ventana
            .find("idPath=")
            .map(|p| {
                let ini = p + "idPath=".len();
                let fin = ventana[ini..]
                    .find(|c: char| c == '"' || c == '\'' || c == '<' || c == '&' || c.is_whitespace())
                    .map(|q| ini + q)
                    .unwrap_or(ventana.len());
                &ventana[ini..fin]
            })
            .unwrap_or("");
        let url = format!(
            "{base}/GE/ExeGENBajarArchivoGeneral.cpe?Archivo={archivo}&idPath={id_path}"
        );
        if !vistos.insert(url.clone()) {
            continue;
        }
        // Título del grupo: último <th> antes del ancla, saneado (a veces el
        // th abarca el tooltip del enlace y mete texto de JS).
        let titulo = html[..idx]
            .rfind("<th")
            .and_then(|p| {
                let ini = p + html[p..].find('>')? + 1;
                let fin = ini + html[ini..].find("</th>")?;
                Some(texto_limpio(&html[ini..fin]))
            })
            .map(|t| sanear_titulo_anexo(&t))
            .filter(|t| !t.is_empty());
        // Descripción de la fila: último <td> antes del ancla.
        let descripcion = html[..idx]
            .rfind("<td")
            .and_then(|p| {
                let ini = p + html[p..].find('>')? + 1;
                let fin = ini + html[ini..].find("</td>")?;
                Some(texto_limpio(&html[ini..fin]))
            })
            .filter(|t| !t.is_empty());
        let nombre = titulo
            .or_else(|| descripcion.clone())
            .unwrap_or_else(|| "Documento".to_string());
        documentos.push(DocumentoSorce {
            nombre,
            categoria: descripcion,
            fecha: campo_tooltip(ventana, &["Fecha:</strong>", "Fecha:"])
                .map(|f| normalizar_fecha(&f)),
            subido_por: campo_tooltip(ventana, &["Usuario:</strong>", "Usuario:"]),
            razon_social: campo_tooltip(
                ventana,
                &["Social:</strong>", "Razón Social:", "Razon Social:"],
            ),
            url,
        });
    }
    documentos
}

/// Documentos anexos con UN token dado: `Some(lista)` si el HTML supera
/// la guarda de pertenencia (aunque la lista sea vacía), `None` si el
/// HTML es de otro proceso.
async fn documentos_con_token(
    http: &reqwest::Client,
    base_limpia: &str,
    token: &str,
    codigo: &str,
) -> Result<Option<Vec<DocumentoSorce>>, CommandError> {
    let url = format!("{base_limpia}/ProcesoContratacion/tab.php");
    let id_con_coma = format!("{token},");
    let url_completa = {
        let mut u = reqwest::Url::parse(&url).map_err(|_| error_generico())?;
        u.query_pairs_mut()
            .append_pair("tab", "6")
            .append_pair("id", &id_con_coma);
        u.to_string()
    };
    let html = fetch_html(http, &url_completa).await?;
    if !html_pertenece_a(&html, codigo) {
        return Ok(None);
    }
    Ok(Some(parsear_documentos_soce(&html)))
}

/// Parsea la pestaña pública «Documentos Anexos» del SOCE. Ver el detalle
/// de la estructura en el comentario del módulo: ancla
/// `bajarArchivo.cpe?Archivo={TOKEN}` por fila, categoría del último
/// `<th>` de grupo del segmento, nombre del último
/// `<div align="left">…</div>` del segmento y tooltip
/// `Razón Social/Usuario/Fecha` dentro del `<a>`. Deduplica por URL,
/// conserva el orden y topa a [`MAX_DOCUMENTOS`].
pub fn parsear_documentos_soce(html: &str) -> Vec<DocumentoSorce> {
    const MARCA: &str = "bajarArchivo.cpe?Archivo=";
    const PREFIJO_URL: &str = "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/PC/bajarArchivo.cpe?Archivo=";
    let mut documentos: Vec<DocumentoSorce> = Vec::new();
    let mut vistos: HashSet<String> = HashSet::new();
    let mut desde = 0usize;
    let mut inicio_segmento = 0usize;
    while desde < html.len() {
        let Some(rel) = html[desde..].find(MARCA) else {
            break;
        };
        let idx = desde + rel;
        let inicio_token = idx + MARCA.len();
        // El token termina en la comilla de cierre del href, `&`, `<` o
        // un espacio en blanco (en la muestra: `…'`, coma final incluida).
        let fin_token = html[inicio_token..]
            .find(|c: char| c == '\'' || c == '"' || c == '&' || c == '<' || c.is_whitespace())
            .map(|p| inicio_token + p)
            .unwrap_or(html.len());
        let token = &html[inicio_token..fin_token];
        // Cierre del <a> de esta fila (el tooltip vive dentro del tag y
        // contiene etiquetas <strong>/<br>, por lo que NO sirve buscar el
        // próximo '>' para delimitarla).
        let cierre = html[idx..]
            .find("</a>")
            .map(|p| idx + p)
            .filter(|&c| c - idx <= 8192);
        let fin_ventana = cierre.unwrap_or_else(|| (idx + 8192).min(html.len()));
        if !token.is_empty() {
            let url = format!("{PREFIJO_URL}{token}");
            if vistos.insert(url.clone()) {
                let segmento = &html[inicio_segmento..idx];
                let ventana = &html[idx..fin_ventana];
                documentos.push(DocumentoSorce {
                    nombre: extraer_nombre(segmento).unwrap_or_else(|| "Documento".to_string()),
                    categoria: extraer_categoria(segmento),
                    fecha: campo_tooltip(ventana, &["Fecha:</strong>", "Fecha:"])
                        .map(|f| normalizar_fecha(&f)),
                    subido_por: campo_tooltip(ventana, &["Usuario:</strong>", "Usuario:"]),
                    razon_social: campo_tooltip(
                        ventana,
                        &["Social:</strong>", "Razón Social:", "Razon Social:"],
                    ),
                    url,
                });
                if documentos.len() >= MAX_DOCUMENTOS {
                    break;
                }
            }
        }
        // El segmento de la próxima fila arranca tras este </a> (o tras el
        // token si la página no lo trae cerrado).
        let siguiente = cierre.map(|c| c + 4).unwrap_or(fin_token.max(idx + 1));
        inicio_segmento = siguiente;
        desde = siguiente;
    }
    documentos
}

/// Índice posterior al cierre `</span>` que sigue a `desde` (las etiquetas
/// de campo del SOCE viven en un `<span>`); sin cierre, tras el primer `>`.
fn tras_cierre_span(s: &str, desde: usize) -> usize {
    if let Some(rel) = s[desde..].find("</span>") {
        desde + rel + "</span>".len()
    } else {
        s[desde..]
            .find('>')
            .map(|p| desde + p + 1)
            .unwrap_or(s.len())
    }
}

/// Parsea las preguntas/respuestas públicas de una página `pregunta.cpe`.
/// Estructura viva (muestra CNT en `tests/fixtures/soce_preguntas.html`):
/// cada entrada es una celda con `<span class="marcaRoja">Pregunta N</span>`
/// seguida de párrafos etiquetados «Pregunta / Aclaración :» (con la ó como
/// `&oacute;`, por eso se busca el prefijo `Pregunta / Aclaraci`),
/// «Respuesta / Aclaración :</span>:», «Fecha Pregunta </span>:» y
/// «Archivo(s) Relacionado(s) :</span>» con anclas `bajarArchivo.cpe`.
/// Solo se parsean bloques con la etiqueta de pregunta (las zonas JS de
/// `agregarPregunta` quedan fuera de forma natural). Tope: [`MAX_PREGUNTAS`].
pub fn parsear_preguntas(html: &str) -> Vec<PreguntaRespuesta> {
    if html.contains("No se han realizado preguntas") {
        return Vec::new();
    }
    const ETIQUETA: &str = "Pregunta / Aclaraci";
    let mut inicios: Vec<usize> = Vec::new();
    let mut desde = 0usize;
    while let Some(rel) = html[desde..].find(ETIQUETA) {
        let idx = desde + rel;
        inicios.push(idx);
        desde = idx + ETIQUETA.len();
    }
    let mut salida: Vec<PreguntaRespuesta> = Vec::new();
    for (k, &ini) in inicios.iter().enumerate() {
        let fin = inicios.get(k + 1).copied().unwrap_or(html.len());
        let bloque = &html[ini..fin];
        let tras_pregunta = tras_cierre_span(bloque, 0);
        let limite_respuesta = bloque.find("Respuesta / Aclaraci").unwrap_or(bloque.len());
        if limite_respuesta < tras_pregunta {
            continue;
        }
        let pregunta = texto_limpio(&bloque[tras_pregunta..limite_respuesta]);
        if pregunta.is_empty() {
            continue;
        }
        let respuesta = bloque.find("Respuesta / Aclaraci").and_then(|pos| {
            let desde_resp = tras_cierre_span(bloque, pos);
            let mut limite = bloque.len();
            for marca in [
                "Fecha Pregunta",
                "Fecha Respuesta",
                "Archivo(s) Relacionado(s)",
            ] {
                if let Some(p) = bloque[desde_resp..].find(marca) {
                    limite = limite.min(desde_resp + p);
                }
            }
            let limpio = texto_limpio(&bloque[desde_resp..limite]);
            // El ':' separador vive FUERA del <span> («</span>: texto»).
            let sin_dos_puntos = limpio.trim_start_matches(':').trim();
            if sin_dos_puntos.is_empty() {
                None
            } else {
                Some(sin_dos_puntos.to_string())
            }
        });
        salida.push(PreguntaRespuesta {
            pregunta,
            respuesta,
            fecha_pregunta: extraer_fecha_tras(bloque, "Fecha Pregunta"),
            fecha_respuesta: extraer_fecha_tras(bloque, "Fecha Respuesta"),
            archivos: extraer_archivos_pregunta(bloque),
        });
        if salida.len() >= MAX_PREGUNTAS {
            break;
        }
    }
    salida
}

/// Fecha tras una etiqueta («Fecha Pregunta»/«Fecha Respuesta»): texto hasta
/// la próxima etiqueta HTML (el `<br>` que cierra el párrafo), sin el ':'
/// separador y normalizada `AAAA-MM-DDTHH:mm:ss`.
fn extraer_fecha_tras(bloque: &str, etiqueta: &str) -> Option<String> {
    let pos = bloque.find(etiqueta)?;
    let desde = tras_cierre_span(bloque, pos);
    let resto = &bloque[desde..];
    let fin = resto.find('<').unwrap_or(resto.len());
    let limpio = texto_limpio(&resto[..fin]);
    let sin_dos_puntos = limpio.trim_start_matches(':').trim();
    if sin_dos_puntos.is_empty() {
        None
    } else {
        Some(normalizar_fecha(sin_dos_puntos))
    }
}

/// Archivos relacionados de un bloque: anclas `bajarArchivo.cpe` del
/// segmento de la celda (nombre = texto del ancla, url absoluta del host).
/// Sin anclas, un nombre plano tras la etiqueta se conserva con `url: None`
/// (quitando el sufijo «(TIPO.)» si lo trae).
fn extraer_archivos_pregunta(bloque: &str) -> Vec<ArchivoPregunta> {
    const MARCA: &str = "bajarArchivo.cpe?Archivo=";
    const PREFIJO_URL: &str = "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/PC/bajarArchivo.cpe?Archivo=";
    let Some(pos) = bloque.find("Archivo(s) Relacionado(s)") else {
        return Vec::new();
    };
    let desde = tras_cierre_span(bloque, pos);
    let limite = bloque[desde..]
        .find("</td>")
        .map(|p| desde + p)
        .unwrap_or(bloque.len());
    let seg = &bloque[desde..limite];
    let mut archivos: Vec<ArchivoPregunta> = Vec::new();
    let mut vistos: HashSet<String> = HashSet::new();
    let mut cursor = 0usize;
    while let Some(rel) = seg[cursor..].find(MARCA) {
        let idx = cursor + rel;
        let inicio_token = idx + MARCA.len();
        let fin_token = seg[inicio_token..]
            .find(|c: char| c == '\'' || c == '"' || c == '&' || c == '<' || c.is_whitespace())
            .map(|p| inicio_token + p)
            .unwrap_or(seg.len());
        let token = &seg[inicio_token..fin_token];
        if !token.is_empty() {
            let url = format!("{PREFIJO_URL}{token}");
            if vistos.insert(url.clone()) {
                let nombre = nombre_ancla_antes(seg, idx)
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| "Archivo".to_string());
                archivos.push(ArchivoPregunta {
                    nombre,
                    url: Some(url),
                });
            }
        }
        cursor = fin_token.max(idx + 1);
    }
    if archivos.is_empty() {
        let limpio = texto_limpio(seg);
        if !limpio.is_empty() {
            let nombre = match limpio.rfind(" (") {
                Some(p) if limpio.ends_with(')') => limpio[..p].trim().to_string(),
                _ => limpio,
            };
            if !nombre.is_empty() {
                archivos.push(ArchivoPregunta { nombre, url: None });
            }
        }
    }
    archivos
}

/// Nombre de un ancla: texto entre el `>` del `<a …>` que precede a `idx`
/// (la marca `bajarArchivo…` vive en su href) y su `</a>`.
fn nombre_ancla_antes(seg: &str, idx: usize) -> Option<String> {
    let inicio_a = seg[..idx].rfind("<a")?;
    let mayor = seg[inicio_a..].find('>')?;
    let desde = inicio_a + mayor + 1;
    let hasta = seg[desde..].find("</a>").map(|p| desde + p)?;
    Some(texto_limpio(&seg[desde..hasta]))
}

/// Páginas siguientes de `pregunta.cpe` presentes en `html`: hrefs
/// `pregunta.cpe?id={TOKEN}&pagina={N}` absolutizados contra la base del
/// portal. Cada página trae SU PROPIO token (la misma página puede
/// aparecer dos veces con tokens distintos: arriba y en la flecha), así
/// que se deduplica por página conservando la primera aparición y se
/// ordena por número de página.
pub fn paginas_siguientes(html: &str) -> Vec<(String, u32)> {
    use std::collections::BTreeMap;
    const MARCA: &str = "pregunta.cpe?id=";
    let normalizado = html.replace("&amp;", "&");
    let mut por_pagina: BTreeMap<u32, String> = BTreeMap::new();
    let mut desde = 0usize;
    while let Some(rel) = normalizado[desde..].find(MARCA) {
        let idx = desde + rel;
        let inicio_token = idx + MARCA.len();
        let resto = &normalizado[inicio_token..];
        if let Some(amp) = resto.find("&pagina=") {
            let token = resto[..amp].trim();
            let tras = &resto[amp + "&pagina=".len()..];
            let digitos: String = tras.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !token.is_empty() {
                if let Ok(pagina) = digitos.parse::<u32>() {
                    por_pagina.entry(pagina).or_insert_with(|| {
                        format!("{BASE_PROD}/PC/pregunta.cpe?id={token}&pagina={pagina}")
                    });
                }
            }
        }
        desde = inicio_token;
    }
    por_pagina
        .into_iter()
        .map(|(pagina, url)| (url, pagina))
        .collect()
}

/// Preguntas/respuestas públicas del SOCE para un código de proceso
/// (deriva el ID numérico internamente). Errores genéricos en español.
pub async fn preguntas_respuestas(codigo: &str) -> Result<Vec<PreguntaRespuesta>, CommandError> {
    preguntas_respuestas_en(BASE_PROD, codigo).await
}

/// Como [`preguntas_respuestas`] pero con base configurable (tests).
/// Página 1: `GET {base}/PC/pregunta.cpe?id={id}%2C&pagina=1`. Las páginas
/// siguientes se siguen desde los hrefs TOKENEADOS de la página 1 (no con
/// el ID numérico): antes de seguir cada una se valida https + host SOCE
/// y se reescribe a la base efectiva (en producción es la misma URL). La
/// guarda de pertenencia se aplica en cada página: si una no pertenece al
/// proceso, se detiene la agregación conservando lo ya recolectado.
/// Topes: [`MAX_PAGINAS_PREGUNTAS`] páginas y [`MAX_PREGUNTAS`] entradas;
/// cada página con el tope de 5 MB de `fetch_html`.
pub(crate) async fn preguntas_respuestas_en(
    base: &str,
    codigo: &str,
) -> Result<Vec<PreguntaRespuesta>, CommandError> {
    // Catálogo electrónico (`CE-…`): sin pestaña de preguntas en el SOCE;
    // jamás se pide nada a la red (mismo criterio que los documentos).
    if es_codigo_catalogo(codigo) {
        return Ok(Vec::new());
    }
    // Sin pre-gate por longitud (como en documentos): se pide la página
    // pública y la guarda de pertenencia por página rechaza lo ajeno.
    let id = id_numerico(codigo).ok_or_else(|| CommandError {
        codigo: "INVALID_CODE".to_string(),
        mensaje: "No se pudo obtener el código numérico del proceso.".to_string(),
    })?;
    let base_limpia = base.trim_end_matches('/');
    let url_base = reqwest::Url::parse(base_limpia).map_err(|_| error_generico())?;
    let host = url_base
        .host_str()
        .map(|h| h.to_string())
        .unwrap_or_else(|| HOST_SOCE.to_string());
    let solo_https = url_base.scheme() == "https";
    let http = construir_cliente(&host, solo_https, TIMEOUT_HTTP)?;

    // Candidatos en orden: sufijo numérico derivado y, si su primera
    // página no pertenece al proceso, el token verdadero del buscador PC.
    if let Some(lista) = preguntas_con_token(&http, base_limpia, &id, codigo).await? {
        return Ok(lista);
    }
    if let Ok(Some(token)) = resolver_token_con(&http, base_limpia, codigo).await {
        if token != id {
            if let Some(lista) = preguntas_con_token(&http, base_limpia, &token, codigo).await? {
                return Ok(lista);
            }
        }
    }
    Ok(Vec::new())
}

/// Preguntas con UN token dado: `Some(lista)` si la primera página supera
/// la guarda de pertenencia (vacía si el portal dice que no hay ninguna),
/// `None` si la primera página es de otro proceso.
async fn preguntas_con_token(
    http: &reqwest::Client,
    base_limpia: &str,
    token: &str,
    codigo: &str,
) -> Result<Option<Vec<PreguntaRespuesta>>, CommandError> {
    let url_pagina1 = {
        let mut u = reqwest::Url::parse(&format!("{base_limpia}/PC/pregunta.cpe"))
            .map_err(|_| error_generico())?;
        u.query_pairs_mut()
            .append_pair("id", &format!("{token},"))
            .append_pair("pagina", "1");
        u.to_string()
    };
    let html1 = fetch_html(http, &url_pagina1).await?;
    if !html_pertenece_a(&html1, codigo) {
        return Ok(None);
    }
    if html1.contains("No se han realizado preguntas") {
        return Ok(Some(Vec::new()));
    }
    let mut acumulado = parsear_preguntas(&html1);
    let mut paginas_fetcheadas = 1usize;
    for (url_absoluta, pagina) in paginas_siguientes(&html1) {
        if pagina <= 1
            || acumulado.len() >= MAX_PREGUNTAS
            || paginas_fetcheadas >= MAX_PAGINAS_PREGUNTAS
        {
            break;
        }
        // Los hrefs vienen del HTML del servidor: exigir https + host SOCE
        // antes de seguirlos (en producción la URL efectiva es la misma).
        if !url_soce_permitida(&url_absoluta) {
            continue;
        }
        let Some(url_efectiva) = reescribir_a_base(base_limpia, &url_absoluta) else {
            continue;
        };
        let html = match fetch_html(http, &url_efectiva).await {
            Ok(h) => h,
            Err(_) => break,
        };
        paginas_fetcheadas += 1;
        if !html_pertenece_a(&html, codigo) {
            break;
        }
        for entrada in parsear_preguntas(&html) {
            if acumulado.len() >= MAX_PREGUNTAS {
                break;
            }
            acumulado.push(entrada);
        }
    }
    Ok(Some(acumulado))
}

/// Producto de la pestaña 3 («Detalle: Bienes / Servicios») del portal:
/// una fila de datos bajo su encabezado de lote. Espejo del tipo TS
/// `ProductoSoce`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProductoSoce {
    pub lote: Option<String>,
    pub cpc: Option<String>,
    pub descripcion: Option<String>,
    pub cantidad: Option<f64>,
    pub unidad: Option<String>,
    pub precio_unitario: Option<f64>,
    pub subtotal: Option<f64>,
}

/// Ficha mínima de la pestaña 1 («Descripción del Proceso»): estado y
/// presupuesto referencial. Espejo del tipo TS `FichaSoce`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FichaSoce {
    pub estado: Option<String>,
    pub presupuesto_referencial: Option<f64>,
}

/// Número de un texto del portal (`USD 172,076.70` → 172076.70):
/// quita símbolo de moneda, espacios y comas de miles.
fn numero_texto_soce(texto: &str) -> Option<f64> {
    let limpio: String = texto
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    if limpio.is_empty() || limpio == "-" || limpio == "." {
        return None;
    }
    limpio
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite() && *x >= 0.0)
}

/// Itera los segmentos `<tr>…</tr>` de un fragmento HTML (minúsculas para
/// buscar, cortes sobre el original).
fn segmentos_filas_html(html: &str) -> Vec<String> {
    let bajo = html.to_lowercase();
    let mut salida: Vec<String> = Vec::new();
    let mut desde = 0usize;
    while let Some(rel) = bajo[desde..].find("<tr") {
        let ini = desde + rel;
        let fin = bajo[ini..]
            .find("</tr>")
            .map(|p| ini + p)
            .unwrap_or(html.len());
        salida.push(html[ini..fin].to_string());
        desde = fin.max(ini + 1);
    }
    salida
}

/// Parsea la pestaña 3 del portal. Encabezados de lote
/// («Lote 1 - Cpc: 85330 /…») fijan lote/CPC de lote contextuales; las
/// filas de datos traen 6 celdas [código, descripción, cantidad, unidad,
/// precio unitario, subtotal] y se reconocen por su primera celda
/// numérica (se salta el encabezado de columnas y SUB.TOTAL/TOTAL).
pub fn parsear_productos_tab3(html: &str) -> Vec<ProductoSoce> {
    let mut salida: Vec<ProductoSoce> = Vec::new();
    let mut lote_actual: Option<String> = None;
    for fila in segmentos_filas_html(html) {
        let celdas = celdas_de_fila(&fila);
        if celdas.is_empty() {
            continue;
        }
        let primera_baja = celdas[0].to_lowercase();
        if primera_baja.contains("lote") && primera_baja.contains("cpc:") {
            let etiqueta = celdas[0]
                .split(" - ")
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            lote_actual = if etiqueta.is_empty() {
                None
            } else {
                Some(etiqueta.split_whitespace().collect::<Vec<_>>().join(" "))
            };
            continue;
        }
        if celdas.len() >= 6 {
            let cpc = celdas[0].trim();
            let es_codigo = !cpc.is_empty()
                && cpc.len() >= 4
                && cpc.chars().all(|c| c.is_ascii_digit() || c == '.');
            if es_codigo {
                salida.push(ProductoSoce {
                    lote: lote_actual.clone(),
                    cpc: Some(cpc.to_string()),
                    descripcion: texto_opcional_html(&celdas[1]),
                    cantidad: numero_texto_soce(&celdas[2]),
                    unidad: texto_opcional_html(&celdas[3]),
                    precio_unitario: numero_texto_soce(&celdas[4]),
                    subtotal: numero_texto_soce(&celdas[5]),
                });
                if salida.len() >= 500 {
                    break;
                }
            }
        }
    }
    salida
}

/// Parsea la pestaña 1: pares etiqueta/valor (`<th>`/`<td>`) de «Estado
/// del Proceso» y «Presupuesto Referencial …» (primera aparición).
pub fn parsear_ficha_tab1(html: &str) -> FichaSoce {
    let mut ficha = FichaSoce {
        estado: None,
        presupuesto_referencial: None,
    };
    for fila in segmentos_filas_html(html) {
        let celdas = celdas_de_fila(&fila);
        if celdas.len() < 2 {
            continue;
        }
        let etiqueta = crate::sercop::sin_tildes(&celdas[0]).to_lowercase();
        if ficha.estado.is_none() && etiqueta.contains("estado del proceso") {
            ficha.estado = texto_opcional_html(&celdas[1]);
        }
        if ficha.presupuesto_referencial.is_none() && etiqueta.contains("presupuesto referencial") {
            ficha.presupuesto_referencial = numero_texto_soce(&celdas[1]);
        }
        if ficha.estado.is_some() && ficha.presupuesto_referencial.is_some() {
            break;
        }
    }
    ficha
}

/// Construye una URL del portal con query `id={token},` (o el par dado).
fn url_con_id(
    base_limpia: &str,
    ruta: &str,
    pares: &[(&str, String)],
) -> Result<String, CommandError> {
    let mut u =
        reqwest::Url::parse(&format!("{base_limpia}{ruta}")).map_err(|_| error_generico())?;
    {
        let mut qp = u.query_pairs_mut();
        for (k, v) in pares {
            qp.append_pair(k, v);
        }
    }
    Ok(u.to_string())
}

/// Trae una pestaña `tab.php?tab=N&id={token},` verificando la guarda de
/// pertenencia: `Some(html)` solo si contiene la base del código.
async fn fetch_tab_token(
    http: &reqwest::Client,
    base_limpia: &str,
    tab: &str,
    token: &str,
    codigo: &str,
) -> Result<Option<String>, CommandError> {
    let url = url_con_id(
        base_limpia,
        "/ProcesoContratacion/tab.php",
        &[("tab", tab.to_string()), ("id", format!("{token},"))],
    )?;
    let html = fetch_html(http, &url).await?;
    if html_pertenece_a(&html, codigo) {
        Ok(Some(html))
    } else {
        Ok(None)
    }
}

/// Pestaña por candidatos de token: (1) sufijo numérico derivado,
/// (2) token verdadero del buscador PC. `None` si ninguno supera la
/// guarda. Sin sufijo numérico ⇒ `INVALID_CODE` (misma semántica que
/// documentos/preguntas).
async fn fetch_tab_con_candidatos(
    http: &reqwest::Client,
    base_limpia: &str,
    tab: &str,
    codigo: &str,
) -> Result<Option<String>, CommandError> {
    let sufijo = id_numerico(codigo).ok_or_else(|| CommandError {
        codigo: "INVALID_CODE".to_string(),
        mensaje: "No se pudo obtener el código numérico del proceso.".to_string(),
    })?;
    if let Some(html) = fetch_tab_token(http, base_limpia, tab, &sufijo, codigo).await? {
        return Ok(Some(html));
    }
    if let Ok(Some(token)) = resolver_token_con(http, base_limpia, codigo).await {
        if token != sufijo {
            return fetch_tab_token(http, base_limpia, tab, &token, codigo).await;
        }
    }
    Ok(None)
}

/// Productos de la pestaña 3 del SOCE para un código (flujo de candidatos
/// de token + guarda, como documentos/preguntas). CE ⇒ vacío sin red.
pub async fn productos_soce(codigo: &str) -> Result<Vec<ProductoSoce>, CommandError> {
    productos_soce_en(BASE_PROD, codigo).await
}

pub(crate) async fn productos_soce_en(
    base: &str,
    codigo: &str,
) -> Result<Vec<ProductoSoce>, CommandError> {
    if es_codigo_catalogo(codigo) {
        return Ok(Vec::new());
    }
    // El INVALID_CODE sin sufijo lo produce `fetch_tab_con_candidatos`.
    let (http, base_limpia) = cliente_para_base(base, TIMEOUT_HTTP)?;
    match fetch_tab_con_candidatos(&http, &base_limpia, "3", codigo).await? {
        Some(html) => Ok(parsear_productos_tab3(&html)),
        None => Ok(Vec::new()),
    }
}

/// Ficha mínima (estado/presupuesto) de la pestaña 1 del SOCE. CE ⇒ ficha
/// vacía sin red.
pub async fn ficha_soce(codigo: &str) -> Result<FichaSoce, CommandError> {
    ficha_soce_en(BASE_PROD, codigo).await
}

pub(crate) async fn ficha_soce_en(base: &str, codigo: &str) -> Result<FichaSoce, CommandError> {
    if es_codigo_catalogo(codigo) {
        return Ok(FichaSoce {
            estado: None,
            presupuesto_referencial: None,
        });
    }
    let (http, base_limpia) = cliente_para_base(base, TIMEOUT_HTTP)?;
    match fetch_tab_con_candidatos(&http, &base_limpia, "1", codigo).await? {
        Some(html) => Ok(parsear_ficha_tab1(&html)),
        None => Ok(FichaSoce {
            estado: None,
            presupuesto_referencial: None,
        }),
    }
}

/// URL directa de la ficha del proceso en el portal (producción:
/// `https://www.compraspublicas.gob.ec/…/PC/informacionProcesoContratacion2.cpe?idSoliCompra={token},`).
/// Candidatos: el sufijo numérico si su ficha supera la guarda de
/// pertenencia; si no, el token verdadero del buscador PC. Sin ninguno
/// ⇒ error genérico del SOCE.
pub async fn url_soce_directa(codigo: &str) -> Result<String, CommandError> {
    url_soce_directa_en(BASE_PROD, codigo).await
}

pub(crate) async fn url_soce_directa_en(base: &str, codigo: &str) -> Result<String, CommandError> {
    let (http, base_limpia) = cliente_para_base(base, TIMEOUT_HTTP)?;
    let ficha = |token: &str| -> Result<String, CommandError> {
        url_con_id(
            &base_limpia,
            "/PC/informacionProcesoContratacion2.cpe",
            &[("idSoliCompra", format!("{token},"))],
        )
    };
    if let Some(sufijo) = id_numerico(codigo) {
        let url_sufijo = ficha(&sufijo)?;
        if let Ok(html) = fetch_html(&http, &url_sufijo).await {
            if html_pertenece_a(&html, codigo) {
                return Ok(url_sufijo);
            }
        }
    }
    match resolver_token_con(&http, &base_limpia, codigo).await? {
        Some(token) => ficha(&token),
        None => Err(error_busqueda_soce()),
    }
}

/// Descarga un archivo anexo del SOCE (producción: solo https del host
/// `www.compraspublicas.gob.ec`). Tope de 25 MiB abortable por chunks;
/// errores genéricos sin eco de la URL.
// El flujo productivo usa `descargar_en` con la base del portal; este
// wrapper queda como API de producción validada (y lo ejercitan los tests).
#[allow(dead_code)]
pub async fn descargar_bytes(url: &str) -> Result<Vec<u8>, CommandError> {
    if !url_soce_permitida(url) {
        return Err(CommandError {
            codigo: "INVALID_FILE_TYPE".to_string(),
            mensaje: "URL no permitida.".to_string(),
        });
    }
    descargar_en(HOST_BASE_PROD, url).await
}

/// Como [`descargar_bytes`] pero re-escribiendo scheme+host+puerto a `base`
/// (path y query intactos): en tests permite servir los archivos desde el
/// mock pese a que las URLs del parser apuntan a producción. La URL
/// efectiva siempre queda en el host de `base`, con redirects acotados a
/// ese mismo host.
pub(crate) async fn descargar_en(base: &str, url: &str) -> Result<Vec<u8>, CommandError> {
    let base_limpia = base.trim_end_matches('/');
    let Some(destino) = reescribir_a_base(base_limpia, url) else {
        return Err(CommandError {
            codigo: "INVALID_FILE_TYPE".to_string(),
            mensaje: "URL no permitida.".to_string(),
        });
    };
    let url_base = reqwest::Url::parse(base_limpia).map_err(|_| error_descarga())?;
    let host = url_base
        .host_str()
        .map(|h| h.to_string())
        .unwrap_or_else(|| HOST_SOCE.to_string());
    let solo_https = url_base.scheme() == "https";
    let http =
        construir_cliente(&host, solo_https, TIMEOUT_DESCARGA).map_err(|_| error_descarga())?;
    match descargar_cuerpo(&http, &destino, MAX_BYTES_DESCARGA).await {
        Ok(bytes) => Ok(bytes),
        Err(FallaDescarga::MuyGrande) => Err(error_muy_grande_descarga()),
        Err(FallaDescarga::Generica) => Err(error_descarga()),
    }
}

// ---------------------------------------------------------------------------
// Búsquedas públicas del SOCE: Necesidades de Contratación (NCO) e
// Ínfimas Cuantía (IC)
// ---------------------------------------------------------------------------

/// Una necesidad de contratación del listado público NCO
/// (`FrmNCOListado.cpe` / `NCORetornaRegistros.cpe`). Espejo del tipo TS
/// `NecesidadSoce`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NecesidadSoce {
    pub codigo: String,
    pub tipo_necesidad: Option<String>,
    pub fecha_publicacion: Option<String>,
    pub provincia: Option<String>,
    pub canton: Option<String>,
    pub descripcion: Option<String>,
    pub estado: Option<String>,
    pub fecha_limite_proformas: Option<String>,
    pub entidad: Option<String>,
    pub direccion_entrega: Option<String>,
    pub contacto: Option<String>,
    /// URL pública del detalle de esta necesidad
    /// (`NCORegistroDetalle.cpe?&id={token},&op=0`, ancla de la columna
    /// Entidad en la respuesta viva), absolutizada al portal SOCE.
    #[serde(default)]
    pub url_detalle: Option<String>,
}

/// Una ínfima cuantía registrada en el buscador público IC
/// (`buscarInfima.cpe` vía `servicio/interfazWeb.php`, clase
/// `TcomInfima`). Mapeo de claves cortas de la respuesta a campos con
/// nombre. Espejo del tipo TS `InfimaSoce`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InfimaSoce {
    /// `n` — número de factura.
    pub numero_factura: Option<String>,
    /// `f` — fecha de emisión de la factura.
    pub fecha_factura: Option<String>,
    /// `c` — código CPC del producto/servicio.
    pub cpc: Option<String>,
    /// `d` — descripción del CPC.
    pub descripcion_cpc: Option<String>,
    /// `r` — razón social del proveedor.
    pub razon_social: Option<String>,
    /// `co` — objeto de compra.
    pub objeto_compra: Option<String>,
    /// `ca` — cantidad (llega como string numérico).
    pub cantidad: Option<f64>,
    /// `t` — costo unitario.
    pub costo_unitario: Option<f64>,
    /// `ca × t` (el JS de la página lo calcula igual al mostrar «Valor»).
    pub valor: Option<f64>,
    /// `j` — justificativo.
    pub justificativo: Option<String>,
    /// `ct` — tipo de compra (etiqueta de texto, p. ej. «Otros Servicios»).
    pub tipo_compra: Option<String>,
    /// `nom` — responsable de asuntos administrativos (≠ `no`, funcionario).
    pub responsable: Option<String>,
}

/// Criterios de búsqueda IC (argumento del comando). Todos opcionales:
/// el backend no busca si factura, CPC, objeto y entidad vienen vacíos.
/// `fecha_desde`/`fecha_hasta` en `yyyy-MM-dd` (vacío = ventana del
/// portal: últimos ~6 meses).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusquedaInfimaSoce {
    pub factura: Option<String>,
    pub cpc: Option<String>,
    pub objeto: Option<String>,
    /// Valor del select de tipo de compra de la página (`""` = TODOS).
    pub tipo_compra: Option<String>,
    #[serde(default)]
    pub entidad: Option<String>,
    #[serde(default)]
    pub fecha_desde: Option<String>,
    #[serde(default)]
    pub fecha_hasta: Option<String>,
}

fn error_fecha_invalida() -> CommandError {
    CommandError {
        codigo: "INVALID_FECHA".to_string(),
        mensaje: "Revisa las fechas de la búsqueda (desde debe ser menor o igual que hasta)."
            .to_string(),
    }
}

/// Valida fechas `yyyy-MM-dd` opcionales devolviendo el rango a enviar:
/// ausentes ⇒ ventana por defecto del llamador (parámetros vacíos).
/// Formato inválido o desde>hasta ⇒ `INVALID_FECHA` (sin tocar la red).
fn validar_fechas_ic(
    desde: Option<&str>,
    hasta: Option<&str>,
) -> Result<(Option<String>, Option<String>), CommandError> {
    let parsear = |valor: Option<&str>| -> Result<Option<chrono::NaiveDate>, CommandError> {
        match valor.map(str::trim) {
            None | Some("") => Ok(None),
            Some(v) => chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d")
                .map(Some)
                .map_err(|_| error_fecha_invalida()),
        }
    };
    let d = parsear(desde)?;
    let h = parsear(hasta)?;
    if let (Some(d), Some(h)) = (d, h) {
        if d > h {
            return Err(error_fecha_invalida());
        }
    }
    Ok((
        d.map(|x| x.format("%Y-%m-%d").to_string()),
        h.map(|x| x.format("%Y-%m-%d").to_string()),
    ))
}

/// Texto recortado de un campo JSON (string no vacío o número tal cual).
fn valor_json_texto(valor: &serde_json::Value) -> Option<String> {
    match valor {
        serde_json::Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        }
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn texto_campo_json(obj: &serde_json::Value, clave: &str) -> Option<String> {
    obj.get(clave).and_then(valor_json_texto)
}

/// Número de un campo JSON (número o string numérico; `,` decimal aceptado).
fn numero_campo_json(obj: &serde_json::Value, clave: &str) -> Option<f64> {
    match obj.get(clave) {
        Some(serde_json::Value::Number(n)) => n.as_f64().filter(|x| x.is_finite() && *x >= 0.0),
        Some(serde_json::Value::String(s)) => s
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && *x >= 0.0),
        _ => None,
    }
}

/// Fecha `AAAA-MM-DD HH:mm:ss` (forma viva SOCE) → `AAAA-MM-DDTHH:mm:ss`
/// para que el frontend la formatee con `Date` de forma fiable.
fn normalizar_fecha_soce(fecha: &str) -> String {
    normalizar_fecha(fecha.trim())
}

/// Extrae el primer `href` de un fragmento HTML (el ancla de detalle de la
/// columna Entidad NCO: `../NCO/NCORegistroDetalle.cpe?&id={token},&op=0`)
/// y lo absolutiza contra la página pública de listado del SOCE. Solo se
/// conserva si el resultado es https del host SOCE.
fn href_detalle_absoluto(fragmento: &str) -> Option<String> {
    let bajo = fragmento.to_lowercase();
    let pos = bajo.find("href=")?;
    let resto = fragmento[pos + "href=".len()..].trim_start();
    let resto = resto
        .strip_prefix('"')
        .or_else(|| resto.strip_prefix('\''))
        .unwrap_or(resto);
    let fin = resto
        .find(|c: char| c == '"' || c == '\'' || c == '>' || c.is_whitespace())
        .unwrap_or(resto.len());
    let href = resto[..fin].trim().replace("&amp;", "&");
    if href.is_empty() {
        return None;
    }
    let base = reqwest::Url::parse(&format!("{BASE_PROD}/NCO/FrmNCOListado.cpe")).ok()?;
    let unida = base.join(&href).ok()?;
    if url_soce_permitida(unida.as_str()) {
        Some(unida.to_string())
    } else {
        None
    }
}

/// Una fila NCO desde su objeto JSON (claves del endpoint DataTables).
fn necesidad_desde_json(obj: &serde_json::Value) -> Option<NecesidadSoce> {
    let codigo = texto_campo_json(obj, "codigo_contratacion")?;
    let provincia_cruda = texto_campo_json(obj, "provincia");
    let (provincia, canton) = match provincia_cruda.as_deref() {
        Some(cruda) => match cruda.split_once(" - ") {
            Some((p, c)) => (Some(p.trim().to_string()), Some(c.trim().to_string())),
            None => (Some(cruda.to_string()), texto_campo_json(obj, "canton")),
        },
        None => (None, texto_campo_json(obj, "canton")),
    };
    let entidad = texto_campo_json(obj, "razon_social").or_else(|| {
        let url_html = texto_campo_json(obj, "url")?;
        let limpio = texto_limpio(&url_html);
        if limpio.is_empty() {
            None
        } else {
            Some(limpio)
        }
    });
    let contacto = texto_campo_json(obj, "contacto")
        .map(|c| texto_limpio(&c))
        .filter(|c| !c.is_empty())
        .or_else(|| texto_campo_json(obj, "funcionario_encargado"));
    Some(NecesidadSoce {
        codigo,
        tipo_necesidad: texto_campo_json(obj, "tipo_necesidad"),
        fecha_publicacion: texto_campo_json(obj, "fecha_publicacion")
            .map(|f| normalizar_fecha_soce(&f)),
        provincia,
        canton,
        descripcion: texto_campo_json(obj, "objeto_contratacion"),
        estado: texto_campo_json(obj, "estado"),
        fecha_limite_proformas: texto_campo_json(obj, "fecha_limite_propuesta")
            .map(|f| normalizar_fecha_soce(&f)),
        entidad,
        direccion_entrega: texto_campo_json(obj, "direccion_entrega"),
        contacto,
        url_detalle: texto_campo_json(obj, "url").and_then(|u| href_detalle_absoluto(&u)),
    })
}

/// Respaldo HTML de `parsear_necesidades`: filas `<tr>` de la tabla
/// pública con las 10 columnas conocidas (la fila de encabezado y
/// cualquier fila cuyo código no empieza con `NIC-` se saltan).
fn parsear_necesidades_html(html: &str) -> Vec<NecesidadSoce> {
    let mut salida: Vec<NecesidadSoce> = Vec::new();
    let bajo = html.to_lowercase();
    let mut desde = 0usize;
    while let Some(rel) = bajo[desde..].find("<tr") {
        let ini = desde + rel;
        let fin = bajo[ini..]
            .find("</tr>")
            .map(|p| ini + p)
            .unwrap_or(html.len());
        let fila = &html[ini..fin];
        let celdas = celdas_de_fila(fila);
        if celdas.len() >= 10 && celdas[1].starts_with("NIC-") {
            let (provincia, canton) = match celdas[3].split_once(" - ") {
                Some((p, c)) => (Some(p.trim().to_string()), Some(c.trim().to_string())),
                None => (Some(celdas[3].clone()), None),
            };
            salida.push(NecesidadSoce {
                codigo: celdas[1].clone(),
                tipo_necesidad: texto_opcional_html(&celdas[0]),
                fecha_publicacion: texto_opcional_html(&celdas[2])
                    .map(|f| normalizar_fecha_soce(&f)),
                provincia,
                canton,
                descripcion: texto_opcional_html(&celdas[4]),
                estado: texto_opcional_html(&celdas[5]),
                fecha_limite_proformas: texto_opcional_html(&celdas[6])
                    .map(|f| normalizar_fecha_soce(&f)),
                entidad: texto_opcional_html(&celdas[7]),
                direccion_entrega: texto_opcional_html(&celdas[8]),
                contacto: texto_opcional_html(&celdas[9]),
                url_detalle: href_detalle_absoluto(fila),
            });
            if salida.len() >= 500 {
                break;
            }
        }
        desde = fin.max(ini + 1);
    }
    salida
}

fn texto_opcional_html(texto: &str) -> Option<String> {
    let limpio = texto_limpio(texto);
    if limpio.is_empty() {
        None
    } else {
        Some(limpio)
    }
}

/// Celdas (`<td>`/`<th>`) de una fila HTML: texto limpio de cada celda en
/// orden, cortando en la próxima celda o en el cierre de la fila.
fn celdas_de_fila(fila: &str) -> Vec<String> {
    let bajo = fila.to_lowercase();
    let mut inicios: Vec<usize> = Vec::new();
    let mut desde = 0usize;
    while desde < bajo.len() {
        let sig_td = bajo[desde..].find("<td").map(|p| desde + p);
        let sig_th = bajo[desde..].find("<th").map(|p| desde + p);
        let siguiente = match (sig_td, sig_th) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let Some(ini) = siguiente else {
            break;
        };
        inicios.push(ini);
        desde = ini + 3;
    }
    let mut celdas: Vec<String> = Vec::new();
    for (k, &ini) in inicios.iter().enumerate() {
        let fin_seg = inicios.get(k + 1).copied().unwrap_or(fila.len());
        let seg = &fila[ini..fin_seg];
        let limite = seg
            .find("</td>")
            .or_else(|| seg.find("</TD>"))
            .map(|p| p)
            .unwrap_or(seg.len());
        celdas.push(texto_limpio(&seg[..limite]));
    }
    celdas
}

/// Parsea el resultado de búsqueda NCO: el JSON del endpoint DataTables
/// (`{"iTotalRecords":…,"data":[{…}]}`; se acepta también la clave
/// legada `aaData`) o, si no viene JSON, la tabla HTML pública. La celda
/// «Provincia - Cantón» se parte en provincia/cantón. Tope: 500 filas.
pub fn parsear_necesidades(html_o_json: &str) -> Vec<NecesidadSoce> {
    let limpio = html_o_json.trim();
    if limpio.starts_with('{') {
        let Ok(valor) = serde_json::from_str::<serde_json::Value>(limpio) else {
            return Vec::new();
        };
        let Some(arr) = valor
            .get("data")
            .or_else(|| valor.get("aaData"))
            .and_then(|v| v.as_array())
        else {
            return Vec::new();
        };
        let mut salida: Vec<NecesidadSoce> = Vec::new();
        for fila in arr {
            if let Some(n) = necesidad_desde_json(fila) {
                salida.push(n);
                if salida.len() >= 500 {
                    break;
                }
            }
        }
        return salida;
    }
    parsear_necesidades_html(html_o_json)
}

/// ID numérico del estado en el selector oficial del listado NCO: el
/// servidor filtra por ese valor (`sSearch_5`), no por el texto. Probado
/// en vivo 2026-12: sin estado devuelve solo «En Curso» (799) y con
/// `476` las finalizadas (1.152.128). Cualquier otro texto se envía tal
/// cual (el portal lo ignora y el frontend filtra en cliente).
/// Estados que se consultan para un filtro dado. «Todos» (o vacío) debe
/// pedir AMBOS estados: el listado sin estado solo devuelve «En Curso».
pub fn estados_a_consultar(estado: &str) -> Vec<String> {
    let id = estado_nco_id(estado);
    if id.is_empty() {
        vec!["384".to_string(), "476".to_string()]
    } else {
        vec![id]
    }
}

/// Normaliza el texto de búsqueda NIC: un RUC (13 dígitos) se busca por el
/// prefijo del código de la necesidad (`NIC-<RUC>-`), que es como el portal
/// indexa al ente. Cualquier otro texto queda tal cual.
pub fn normalizar_texto_nic(texto: &str) -> String {
    let t = texto.trim();
    if t.len() == 13 && t.chars().all(|c| c.is_ascii_digit()) {
        format!("NIC-{t}-")
    } else {
        t.to_string()
    }
}

pub fn estado_nco_id(estado: &str) -> String {
    match crate::sercop::sin_tildes(estado).to_lowercase().trim() {
        "en curso" => "384".to_string(),
        "finalizada" | "finalizado" => "476".to_string(),
        otro => otro.to_string(),
    }
}

/// Columnas NCO en el orden del endpoint (para los parámetros legados
/// DataTables 1.9 que el servidor sí entiende) y su ordenabilidad.
const COLUMNAS_NCO: [&str; 10] = [
    "tipo_necesidad",
    "codigo_contratacion",
    "fecha_publicacion",
    "provincia",
    "objeto_contratacion",
    "estado",
    "fecha_limite_propuesta",
    "url",
    "direccion_entrega",
    "contacto",
];
const ORDENABLES_NCO: [bool; 10] = [
    false, true, false, false, false, true, false, false, false, true,
];

/// Criterios de búsqueda NIC (argumento del comando). Todos opcionales:
/// sin ningún criterio ⇒ lista vacía sin red. `provincia`/`canton` viajan
/// en la consulta pero el portal los ignora como filtro de servidor
/// (probado en vivo 2026-12); el frontend los aplica en cliente. El
/// `estado` SÍ filtra en servidor, pero con el ID numérico del selector
/// oficial (`384` En Curso, `476` Finalizada): ver [`estado_nco_id`]. Sin
/// estado, el listado devuelve solo «En Curso».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BusquedaNecesidadSoce {
    #[serde(default)]
    pub texto: Option<String>,
    #[serde(default)]
    pub entidad: Option<String>,
    #[serde(default)]
    pub provincia: Option<String>,
    #[serde(default)]
    pub canton: Option<String>,
    #[serde(default)]
    pub estado: Option<String>,
}

/// Parámetros legados DataTables 1.9: `termino` va a `sSearch_1` si
/// `columna` es `Some(1)` (código `NIC-…`, verificado en vivo) o al
/// `sSearch` global si es `None` (cruza columnas: descripción, empresa,
/// código, lugar). `entidad` no vacía va a `sSearch_7` (razón social,
/// verificado en vivo: filtra exacto por empresa). El estado se envía en
/// `sSearch_5` (la columna oficial) para poder pedir «En Curso» y
/// finalizadas por separado; si el portal lo ignora, se descarta en cliente.
fn params_nco(
    termino: &str,
    columna: Option<usize>,
    entidad: &str,
    estado: &str,
    inicio: usize,
    largo: usize,
    eco: u32,
) -> Vec<(String, String)> {
    let mut pares: Vec<(String, String)> = vec![
        ("sEcho".to_string(), eco.to_string()),
        ("iColumns".to_string(), "10".to_string()),
        ("sColumns".to_string(), ",".repeat(9)),
        ("iDisplayStart".to_string(), inicio.to_string()),
        ("iDisplayLength".to_string(), largo.to_string()),
    ];
    for (i, col) in COLUMNAS_NCO.iter().enumerate() {
        pares.push((format!("mDataProp_{i}"), col.to_string()));
        pares.push((
            format!("sSearch_{i}"),
            if columna == Some(i) {
                termino.to_string()
            } else if i == 7 {
                entidad.to_string()
            } else if i == 5 {
                estado.to_string()
            } else {
                String::new()
            },
        ));
        pares.push((format!("bRegex_{i}"), "false".to_string()));
        pares.push((format!("bSearchable_{i}"), "true".to_string()));
        pares.push((
            format!("bSortable_{i}"),
            if ORDENABLES_NCO[i] { "true" } else { "false" }.to_string(),
        ));
    }
    pares.push((
        "sSearch".to_string(),
        if columna.is_none() {
            termino.to_string()
        } else {
            String::new()
        },
    ));
    pares.push(("bRegex".to_string(), "false".to_string()));
    pares.push(("iSortCol_0".to_string(), "1".to_string()));
    pares.push(("sSortDir_0".to_string(), "desc".to_string()));
    pares.push(("iSortingCols".to_string(), "1".to_string()));
    pares
}

/// Pares `(texto, entidad)` por clase de variante de tilde: original,
/// con tildes del diccionario y sin tildes, deduplicados por par. Así
/// texto y empresa se buscan con la MISMA clase de variante por pedido.
fn variantes_conjuntas_nic(texto: &str, entidad: &str) -> Vec<(String, String)> {
    fn por_clase(termino: &str, clase: usize) -> String {
        let t = termino.trim();
        match clase {
            0 => t.to_string(),
            1 => crate::sercop::con_tildes_diccionario(t),
            _ => crate::sercop::sin_tildes(t),
        }
    }
    let mut salida: Vec<(String, String)> = Vec::new();
    let mut vistos: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();
    for clase in 0..3 {
        let par = (por_clase(texto, clase), por_clase(entidad, clase));
        if vistos.insert(par.clone()) {
            salida.push(par);
        }
    }
    salida
}

/// Busca necesidades de contratación (NIC) en el listado público NCO del
/// SOCE con criterios combinados tipo portal: texto (código `NIC-…` →
/// `sSearch_1`; si no, búsqueda global `sSearch`), empresa
/// (`sSearch_7`). Provincia/cantón/estado quedan para el filtro cliente
/// del frontend (el portal los ignora en servidor, probado en vivo).
/// Sin ningún criterio ⇒ lista vacía SIN tocar la red.
pub async fn buscar_necesidades(
    consulta: &BusquedaNecesidadSoce,
) -> Result<Vec<NecesidadSoce>, CommandError> {
    buscar_necesidades_en(BASE_PROD, consulta).await
}

/// Tope de filas NIC acumuladas por búsqueda (con dos estados consultados).
const TOPE_NIC: usize = 2000;

/// Una búsqueda NCO con UN par (texto, entidad) y estado opcional.
async fn buscar_necesidades_termino(
    http: &reqwest::Client,
    base_limpia: &str,
    cookie: &str,
    texto: &str,
    entidad: &str,
    estado: &str,
) -> Result<Vec<NecesidadSoce>, CommandError> {
    let mut url = reqwest::Url::parse(&format!("{base_limpia}/NCO/NCORetornaRegistros.cpe"))
        .map_err(|_| error_busqueda_soce())?;
    url.query_pairs_mut().append_pair("lot", "1");
    let es_codigo = texto
        .get(..4)
        .is_some_and(|p| p.eq_ignore_ascii_case("NIC-"));
    let pares = params_nco(
        texto,
        if es_codigo { Some(1) } else { None },
        entidad,
        estado,
        0,
        500,
        1,
    );
    let (cuerpo, _x_json) = post_form_cuerpo(
        http,
        url.as_str(),
        &pares,
        cookie,
        crate::sercop::MAX_BYTES_PROD,
    )
    .await
    .map_err(|_| error_busqueda_soce())?;
    Ok(parsear_necesidades(&bytes_a_texto(cuerpo)))
}

/// Como [`buscar_necesidades`] pero con base configurable (tests).
/// POST DataTables legado a `{base}/NCO/NCORetornaRegistros.cpe?lot=1`,
/// con sesión cebada desde la página pública de listado. El endpoint es
/// sensible a tildes, así que se pide una página por clase de variante
/// conjunta (texto+entidad) y se fusiona deduplicando por código (tope
/// 500); si una variante falla y otra responde, se continúa con la sana.
pub(crate) async fn buscar_necesidades_en(
    base: &str,
    consulta: &BusquedaNecesidadSoce,
) -> Result<Vec<NecesidadSoce>, CommandError> {
    let texto = normalizar_texto_nic(consulta.texto.as_deref().unwrap_or(""));
    let texto = texto.trim();
    let entidad = consulta.entidad.as_deref().unwrap_or("").trim();
    let estados = estados_a_consultar(consulta.estado.as_deref().unwrap_or("").trim());
    let sin_criterios = texto.is_empty()
        && entidad.is_empty()
        && consulta
            .provincia
            .as_deref()
            .unwrap_or("")
            .trim()
            .is_empty()
        && consulta.canton.as_deref().unwrap_or("").trim().is_empty()
        && consulta.estado.as_deref().unwrap_or("").trim().is_empty();
    if sin_criterios {
        return Ok(Vec::new());
    }
    let (http, base_limpia) = cliente_para_base(base, TIMEOUT_DESCARGA)?;
    let cookie = primar_sesion(&http, &format!("{base_limpia}/NCO/FrmNCOListado.cpe")).await;
    let pares_variantes = variantes_conjuntas_nic(texto, entidad);
    let mut acumulado: Vec<NecesidadSoce> = Vec::new();
    let mut vistos: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut primer_error: Option<CommandError> = None;
    for (t, e) in &pares_variantes {
        for estado_id in &estados {
            match buscar_necesidades_termino(&http, &base_limpia, &cookie, t, e, estado_id).await {
                Ok(filas) => {
                    for fila in filas {
                        if vistos.insert(fila.codigo.clone()) {
                            acumulado.push(fila);
                            if acumulado.len() >= TOPE_NIC {
                                break;
                            }
                        }
                    }
                }
                Err(e) => {
                    if primer_error.is_none() {
                        primer_error = Some(e);
                    }
                }
            }
            if acumulado.len() >= TOPE_NIC {
                break;
            }
        }
        if acumulado.len() >= TOPE_NIC {
            break;
        }
    }

    // Reintentos tolerantes si la búsqueda exacta no devolvió nada:
    // - el nombre del ente escrito en el campo de texto libre (el portal
    //   solo lo encuentra en la columna Entidad),
    // - la entidad recortada a sus primeras palabras (sufijos, siglas o
    //   diferencias al final del nombre registrado).
    if acumulado.is_empty() {
        let mut alternativas: Vec<(String, String)> = Vec::new();
        let palabras_texto: Vec<&str> = texto.split_whitespace().collect();
        if entidad.is_empty() && palabras_texto.len() >= 2 {
            alternativas.extend(variantes_conjuntas_nic("", texto));
        }
        let palabras_entidad: Vec<&str> = entidad.split_whitespace().collect();
        if palabras_entidad.len() > 4 {
            let corta = palabras_entidad[..4].join(" ");
            alternativas.extend(variantes_conjuntas_nic(texto, &corta));
        }
        for (t, e) in alternativas {
            let estado_retry = estados.first().map(String::as_str).unwrap_or("");
            if let Ok(filas) =
                buscar_necesidades_termino(&http, &base_limpia, &cookie, &t, &e, estado_retry).await
            {
                for fila in filas {
                    if vistos.insert(fila.codigo.clone()) {
                        acumulado.push(fila);
                        if acumulado.len() >= TOPE_NIC {
                            break;
                        }
                    }
                }
            }
            if !acumulado.is_empty() {
                break;
            }
        }
    }

    if acumulado.is_empty() {
        if let Some(e) = primer_error {
            return Err(e);
        }
    }
    Ok(acumulado)
}

/// Una fila IC desde su objeto JSON (claves cortas del endpoint).
fn infima_desde_json(obj: &serde_json::Value) -> Option<InfimaSoce> {
    let cantidad = numero_campo_json(obj, "ca");
    let costo_unitario = numero_campo_json(obj, "t");
    let valor = match (cantidad, costo_unitario) {
        (Some(c), Some(t)) => Some((c * t * 10000.0).round() / 10000.0),
        _ => None,
    };
    let infima = InfimaSoce {
        numero_factura: texto_campo_json(obj, "n"),
        fecha_factura: texto_campo_json(obj, "f"),
        cpc: texto_campo_json(obj, "c"),
        descripcion_cpc: texto_campo_json(obj, "d"),
        razon_social: texto_campo_json(obj, "r"),
        objeto_compra: texto_campo_json(obj, "co"),
        cantidad,
        costo_unitario,
        valor,
        justificativo: texto_campo_json(obj, "j"),
        tipo_compra: texto_campo_json(obj, "ct"),
        responsable: texto_campo_json(obj, "nom"),
    };
    let todo_vacio = infima.numero_factura.is_none()
        && infima.cpc.is_none()
        && infima.objeto_compra.is_none()
        && infima.razon_social.is_none()
        && infima.cantidad.is_none()
        && infima.costo_unitario.is_none();
    if todo_vacio { None } else { Some(infima) }
}

/// Parsea el payload IC: el JSON del header `X-JSON` de Prototype
/// (envuelto en paréntesis: `([…])`) o un arreglo JSON directo. Tope: 500.
pub fn parsear_infimas_soce(payload: &str) -> Vec<InfimaSoce> {
    let limpio = payload
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')')
        .trim();
    let Ok(valor) = serde_json::from_str::<serde_json::Value>(limpio) else {
        return Vec::new();
    };
    let Some(arr) = valor.as_array() else {
        return Vec::new();
    };
    let mut salida: Vec<InfimaSoce> = Vec::new();
    for fila in arr {
        if let Some(i) = infima_desde_json(fila) {
            salida.push(i);
            if salida.len() >= 500 {
                break;
            }
        }
    }
    salida
}

/// Tope de filas por variante de tilde en la búsqueda IC: una palabra
/// amplia («ADQUISICION») trae miles de filas en el portal; sin tope se
/// paginaban 25 páginas secuenciales (~48 s en vivo). 100 filas (5
/// páginas) por variante bastan para la lista de la vista.
const TOPE_IC_POR_VARIANTE: usize = 100;

/// Tope global fusionado de la búsqueda IC (tras unir variantes).
const TOPE_IC_GLOBAL: usize = 200;

/// Ventana de fechas por defecto del formulario IC: últimos ~2 años.
/// Verificado en vivo (2026-12-16): el portal honra `f_inicio` mayor a
/// 6 meses — «ADQUISICION» contó 39 231 con 730 días vs 8 553 con 182, y
/// la fecha mínima de la última página fue exactamente `f_inicio` en
/// ambas ventanas.
fn ventana_fechas_ic() -> (String, String) {
    let hoy = chrono::Utc::now().date_naive();
    let inicio = hoy - chrono::TimeDelta::days(730);
    (
        inicio.format("%Y-%m-%d").to_string(),
        hoy.format("%Y-%m-%d").to_string(),
    )
}

/// Busca ínfimas cuantía registradas en el buscador público IC del SOCE.
/// Sin factura/CPC/objeto ⇒ lista vacía sin tocar la red (el frontend
/// aplica la misma regla). Pagina de 20 en 20 (tamaño fijo de la página)
/// hasta agotar resultados o el tope por variante ([`TOPE_IC_POR_VARIANTE`]).
pub async fn buscar_infimas_soce(
    consulta: &BusquedaInfimaSoce,
) -> Result<Vec<InfimaSoce>, CommandError> {
    buscar_infimas_soce_en(BASE_PROD, consulta).await
}

/// Una búsqueda IC con UN objeto tal cual: pagina de 20 en 20 hasta
/// agotar resultados o el tope dado ([`TOPE_IC_POR_VARIANTE`] en el llamador).
async fn buscar_infimas_una_variante(
    http: &reqwest::Client,
    url: &str,
    cookie: &str,
    consulta: &BusquedaInfimaSoce,
    tope: usize,
) -> Result<Vec<InfimaSoce>, CommandError> {
    let factura = consulta.factura.as_deref().unwrap_or("").trim();
    let cpc = consulta.cpc.as_deref().unwrap_or("").trim();
    let objeto = consulta.objeto.as_deref().unwrap_or("").trim();
    let tipo_compra = consulta.tipo_compra.as_deref().unwrap_or("").trim();
    let entidad = consulta.entidad.as_deref().unwrap_or("").trim();
    let (f_inicio_def, f_fin_def) = ventana_fechas_ic();
    let (f_inicio, f_fin) = match validar_fechas_ic(
        consulta.fecha_desde.as_deref(),
        consulta.fecha_hasta.as_deref(),
    )? {
        (Some(d), None) => (d, f_fin_def),
        (None, Some(h)) => (f_inicio_def, h),
        (Some(d), Some(h)) => (d, h),
        (None, None) => (f_inicio_def, f_fin_def),
    };

    let mut acumulado: Vec<InfimaSoce> = Vec::new();
    let mut offset = 0usize;
    loop {
        let pares: Vec<(String, String)> = vec![
            ("__class".to_string(), "TcomInfima".to_string()),
            ("__action".to_string(), "buscarInfimaxEntidad".to_string()),
            ("txtEntidadContratante".to_string(), entidad.to_string()),
            ("cmbEntidad".to_string(), String::new()),
            ("txtNroFactInfima".to_string(), factura.to_string()),
            ("txtIdProducto".to_string(), cpc.to_string()),
            ("txtObsInfima".to_string(), objeto.to_string()),
            ("txtCodTipoCompraTab".to_string(), "176".to_string()),
            ("txtCodTipoCompra".to_string(), tipo_compra.to_string()),
            ("txtMes".to_string(), "0".to_string()),
            ("txtAnio".to_string(), "0".to_string()),
            ("f_inicio".to_string(), f_inicio.clone()),
            ("f_fin".to_string(), f_fin.clone()),
            ("count".to_string(), String::new()),
            ("paginaActual".to_string(), offset.to_string()),
            ("estado".to_string(), String::new()),
            ("trx".to_string(), String::new()),
        ];
        let (cuerpo, x_json) =
            post_form_cuerpo(http, url, &pares, cookie, crate::sercop::MAX_BYTES_PROD)
                .await
                .map_err(|_| error_busqueda_soce())?;
        let payload = match &x_json {
            Some(x) if !x.trim().is_empty() => x.clone(),
            _ => bytes_a_texto(cuerpo),
        };
        let pagina = parsear_infimas_soce(&payload);
        let es_ultima = pagina.len() < 20;
        for fila in pagina {
            if acumulado.len() >= tope {
                break;
            }
            acumulado.push(fila);
        }
        if es_ultima || acumulado.len() >= tope {
            break;
        }
        offset += 20;
    }
    Ok(acumulado)
}

/// Como [`buscar_infimas_soce`] pero con base configurable (tests).
/// POST a `{base}/servicio/interfazWeb.php` (`__class=TcomInfima`,
/// `__action=buscarInfimaxEntidad`, mismos campos serializados del
/// formulario público), con sesión cebada desde el formulario IC. El
/// resultado viaja en el header `X-JSON` (Prototype); si no viniera, se
/// usa el cuerpo como respaldo.
///
/// El buscador IC es sensible a tildes (verificado en vivo: conteos
/// distintos para «VEHICULOS» y «VEHÍCULOS»), así que si el objeto tiene
/// variantes de tilde se pagina por cada una y se fusiona deduplicando
/// por factura+CPC+fecha+objeto (tope global [`TOPE_IC_GLOBAL`]); si una
/// variante falla y otra responde, se continúa con la sana.
pub(crate) async fn buscar_infimas_soce_en(
    base: &str,
    consulta: &BusquedaInfimaSoce,
) -> Result<Vec<InfimaSoce>, CommandError> {
    let factura = consulta.factura.as_deref().unwrap_or("").trim();
    let cpc = consulta.cpc.as_deref().unwrap_or("").trim();
    let objeto = consulta.objeto.as_deref().unwrap_or("").trim();
    let entidad = consulta.entidad.as_deref().unwrap_or("").trim();
    let sin_fechas = consulta
        .fecha_desde
        .as_deref()
        .unwrap_or("")
        .trim()
        .is_empty()
        && consulta
            .fecha_hasta
            .as_deref()
            .unwrap_or("")
            .trim()
            .is_empty();
    if factura.is_empty() && cpc.is_empty() && objeto.is_empty() && entidad.is_empty() && sin_fechas
    {
        return Ok(Vec::new());
    }
    // Fechas inválidas se rechazan antes de cualquier petición (la
    // validación completa vuelve a correr por variante en el envío).
    validar_fechas_ic(
        consulta.fecha_desde.as_deref(),
        consulta.fecha_hasta.as_deref(),
    )?;
    let (http, base_limpia) = cliente_para_base(base, TIMEOUT_DESCARGA)?;
    let cookie = primar_sesion(&http, &format!("{base_limpia}/IC/buscarInfima.cpe")).await;
    let url = format!("{base_limpia}/servicio/interfazWeb.php");

    let variantes = if objeto.is_empty() {
        vec![String::new()]
    } else {
        crate::sercop::variantes_busqueda(objeto)
    };
    if variantes.len() <= 1 {
        return buscar_infimas_una_variante(&http, &url, &cookie, consulta, TOPE_IC_POR_VARIANTE)
            .await;
    }
    let mut acumulado: Vec<InfimaSoce> = Vec::new();
    let mut vistos: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut primer_error: Option<CommandError> = None;
    for variante in &variantes {
        let mut consulta_v = consulta.clone();
        consulta_v.objeto = Some(variante.clone());
        match buscar_infimas_una_variante(&http, &url, &cookie, &consulta_v, TOPE_IC_POR_VARIANTE)
            .await
        {
            Ok(filas) => {
                for fila in filas {
                    let clave = format!(
                        "{}|{}|{}|{}",
                        fila.numero_factura.as_deref().unwrap_or(""),
                        fila.cpc.as_deref().unwrap_or(""),
                        fila.fecha_factura.as_deref().unwrap_or(""),
                        fila.objeto_compra.as_deref().unwrap_or("")
                    );
                    if vistos.insert(clave) {
                        acumulado.push(fila);
                        if acumulado.len() >= TOPE_IC_GLOBAL {
                            break;
                        }
                    }
                }
            }
            Err(e) => {
                if primer_error.is_none() {
                    primer_error = Some(e);
                }
            }
        }
        if acumulado.len() >= TOPE_IC_GLOBAL {
            break;
        }
    }
    if acumulado.is_empty() {
        if let Some(e) = primer_error {
            return Err(e);
        }
    }
    Ok(acumulado)
}

/// ¿La URL es https del host único del SOCE? (envoltura pública para el
/// análisis remoto en `analisis.rs`).
pub(crate) fn url_soce_permitida_pub(url: &str) -> bool {
    url_soce_permitida(url)
}

/// Vista previa de un documento del portal: texto extraído acotado y/o
/// binario en base64 para incrustar (PDF/imagen). Espejo del tipo TS
/// `VistaPrevia`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VistaPrevia {
    pub nombre: String,
    pub extension: String,
    pub texto: Option<String>,
    pub texto_truncado: bool,
    pub pdf_base64: Option<String>,
    pub imagen_data_url: Option<String>,
}

/// Codifica en base64 estándar (alfabeto `A–Za–z0–9+/` con relleno `=`).
/// Implementación mínima propia: el crate no tiene dependencia `base64`
/// directa y esta ronda no agrega dependencias.
pub(crate) fn base64_codificar(bytes: &[u8]) -> String {
    const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut salida = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        salida.push(ALFABETO[((n >> 18) & 63) as usize] as char);
        salida.push(ALFABETO[((n >> 12) & 63) as usize] as char);
        salida.push(if chunk.len() > 1 {
            ALFABETO[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        salida.push(if chunk.len() > 2 {
            ALFABETO[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    salida
}

/// Decodifica base64 estándar estricto (inverso de [`base64_codificar`]):
/// longitud múltiplo de 4, alfabeto `A–Za–z0–9+/` y relleno `=` solo al
/// final (máx. 2). Cualquier otra forma ⇒ `None`.
pub(crate) fn base64_decodificar(texto: &str) -> Option<Vec<u8>> {
    fn valor(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes = texto.as_bytes();
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return None;
    }
    let pad = bytes.iter().rev().take_while(|&&b| b == b'=').count();
    if pad > 2 || bytes[..bytes.len() - pad].iter().any(|&b| b == b'=') {
        return None;
    }
    let mut salida = Vec::with_capacity(bytes.len() / 4 * 3);
    for quantum in bytes.chunks(4) {
        let mut vals = [0u32; 4];
        for (i, &b) in quantum.iter().enumerate() {
            vals[i] = if b == b'=' { 0 } else { valor(b)? };
        }
        let n = (vals[0] << 18) | (vals[1] << 12) | (vals[2] << 6) | vals[3];
        salida.push((n >> 16) as u8);
        if quantum[2] != b'=' {
            salida.push((n >> 8) as u8);
        }
        if quantum[3] != b'=' {
            salida.push(n as u8);
        }
    }
    Some(salida)
}

/// MIME de imagen por números mágicos (PNG/JPEG/GIF/WebP), si aplica.
fn mime_imagen(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

const MAX_TEXTO_VISTA_PREVIA: usize = 30_000;
const MAX_PDF_BASE64: usize = 8 * 1024 * 1024;
const MAX_IMAGEN_VISTA_PREVIA: usize = 5 * 1024 * 1024;

/// Vista previa de un documento del portal SOCE (producción: URL debe ser
/// https del host SOCE, misma validación que `descargar_bytes`).
pub async fn previsualizar_documento(url: &str, nombre: &str) -> Result<VistaPrevia, CommandError> {
    previsualizar_documento_en(HOST_BASE_PROD, url, nombre).await
}

/// Como [`previsualizar_documento`] pero con base configurable (tests).
/// Descarga con [`descargar_en`] (tope 25 MiB), detecta el tipo por
/// firma (PDF/imagen) o por extensión para ZIP/texto, extrae texto con
/// el extractor en hilo de `analisis` acotado a 30 000 caracteres
/// (`texto_truncado` = el texto extraído superaba ese tope) y devuelve
/// el binario en base64 solo para PDF ≤8 MiB e imagen ≤5 MiB. Falla de
/// extracción ⇒ `texto: None` (no error) salvo PDFs/imágenes, que igual
/// se previsualizan por su binario.
pub(crate) async fn previsualizar_documento_en(
    base: &str,
    url: &str,
    nombre: &str,
) -> Result<VistaPrevia, CommandError> {
    if base == HOST_BASE_PROD && !url_soce_permitida(url) {
        return Err(CommandError {
            codigo: "INVALID_FILE_TYPE".to_string(),
            mensaje: "URL no permitida.".to_string(),
        });
    }
    let bytes = descargar_en(base, url).await?;
    let extension = match nombre.rsplit('.').next() {
        Some(ext) if nombre.contains('.') => ext.trim().to_ascii_lowercase(),
        _ => String::new(),
    };
    let es_pdf = bytes.starts_with(b"%PDF");
    let mime_img = mime_imagen(&bytes);

    let ext_extraccion: Option<&str> = if mime_img.is_some() {
        None
    } else if es_pdf {
        Some("pdf")
    } else {
        match extension.as_str() {
            "docx" | "doc" | "xlsx" | "xls" | "ushay" => Some(extension.as_str()),
            "zip" => Some("ushay"),
            // RAR y otros binarios: el explorador de comprimidos se encarga.
            "rar" => None,
            // Texto y afines (md/csv/json/xml/…) SOLO si de verdad es texto:
            // nunca binario como texto (produce caracteres ilegibles).
            _ => {
                if crate::analisis::parece_texto(&bytes) {
                    Some("txt")
                } else {
                    None
                }
            }
        }
    };
    let (mut texto, mut texto_truncado) = (None, false);
    if let Some(ext) = ext_extraccion {
        if let Ok(extraido) = crate::analisis::extraer_texto_bytes_seguro(&bytes, ext) {
            if !extraido.trim().is_empty() {
                let total = extraido.chars().count();
                texto_truncado = total > MAX_TEXTO_VISTA_PREVIA;
                texto = Some(extraido.chars().take(MAX_TEXTO_VISTA_PREVIA).collect());
            }
        }
    }
    let pdf_base64 = if es_pdf && bytes.len() <= MAX_PDF_BASE64 {
        Some(base64_codificar(&bytes))
    } else {
        None
    };
    let imagen_data_url = match mime_img {
        Some(mime) if bytes.len() <= MAX_IMAGEN_VISTA_PREVIA => {
            Some(format!("data:{mime};base64,{}", base64_codificar(&bytes)))
        }
        _ => None,
    };
    Ok(VistaPrevia {
        nombre: nombre.to_string(),
        extension,
        texto,
        texto_truncado,
        pdf_base64,
        imagen_data_url,
    })
}

/// Categoría de la fila: último `<th>` de GRUPO del segmento. Se descartan
/// los encabezados de columna («Descripción del Archivo», «Descargar
/// Archivo») y textos vacíos.
fn extraer_categoria(segmento: &str) -> Option<String> {
    let bajo = segmento.to_lowercase();
    let mut categoria: Option<String> = None;
    let mut desde = 0usize;
    while let Some(rel) = bajo[desde..].find("<th") {
        let inicio = desde + rel;
        let Some(mayor) = bajo[inicio..].find('>') else {
            break;
        };
        let contenido_desde = inicio + mayor + 1;
        let Some(cierre_rel) = bajo[contenido_desde..].find("</th") else {
            break;
        };
        let cierre = contenido_desde + cierre_rel;
        let texto = texto_limpio(&segmento[contenido_desde..cierre]);
        if !texto.is_empty() {
            let t = texto.to_lowercase();
            let es_columna = t.starts_with("descripci")
                || t.starts_with("descargar")
                || t.contains("del archivo");
            if !es_columna {
                categoria = Some(texto);
            }
        }
        desde = cierre + 3;
    }
    categoria
}

/// Nombre de la fila: último `<div align="left">…</div>` no vacío del
/// segmento (la celda de descripción). Se rechazan textos que huelen a
/// envoltura (largos o con el encabezado de columnas) para no mostrar el
/// contenido de un div externo como si fuera el nombre del archivo.
fn extraer_nombre(segmento: &str) -> Option<String> {
    let bajo = segmento.to_lowercase();
    let mut nombre: Option<String> = None;
    let mut desde = 0usize;
    while let Some(rel) = bajo[desde..].find("<div") {
        let inicio = desde + rel;
        let Some(mayor) = bajo[inicio..].find('>') else {
            break;
        };
        let etiqueta = &bajo[inicio..inicio + mayor];
        let contenido_desde = inicio + mayor + 1;
        if etiqueta.contains("align") && etiqueta.contains("left") {
            if let Some(cierre_rel) = bajo[contenido_desde..].find("</div") {
                let cierre = contenido_desde + cierre_rel;
                let texto = texto_limpio(&segmento[contenido_desde..cierre]);
                if !texto.is_empty()
                    && texto.chars().count() <= 120
                    && !texto.to_lowercase().contains("descargar archivo")
                {
                    nombre = Some(texto);
                }
                // OJO: no saltar al cierre — un div envolvente
                // (`<div align="left">` externo) contiene a la celda del
                // nombre, y saltar perdería esa celda interior.
                desde = contenido_desde;
                continue;
            }
        }
        desde = contenido_desde;
    }
    nombre
}

/// Campo del tooltip `overlib('…')` dentro del `<a>`: busca el primer
/// marcador que aparezca y captura hasta el próximo `<`, `'` o `"` (en la
/// muestra: `…</strong> CORTO<br>` para razón/usuario y
/// `…</strong> 2026-12-10 15:00:01', ABOVE` para fecha).
fn campo_tooltip(ventana: &str, marcadores: &[&str]) -> Option<String> {
    for marcador in marcadores {
        if let Some(pos) = ventana.find(marcador) {
            let resto = &ventana[pos + marcador.len()..];
            let fin = resto
                .find(|c: char| c == '<' || c == '\'' || c == '"')
                .unwrap_or(resto.len());
            let texto = texto_limpio(&resto[..fin]);
            if !texto.is_empty() {
                return Some(texto);
            }
        }
    }
    None
}

/// `2026-12-10 15:00:01` → `2026-12-10T15:00:01` (solo el primer espacio):
/// el frontend formatea con `Date`, que en Chromium/WebView2 parsea el
/// separador `T` de forma fiable.
fn normalizar_fecha(fecha: &str) -> String {
    match fecha.find([' ', '\t']) {
        Some(pos) if !fecha[..pos].contains('T') => {
            let mut salida = String::with_capacity(fecha.len());
            salida.push_str(&fecha[..pos]);
            salida.push('T');
            salida.push_str(fecha[pos + 1..].trim_start());
            salida
        }
        _ => fecha.to_string(),
    }
}

/// Quita etiquetas HTML, desescapa entidades y colapsa espacios.
fn texto_limpio(crudo: &str) -> String {
    let sin_etiquetas = quitar_etiquetas(crudo);
    let desescapado = desescapar_html(&sin_etiquetas);
    desescapado.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn quitar_etiquetas(crudo: &str) -> String {
    let mut salida = String::with_capacity(crudo.len());
    let mut chars = crudo.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            // Salta hasta el '>' inclusive; sin cierre se descarta el resto.
            let mut cerrada = false;
            for siguiente in chars.by_ref() {
                if siguiente == '>' {
                    cerrada = true;
                    break;
                }
            }
            if !cerrada {
                break;
            }
        } else {
            salida.push(c);
        }
    }
    salida
}

/// Desescapa entidades HTML frecuentes: vocales acentuadas y ñ/ü con
/// nombre (`&oacute;`, `&ntilde;`, `&amp;`, …) y numéricas decimales
/// (`&#233;`) o hexadecimales (`&#xE9;`). Las desconocidas quedan tal cual.
fn desescapar_html(texto: &str) -> String {
    let mut salida = String::with_capacity(texto.len());
    let mut chars = texto.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '&' {
            salida.push(c);
            continue;
        }
        // Entidad: hasta el primer ';' dentro de una ventana corta.
        let mut entidad = String::new();
        let mut cerrada = false;
        for siguiente in chars.by_ref() {
            if siguiente == ';' {
                cerrada = true;
                break;
            }
            entidad.push(siguiente);
            if entidad.len() > 10 {
                break;
            }
        }
        match (cerrada, caracter_de_entidad(&entidad)) {
            (true, Some(reemplazo)) => salida.push(reemplazo),
            _ => {
                salida.push('&');
                salida.push_str(&entidad);
                if cerrada {
                    salida.push(';');
                }
            }
        }
    }
    salida
}

fn caracter_de_entidad(entidad: &str) -> Option<char> {
    if let Some(decimal) = entidad.strip_prefix('#') {
        let numero = if let Some(hex) = decimal.strip_prefix(['x', 'X']) {
            u32::from_str_radix(hex, 16).ok()
        } else {
            decimal.parse::<u32>().ok()
        };
        return numero.and_then(char::from_u32);
    }
    let caracter = match entidad {
        "aacute" => 'á',
        "eacute" => 'é',
        "iacute" => 'í',
        "oacute" => 'ó',
        "uacute" => 'ú',
        "Aacute" => 'Á',
        "Eacute" => 'É',
        "Iacute" => 'Í',
        "Oacute" => 'Ó',
        "Uacute" => 'Ú',
        "ntilde" => 'ñ',
        "Ntilde" => 'Ñ',
        "uuml" => 'ü',
        "Uuml" => 'Ü',
        "agrave" => 'à',
        "egrave" => 'è',
        "igrave" => 'ì',
        "ograve" => 'ò',
        "ugrave" => 'ù',
        "Agrave" => 'À',
        "Egrave" => 'È',
        "Igrave" => 'Ì',
        "Ograve" => 'Ò',
        "Ugrave" => 'Ù',
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "iexcl" => '¡',
        "iquest" => '¿',
        "ordm" => 'º',
        "ordf" => 'ª',
        _ => return None,
    };
    Some(caracter)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    /// Extracto (primeros 2 grupos) de la captura viva
    /// `soce-tab-num.html` (id numérico `2038476,`): pliego USHAY +
    /// «Archivo opcional»/IDN.
    const FIXTURE: &str = include_str!("../tests/fixtures/soce_tab_documentos.html");

    /// Extracto (página 1, primeras 2 entradas) de la captura viva
    /// `soce-preguntas.html` (proceso `SIE-CNT-005-2009-001`).
    const FIXTURE_PREGUNTAS: &str = include_str!("../tests/fixtures/soce_preguntas.html");

    /// Bloque de entrada con la forma viva (etiquetas con `&oacute;`).
    fn entrada_pregunta_html(pregunta: &str, respuesta: &str, fecha: &str) -> String {
        format!(
            "<td class=\"cuerpo\"><p><span class=\"marcaRoja\">Pregunta N</span></p>\
             <p><span class=\"tituloAzulPq\">Pregunta / Aclaraci&oacute;n :</span> {pregunta}<br></p>\
             <p><span class=\"tituloAzulPq\">Respuesta / Aclaraci&oacute;n :</span>: {respuesta}<br></p>\
             <p><span class=\"tituloAzulPq\">Fecha Pregunta </span>: {fecha}<br></p>\
             <p><span class=\"tituloAzulPq\">Archivo(s) Relacionado(s) :</span> </p></td>"
        )
    }

    /// Encabezado SOCE con el código visible del proceso.
    fn encabezado_html(codigo_visible: &str) -> String {
        format!("<td><span>CÓDIGO:</span></td><td>{codigo_visible}</td>")
    }

    #[test]
    fn id_numerico_tabla() {
        let casos: &[(&str, Option<&str>)] = &[
            ("SIE-HGLPS-2026-020-2038476", Some("2038476")),
            ("CE-20260002969199-2455", Some("2455")),
            ("2038476", Some("2038476")),
            ("  SIE-HGLPS-2026-020-2038476  ", Some("2038476")),
            ("SIE-ABC", None),
            ("", None),
            ("   ", None),
            ("SIE-2026-ABC", None),
            ("SIE-2026-", None),
        ];
        for (codigo, esperado) in casos {
            assert_eq!(
                id_numerico(codigo).as_deref(),
                *esperado,
                "codigo={codigo:?}"
            );
        }
    }

    #[test]
    fn parsea_fixture_viva() {
        let docs = parsear_documentos_soce(FIXTURE);
        assert!(docs.len() >= 2, "se esperaban >=2 documentos: {docs:?}");
        let primero = &docs[0];
        assert!(
            primero.nombre.contains("contratacion_pli_subinv"),
            "nombre inesperado: {}",
            primero.nombre
        );
        assert!(
            primero
                .categoria
                .as_deref()
                .is_some_and(|c| c.contains("USHAY") || c.contains("Pliego")),
            "categoria inesperada: {:?}",
            primero.categoria
        );
        assert!(
            primero.url.starts_with(
                "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/PC/bajarArchivo.cpe?Archivo="
            ),
            "url inesperada: {}",
            primero.url
        );
        assert!(
            primero
                .fecha
                .as_deref()
                .is_some_and(|f| f.starts_with("2026-12-10")),
            "fecha inesperada: {:?}",
            primero.fecha
        );
        assert!(
            primero.fecha.as_deref() == Some("2026-12-10T15:00:01"),
            "fecha normalizada inesperada: {:?}",
            primero.fecha
        );
        assert!(
            primero
                .subido_por
                .as_deref()
                .is_some_and(|u| u.contains("jmontalvo86")),
            "usuario inesperado: {:?}",
            primero.subido_por
        );
        assert!(
            primero
                .razon_social
                .as_deref()
                .is_some_and(|r| r.contains("LIBORIO PANCHANA")),
            "razon social inesperada: {:?}",
            primero.razon_social
        );
        let segundo = &docs[1];
        assert_eq!(segundo.nombre, "IDN");
        assert!(
            segundo
                .categoria
                .as_deref()
                .is_some_and(|c| c.contains("opcional")),
            "categoria inesperada: {:?}",
            segundo.categoria
        );
    }

    #[test]
    fn parser_tolera_comillas_dobles_y_sin_anclas() {
        assert!(parsear_documentos_soce("").is_empty());
        assert!(parsear_documentos_soce("<p>sin documentos</p>").is_empty());
        let html = r#"<table id="rounded-corner"><tr><th> Archivo de prueba </th></tr></table>
<table><tr><th> Descripci&oacute;n del Archivo </th><th width="20%"> Descargar Archivo</th></tr>
<tr><td><div align="left"> ficha t&eacute;cnica.pdf </div></td>
<td><div align="center"><a href="../PC/bajarArchivo.cpe?Archivo=TOKEN123," onmouseover="return overlib('<strong>Raz&oacute;n Social:</strong> ENTIDAD UNO<br><strong>Usuario:</strong> ana.p<br><strong>Fecha:</strong> 2026-01-02 03:04:05', ABOVE);"><img src='../img/bajar.gif' /></a></div></td></tr></table>"#;
        let docs = parsear_documentos_soce(html);
        assert_eq!(docs.len(), 1, "{docs:?}");
        assert_eq!(docs[0].nombre, "ficha técnica.pdf");
        assert_eq!(docs[0].categoria.as_deref(), Some("Archivo de prueba"));
        assert_eq!(docs[0].subido_por.as_deref(), Some("ana.p"));
        assert_eq!(docs[0].fecha.as_deref(), Some("2026-01-02T03:04:05"));
        assert!(docs[0].url.ends_with("Archivo=TOKEN123,"));
    }

    #[test]
    fn desescapa_entidades_frecuentes() {
        assert_eq!(
            desescapar_html("Resoluci&oacute;n &ntilde; &#233; &amp; &#xE9;"),
            "Resolución ñ é & é"
        );
    }

    #[tokio::test]
    async fn documentos_soce_en_mock_id_numerico_con_coma() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/ProcesoContratacion/tab.php"))
            .and(query_param("tab", "6"))
            .and(query_param("id", "2038476,"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(FIXTURE.to_string(), "text/html; charset=utf-8"),
            )
            .mount(&server)
            .await;

        let docs = documentos_soce_en(&server.uri(), "SIE-HGLPS-2026-020-2038476")
            .await
            .expect("la pestaña pública debe listar documentos");
        assert!(docs.len() >= 2, "{docs:?}");
        assert!(docs[0].nombre.contains("contratacion_pli_subinv"));
        let peticiones = server.received_requests().await.expect("peticiones");
        assert_eq!(peticiones.len(), 1);
        let id_recibido = peticiones[0]
            .url
            .query_pairs()
            .find(|(k, _)| k == "id")
            .map(|(_, v)| v.into_owned());
        assert_eq!(id_recibido.as_deref(), Some("2038476,"));
    }

    #[test]
    fn html_pertenece_a_recorta_sufijo_numerico() {
        let html = encabezado_html("SIE-HGLPS-2026-020");
        assert!(html_pertenece_a(&html, "SIE-HGLPS-2026-020-2038476"));
        assert!(html_pertenece_a(&html, "SIE-HGLPS-2026-020"));
        assert!(!html_pertenece_a(&html, "SIE-OTRO-2026-020-9999"));
        assert!(!html_pertenece_a(&html, ""));
        // Sin sufijo numérico la base es el código completo.
        assert_eq!(base_codigo("SIE-CNT-005-2009-001"), "SIE-CNT-005-2009");
        assert_eq!(base_codigo("CE-20260002969199-2455"), "CE-20260002969199");
        assert_eq!(base_codigo("SIE-ABC"), "SIE-ABC");
    }

    #[test]
    fn parsea_fixture_preguntas_viva() {
        let entradas = parsear_preguntas(FIXTURE_PREGUNTAS);
        assert_eq!(entradas.len(), 2, "{entradas:?}");
        let primera = &entradas[0];
        assert!(
            primera.pregunta.contains("ACLARACION"),
            "pregunta inesperada: {}",
            primera.pregunta
        );
        assert!(
            primera
                .respuesta
                .as_deref()
                .is_some_and(|r| r.contains("PLIEGOS")),
            "respuesta inesperada: {:?}",
            primera.respuesta
        );
        assert!(
            primera
                .fecha_pregunta
                .as_deref()
                .is_some_and(|f| f.starts_with("2009-02-28")),
            "fecha inesperada: {:?}",
            primera.fecha_pregunta
        );
        assert_eq!(primera.archivos.len(), 1, "{primera:?}");
        assert!(
            primera.archivos[0].nombre.contains("Pliegos 005.pdf"),
            "archivo inesperado: {:?}",
            primera.archivos[0]
        );
        assert!(
            primera.archivos[0].url.as_deref().is_some_and(
                |u| u.ends_with("Archivo=eLD9-T3dfUmZmYWPTf0KBOT-t1NcCHN9kF57N9qjCE4,")
            ),
            "url inesperada: {:?}",
            primera.archivos[0].url
        );
        assert!(
            entradas[1].pregunta.contains("proporcionar los pliegos"),
            "segunda pregunta inesperada: {}",
            entradas[1].pregunta
        );
        assert!(entradas[1].archivos.is_empty(), "{entradas:?}");
        assert!(
            parsear_preguntas(
                "<p>No se han realizado preguntas en este Proceso de Contratación</p>"
            )
            .is_empty()
        );
    }

    #[test]
    fn paginas_siguientes_dedupe_por_pagina_y_ordena() {
        let paginas = paginas_siguientes(FIXTURE_PREGUNTAS);
        let numeros: Vec<u32> = paginas.iter().map(|(_, n)| *n).collect();
        assert_eq!(numeros, vec![2, 3, 4], "{paginas:?}");
        assert!(
            paginas[0].0.starts_with(
                "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/PC/pregunta.cpe?id="
            ),
            "{}",
            paginas[0].0
        );
        // Misma página dos veces con tokens distintos: gana la primera.
        let html = "<a href='pregunta.cpe?id=TOKENPRIMERO,&pagina=2 '>2</a> \
                    <a href='pregunta.cpe?id=TOKENSEGUNDO,&pagina=2'> <img></a> \
                    <a href=\"pregunta.cpe?id=TOKEN3,&amp;pagina=3\">3</a>";
        let paginas = paginas_siguientes(html);
        assert_eq!(paginas.len(), 2, "{paginas:?}");
        assert!(
            paginas[0].0.contains("id=TOKENPRIMERO,"),
            "{}",
            paginas[0].0
        );
        assert_eq!(paginas[1].1, 3);
    }

    #[tokio::test]
    async fn documentos_soce_en_guarda_documentos_de_otro_proceso() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/ProcesoContratacion/tab.php"))
            .and(query_param("id", "123456,"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(FIXTURE.to_string(), "text/html; charset=utf-8"),
            )
            .mount(&server)
            .await;
        // El fixture es de SIE-HGLPS-2026-020: para otro código (con ID
        // confiable ≥6 dígitos, que sí llega a la red) la guarda de
        // pertenencia devuelve lista vacía (jamás documentos ajenos).
        let docs = documentos_soce_en(&server.uri(), "SIE-OTRO-2026-099-123456")
            .await
            .expect("la guarda devuelve vacío, no error");
        assert!(docs.is_empty(), "{docs:?}");
        let peticiones = server.received_requests().await.expect("peticiones");
        assert!(
            !peticiones.is_empty(),
            "con ID confiable sí hubo petición (y luego el resolver, sin mock ⇒ 404)"
        );
    }

    /// Muestra recortada de la pestaña 3 (productos) capturada en vivo.
    const FIXTURE_TAB3: &str = include_str!("../tests/fixtures/soce_tab3_productos.html");

    /// Muestra recortada de la pestaña 1 (ficha) capturada en vivo.
    const FIXTURE_TAB1: &str = include_str!("../tests/fixtures/soce_tab1_ficha.html");

    #[test]
    fn parsea_filas_pc_y_tabs_vivas() {
        let payload = "([{\"c\":\"SIE-HPDA-2025-026\",\"i\":\"TOKENHPDA,\",\"v\":2,\"g\":\"Finalizada\",\"p\":\"94250.000000\",\"t\":\"386\"}])";
        let filas = parsear_filas_pc(payload);
        assert_eq!(filas.len(), 1, "{filas:?}");
        assert_eq!(filas[0].codigo, "SIE-HPDA-2025-026");
        assert_eq!(filas[0].token, "TOKENHPDA");
        assert_eq!(filas[0].estado.as_deref(), Some("Finalizada"));
        assert_eq!(filas[0].presupuesto, Some(94250.0));
        assert_eq!(filas[0].version.as_deref(), Some("2"));

        let productos = parsear_productos_tab3(FIXTURE_TAB3);
        assert_eq!(productos.len(), 1, "{productos:?}");
        assert_eq!(productos[0].lote.as_deref(), Some("Lote 1"));
        assert_eq!(productos[0].cpc.as_deref(), Some("8533001110"));
        assert_eq!(productos[0].cantidad, Some(1.0));
        assert_eq!(
            productos[0].descripcion.as_deref(),
            Some(
                "LIMPIEZA Y DESINFECCION DE HOSPITALES DE PRIMER Y SEGUNDO NIVEL INCLUYE AREAS CRITICAS"
            )
        );
        assert_eq!(productos[0].precio_unitario, Some(172076.70));
        assert_eq!(productos[0].subtotal, Some(172076.70));

        let ficha = parsear_ficha_tab1(FIXTURE_TAB1);
        assert_eq!(
            ficha.estado.as_deref(),
            Some("Preguntas, Respuestas y Aclaraciones")
        );
        assert_eq!(ficha.presupuesto_referencial, Some(172076.70));
    }

    /// Monta el buscador PC (cebado + count + filas) para un código visible.
    async fn montar_resolver_pc(server: &MockServer, codigo_visible: &str, token: &str) {
        Mock::given(method("GET"))
            .and(path("/PC/buscarProceso.cpe"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(
                        "<input type=\"hidden\" name=\"csrf_token\" value=\"CSRFTEST\"/>",
                    )
                    .append_header("Set-Cookie", "mySESSIONID=test123; Path=/"),
            )
            .mount(server)
            .await;
        Mock::given(method("POST"))
            .and(path("/servicio/interfazWeb.php"))
            .and(wiremock::matchers::body_string_contains(
                "__action=buscarProcesoxEntidadCount",
            ))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw("\r\n", "text/html")
                    .append_header("X-JSON", "{\"count\":\"1\"}"),
            )
            .mount(server)
            .await;
        let filas = format!(
            "[{{\"c\":\"{codigo_visible}\",\"i\":\"{token},\",\"v\":2,\"g\":\"Finalizada\",\"p\":\"100\"}}]"
        );
        Mock::given(method("POST"))
            .and(path("/servicio/interfazWeb.php"))
            .and(wiremock::matchers::body_string_contains(
                "__action=buscarProcesoxEntidad&",
            ))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw("\r\n", "text/html")
                    .append_header("X-JSON", format!("({filas})")),
            )
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn documentos_cae_al_token_resuelto_si_sufijo_es_ajeno() {
        let server = MockServer::start().await;
        // Sufijo 2728: el portal responde otro proceso (guarda lo rechaza)…
        Mock::given(method("GET"))
            .and(path("/ProcesoContratacion/tab.php"))
            .and(query_param("tab", "6"))
            .and(query_param("id", "2728,"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                encabezado_html("SRI-NAC-B-2008-0039"),
                "text/html; charset=utf-8",
            ))
            .mount(&server)
            .await;
        // …y el token resuelto por código visible trae la pestaña buena.
        Mock::given(method("GET"))
            .and(path("/ProcesoContratacion/tab.php"))
            .and(query_param("tab", "6"))
            .and(query_param("id", "TOKRESUELTO1,"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(FIXTURE.to_string(), "text/html; charset=utf-8"),
            )
            .mount(&server)
            .await;
        montar_resolver_pc(&server, "SIE-HGLPS-2026-020", "TOKRESUELTO1").await;

        let docs = documentos_soce_en(&server.uri(), "SIE-HGLPS-2026-020-2728")
            .await
            .expect("el flujo con token resuelto debe responder");
        assert!(docs.len() >= 2, "{docs:?}");
        assert!(docs[0].nombre.contains("contratacion_pli_subinv"));
        let peticiones = server.received_requests().await.expect("peticiones");
        assert!(
            peticiones
                .iter()
                .any(|r| r.url.path() == "/servicio/interfazWeb.php"),
            "debió consultar el buscador PC: {:?}",
            peticiones.iter().map(|r| r.url.path()).collect::<Vec<_>>()
        );
    }

    #[tokio::test]
    async fn url_soce_directa_usa_token_resuelto() {
        let server = MockServer::start().await;
        // La ficha con el sufijo responde otro proceso (guarda falla)…
        Mock::given(method("GET"))
            .and(path("/PC/informacionProcesoContratacion2.cpe"))
            .and(query_param("idSoliCompra", "9999,"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                encabezado_html("OTRO-PROCESO-2020-001"),
                "text/html; charset=utf-8",
            ))
            .mount(&server)
            .await;
        montar_resolver_pc(&server, "SIE-HPDA-2025-026", "TOKHPDA9").await;

        let url = url_soce_directa_en(&server.uri(), "SIE-HPDA-2025-026-9999")
            .await
            .expect("debe resolver el token y armar la ficha");
        assert!(
            url.contains("/PC/informacionProcesoContratacion2.cpe?idSoliCompra=TOKHPDA9%2C"),
            "{url}"
        );
    }

    #[tokio::test]
    async fn documentos_y_preguntas_sufijo_corto_fetch_y_guarda() {
        let server = MockServer::start().await;
        // Sin pre-gate por longitud: el sufijo corto SÍ se pide al portal
        // (público, verificado en vivo), y la guarda de pertenencia
        // rechaza el HTML de otro proceso (aquí el fixture es de HGLPS y
        // el código pedido es GADCM: vacío sin error, con petición hecha).
        Mock::given(method("GET"))
            .and(path("/ProcesoContratacion/tab.php"))
            .and(query_param("id", "21126,"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(FIXTURE.to_string(), "text/html; charset=utf-8"),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/PC/pregunta.cpe"))
            .and(query_param("id", "21126,"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                format!(
                    "{}{}",
                    encabezado_html("SIE-CNT-005-2009-001"),
                    entrada_pregunta_html(
                        "Pregunta ajena",
                        "Respuesta ajena",
                        "2009-02-28 10:03:32"
                    )
                ),
                "text/html; charset=utf-8",
            ))
            .mount(&server)
            .await;
        let docs = documentos_soce_en(&server.uri(), "SIE-GADCM-2025-005-21126")
            .await
            .expect("la guarda devuelve vacío, no error");
        assert!(docs.is_empty(), "{docs:?}");
        let entradas = preguntas_respuestas_en(&server.uri(), "SIE-GADCM-2025-005-21126")
            .await
            .expect("la guarda devuelve vacío, no error");
        assert!(entradas.is_empty(), "{entradas:?}");
        let peticiones = server.received_requests().await.expect("peticiones");
        assert!(
            peticiones.len() >= 2,
            "con sufijo corto sí hubo peticiones (tab + intento del resolver)"
        );
    }

    #[tokio::test]
    async fn documentos_y_preguntas_sufijo_corto_acepta_base_en_html() {
        let server = MockServer::start().await;
        // Sufijo de 4 dígitos cuyo HTML SÍ contiene la base pedida: la
        // guarda pasa y el contenido se parsea (caso HPDA si su sufijo
        // fuera el id real).
        Mock::given(method("GET"))
            .and(path("/ProcesoContratacion/tab.php"))
            .and(query_param("id", "2728,"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(FIXTURE.to_string(), "text/html; charset=utf-8"),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/PC/pregunta.cpe"))
            .and(query_param("id", "2728,"))
            .and(query_param("pagina", "1"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                format!(
                    "{}{}",
                    encabezado_html("SIE-HGLPS-2026-020"),
                    entrada_pregunta_html(
                        "Pregunta de sufijo corto",
                        "Respuesta corta",
                        "2026-01-03 09:00:00"
                    )
                ),
                "text/html; charset=utf-8",
            ))
            .mount(&server)
            .await;
        let docs = documentos_soce_en(&server.uri(), "SIE-HGLPS-2026-020-2728")
            .await
            .expect("base contenida: documentos válidos");
        assert!(docs.len() >= 2, "{docs:?}");
        let entradas = preguntas_respuestas_en(&server.uri(), "SIE-HGLPS-2026-020-2728")
            .await
            .expect("base contenida: preguntas válidas");
        assert_eq!(entradas.len(), 1, "{entradas:?}");
        assert!(entradas[0].pregunta.contains("sufijo corto"));
    }

    #[tokio::test]
    async fn preguntas_agrega_pagina2_con_token_propio() {
        let server = MockServer::start().await;
        let pagina1 = format!(
            "{}{}<a href='pregunta.cpe?id=TOKENPAG2,&pagina=2 '>2</a>",
            encabezado_html("SIE-HGLPS-2026-020"),
            entrada_pregunta_html(
                "Primera pregunta de prueba",
                "Respuesta uno",
                "2026-01-01 10:00:00"
            )
        );
        let pagina2 = format!(
            "{}{}",
            encabezado_html("SIE-HGLPS-2026-020"),
            entrada_pregunta_html(
                "Segunda pregunta de prueba",
                "Respuesta dos",
                "2026-01-02 11:00:00"
            )
        );
        Mock::given(method("GET"))
            .and(path("/PC/pregunta.cpe"))
            .and(query_param("id", "2038476,"))
            .and(query_param("pagina", "1"))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(pagina1, "text/html; charset=utf-8"),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/ProcesoContratacion/compras/PC/pregunta.cpe"))
            .and(query_param("id", "TOKENPAG2,"))
            .and(query_param("pagina", "2"))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(pagina2, "text/html; charset=utf-8"),
            )
            .mount(&server)
            .await;

        let entradas = preguntas_respuestas_en(&server.uri(), "SIE-HGLPS-2026-020-2038476")
            .await
            .expect("debe agregar ambas páginas");
        assert_eq!(entradas.len(), 2, "{entradas:?}");
        assert!(entradas[1].pregunta.contains("Segunda pregunta"));
        let peticiones = server.received_requests().await.expect("peticiones");
        assert_eq!(peticiones.len(), 2, "página 1 + página 2 tokenizada");
        let id_segunda = peticiones[1]
            .url
            .query_pairs()
            .find(|(k, _)| k == "id")
            .map(|(_, v)| v.into_owned());
        assert_eq!(
            id_segunda.as_deref(),
            Some("TOKENPAG2,"),
            "la página 2 se pide con su token, no con el ID numérico"
        );
    }

    #[tokio::test]
    async fn preguntas_guarda_pagina_de_otro_proceso_devuelve_vacio() {
        let server = MockServer::start().await;
        let ajena = format!(
            "{}{}",
            encabezado_html("SIE-CNT-005-2009-001"),
            entrada_pregunta_html("Pregunta ajena", "Respuesta ajena", "2009-02-28 10:03:32")
        );
        Mock::given(method("GET"))
            .and(path("/PC/pregunta.cpe"))
            .and(query_param("pagina", "1"))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(ajena, "text/html; charset=utf-8"),
            )
            .mount(&server)
            .await;
        let entradas = preguntas_respuestas_en(&server.uri(), "SIE-HGLPS-2026-020-2038476")
            .await
            .expect("la guarda devuelve vacío, no error");
        assert!(entradas.is_empty(), "{entradas:?}");
        let peticiones = server.received_requests().await.expect("peticiones");
        assert!(
            !peticiones.is_empty(),
            "hubo petición (y luego el resolver, sin mock ⇒ vacío igual)"
        );
    }

    #[tokio::test]
    async fn preguntas_ce_no_pide_nada() {
        let server = MockServer::start().await;
        let entradas = preguntas_respuestas_en(&server.uri(), "CE-20260002969199-2455")
            .await
            .expect("CE- devuelve vacío sin consultar el SOCE");
        assert!(entradas.is_empty(), "{entradas:?}");
        let peticiones = server.received_requests().await.expect("peticiones");
        assert!(peticiones.is_empty(), "CE- no debió salir a la red");
    }

    #[tokio::test]
    async fn descargar_bytes_rechaza_urls_ajenas_sin_red() {
        for url in [
            "https://evil.example.com/x.pdf",
            "http://www.compraspublicas.gob.ec/x.pdf",
            "no-es-url",
        ] {
            let err = descargar_bytes(url).await.expect_err("URL no permitida");
            assert_eq!(err.codigo, "INVALID_FILE_TYPE", "url={url}");
        }
    }

    #[tokio::test]
    async fn descargar_en_reescribe_host_al_mock() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/ProcesoContratacion/compras/PC/bajarArchivo.cpe"))
            .and(query_param("Archivo", "TOKEN123,"))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw("contenido", "application/octet-stream"),
            )
            .mount(&server)
            .await;
        let bytes = descargar_en(
            &server.uri(),
            "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/PC/bajarArchivo.cpe?Archivo=TOKEN123,",
        )
        .await
        .expect("descarga reescrita al mock");
        assert_eq!(bytes, b"contenido");
    }

    /// Respuesta recortada del endpoint NCO (forma real DataTables legada).
    const FIXTURE_NCO: &str = include_str!("../tests/fixtures/soce_nco.json");

    /// Página recortada de filas IC (claves cortas del endpoint).
    const FIXTURE_IC: &str = include_str!("../tests/fixtures/soce_ic.json");

    #[test]
    fn parsea_fixture_nco_json() {
        let filas = parsear_necesidades(FIXTURE_NCO);
        assert_eq!(filas.len(), 2, "{filas:?}");
        let primera = &filas[0];
        assert_eq!(primera.codigo, "NIC-0968503790001-2026-12345");
        assert_eq!(primera.provincia.as_deref(), Some("GUAYAS"));
        assert_eq!(primera.canton.as_deref(), Some("DAULE"));
        assert_eq!(primera.tipo_necesidad.as_deref(), Some("Ínfimas Cuantías"));
        assert_eq!(primera.estado.as_deref(), Some("En Curso"));
        assert!(
            primera
                .fecha_limite_proformas
                .as_deref()
                .is_some_and(|f| f.starts_with("2026-12-16T")),
            "{:?}",
            primera.fecha_limite_proformas
        );
        assert_eq!(
            primera.entidad.as_deref(),
            Some("CENTRO DE ESPECIALIDADES DAULE")
        );
        assert!(
            primera
                .contacto
                .as_deref()
                .is_some_and(|c| c.contains("Galo Andres Lopez") && !c.contains("<br")),
            "{:?}",
            primera.contacto
        );
        assert_eq!(filas[1].tipo_necesidad.as_deref(), Some("Contratación"));
        assert_eq!(filas[1].provincia.as_deref(), Some("CAÑAR"));
        assert_eq!(filas[1].canton.as_deref(), Some("AZOGUES"));
        // El ancla de Entidad trae el detalle público de la necesidad.
        assert_eq!(
            primera.url_detalle.as_deref(),
            Some(
                "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/NCO/NCORegistroDetalle.cpe?&id=TOKEN123,&op=0"
            )
        );
    }

    #[test]
    fn parsea_nco_html_de_respaldo() {
        let html = "<table><tr><th>Tipo de Necesidad</th><th>Código</th><th>Fecha</th>\
                    <th>Provincia - Cantón</th><th>Descripción</th><th>Estado</th>\
                    <th>Fecha límite</th><th>Entidad</th><th>Dirección</th><th>Contacto</th></tr>\
                    <tr><td>Ínfimas Cuantías</td><td>NIC-1234567890001-2026-999</td>\
                    <td>2026-12-01 08:00:00</td><td>PICHINCHA - QUITO</td>\
                    <td>SERVICIO DE LIMPIEZA</td><td>En Curso</td><td>2026-12-05 12:00:00</td>\
                    <td>ENTIDAD X</td><td>CALLE 1</td><td>Contacto: Ana</td></tr></table>";
        let filas = parsear_necesidades(html);
        assert_eq!(filas.len(), 1, "{filas:?}");
        assert_eq!(filas[0].codigo, "NIC-1234567890001-2026-999");
        assert_eq!(filas[0].provincia.as_deref(), Some("PICHINCHA"));
        assert_eq!(filas[0].canton.as_deref(), Some("QUITO"));
        assert_eq!(filas[0].entidad.as_deref(), Some("ENTIDAD X"));
    }

    #[test]
    fn parsea_fixture_ic_json() {
        let filas = parsear_infimas_soce(&format!("({FIXTURE_IC})"));
        assert_eq!(filas.len(), 2, "{filas:?}");
        let primera = &filas[0];
        assert_eq!(primera.numero_factura.as_deref(), Some("001-101-000003189"));
        assert_eq!(primera.cpc.as_deref(), Some("28229.00.1"));
        assert_eq!(primera.cantidad, Some(2.0));
        assert_eq!(primera.costo_unitario, Some(802.89));
        assert_eq!(primera.valor, Some(1605.78));
        assert_eq!(primera.tipo_compra.as_deref(), Some("Otros Bienes"));
        assert_eq!(primera.responsable, None, "«nom» en espacios ⇒ None");
        assert_eq!(
            filas[1].responsable.as_deref(),
            Some("FLORES DIAZ MARJORIE")
        );
        assert_eq!(filas[1].valor, Some(2344.59));
    }

    #[tokio::test]
    async fn buscar_necesidades_en_mock_post_legado() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/NCO/FrmNCOListado.cpe"))
            .respond_with(ResponseTemplate::new(200).set_body_string(""))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/NCO/NCORetornaRegistros.cpe"))
            .and(query_param("lot", "1"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(FIXTURE_NCO.to_string(), "application/json"),
            )
            .mount(&server)
            .await;

        let filas = buscar_necesidades_en(
            &server.uri(),
            &BusquedaNecesidadSoce {
                texto: Some("SERVICIO".to_string()),
                ..Default::default()
            },
        )
        .await
        .expect("la búsqueda NCO del mock debe responder");
        assert_eq!(filas.len(), 2, "{filas:?}");
        assert!(filas[0].codigo.starts_with("NIC-"));
        let peticiones = server.received_requests().await.expect("peticiones");
        // Cebado de sesión + un POST por estado (sin estado = «En Curso» y
        // «Finalizada»: el listado por defecto solo trae las abiertas).
        assert_eq!(peticiones.len(), 3, "cebado de sesión + 2 POST");
        let cuerpo = String::from_utf8_lossy(&peticiones[1].body).into_owned();
        assert!(
            cuerpo.contains("sSearch=SERVICIO&"),
            "el texto va en la búsqueda global sSearch: {cuerpo}"
        );
        assert!(cuerpo.contains("iDisplayLength=500"), "{cuerpo}");
        let cuerpo2 = String::from_utf8_lossy(&peticiones[2].body).into_owned();
        assert!(
            cuerpo.contains("sSearch_5=384") && cuerpo2.contains("sSearch_5=476"),
            "se piden ambos estados: {cuerpo} / {cuerpo2}"
        );
    }

    #[tokio::test]
    async fn buscar_necesidades_por_codigo_usa_columna_1() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/NCO/FrmNCOListado.cpe"))
            .respond_with(ResponseTemplate::new(200).set_body_string(""))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/NCO/NCORetornaRegistros.cpe"))
            .and(query_param("lot", "1"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(FIXTURE_NCO.to_string(), "application/json"),
            )
            .mount(&server)
            .await;

        let filas = buscar_necesidades_en(
            &server.uri(),
            &BusquedaNecesidadSoce {
                texto: Some("nic-0968503790001-2026-12345".to_string()),
                ..Default::default()
            },
        )
        .await
        .expect("la búsqueda por código del mock debe responder");
        assert_eq!(filas.len(), 2, "{filas:?}");
        let peticiones = server.received_requests().await.expect("peticiones");
        let cuerpo = String::from_utf8_lossy(&peticiones[1].body).into_owned();
        assert!(
            cuerpo.contains("sSearch_1=nic-0968503790001-2026-12345"),
            "el código NIC- va en sSearch_1: {cuerpo}"
        );
        assert!(
            cuerpo.contains("sSearch_4=&"),
            "sSearch_4 queda vacío buscando por código: {cuerpo}"
        );
    }

    #[tokio::test]
    async fn buscar_necesidades_empresa_solo_usa_columna_7() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/NCO/FrmNCOListado.cpe"))
            .respond_with(ResponseTemplate::new(200).set_body_string(""))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/NCO/NCORetornaRegistros.cpe"))
            .and(query_param("lot", "1"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(FIXTURE_NCO.to_string(), "application/json"),
            )
            .mount(&server)
            .await;

        let consulta = BusquedaNecesidadSoce {
            texto: None,
            entidad: Some("MONTUBIAS".to_string()),
            provincia: None,
            canton: None,
            estado: None,
        };
        let filas = buscar_necesidades_en(&server.uri(), &consulta)
            .await
            .expect("la búsqueda por empresa debe responder");
        assert_eq!(filas.len(), 2, "{filas:?}");
        let peticiones = server.received_requests().await.expect("peticiones");
        let cuerpo = String::from_utf8_lossy(&peticiones[1].body).into_owned();
        assert!(
            cuerpo.contains("sSearch_7=MONTUBIAS"),
            "la empresa va en sSearch_7: {cuerpo}"
        );
        assert!(
            cuerpo.contains("sSearch=&"),
            "sin texto, la búsqueda global queda vacía: {cuerpo}"
        );
    }

    #[test]
    fn estado_nco_usa_el_id_del_selector_oficial() {
        // El servidor NCO filtra por el ID del select (384/476), no por texto.
        assert_eq!(estado_nco_id("En Curso"), "384");
        assert_eq!(estado_nco_id("en curso"), "384");
        assert_eq!(estado_nco_id("Finalizada"), "476");
        assert_eq!(estado_nco_id("Finalizado"), "476");
        assert_eq!(estado_nco_id("Borrador"), "borrador");
        assert_eq!(estado_nco_id(""), "");
    }

    #[tokio::test]
    async fn buscar_necesidades_combinado_envia_estado_y_no_provincia() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/NCO/FrmNCOListado.cpe"))
            .respond_with(ResponseTemplate::new(200).set_body_string(""))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/NCO/NCORetornaRegistros.cpe"))
            .and(query_param("lot", "1"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(FIXTURE_NCO.to_string(), "application/json"),
            )
            .mount(&server)
            .await;

        let consulta = BusquedaNecesidadSoce {
            texto: Some("SERVICIO".to_string()),
            entidad: Some("MONTUBIAS".to_string()),
            provincia: Some("GUAYAS".to_string()),
            canton: Some("DAULE".to_string()),
            estado: Some("En Curso".to_string()),
        };
        let _filas = buscar_necesidades_en(&server.uri(), &consulta)
            .await
            .expect("la búsqueda combinada debe responder");
        let peticiones = server.received_requests().await.expect("peticiones");
        let cuerpo = String::from_utf8_lossy(&peticiones[1].body).into_owned();
        assert!(cuerpo.contains("sSearch=SERVICIO&"), "{cuerpo}");
        assert!(cuerpo.contains("sSearch_7=MONTUBIAS"), "{cuerpo}");
        assert!(
            !cuerpo.contains("sSearch_3=GUAYAS"),
            "el portal ignora sSearch_3 (provincia va en cliente): {cuerpo}"
        );
        assert!(
            cuerpo.contains("sSearch_5=384"),
            "el estado se envía en sSearch_5 (columna oficial): {cuerpo}"
        );
    }

    #[tokio::test]
    async fn buscar_necesidades_fusiona_variantes_de_entidad() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/NCO/FrmNCOListado.cpe"))
            .respond_with(ResponseTemplate::new(200).set_body_string(""))
            .mount(&server)
            .await;
        let fila = |codigo: &str| {
            format!(
                "{{\"codigo_contratacion\":\"{codigo}\",\"objeto_contratacion\":\"VEHICULOS Varios\",\"provincia\":\"GUAYAS - DAULE\"}}"
            )
        };
        let cuerpo_a = format!(
            "{{\"iTotalRecords\":\"10\",\"iTotalDisplayRecords\":\"1\",\"data\":[{}]}}",
            fila("NIC-A")
        );
        let cuerpo_b = format!(
            "{{\"iTotalRecords\":\"10\",\"iTotalDisplayRecords\":\"2\",\"data\":[{},{}]}}",
            fila("NIC-A"),
            fila("NIC-B")
        );
        Mock::given(method("POST"))
            .and(path("/NCO/NCORetornaRegistros.cpe"))
            .and(wiremock::matchers::body_string_contains(
                "sSearch_7=VEH%C3%8DCULOS",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_raw(cuerpo_a, "application/json"))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/NCO/NCORetornaRegistros.cpe"))
            .and(wiremock::matchers::body_string_contains(
                "sSearch_7=VEHICULOS",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_raw(cuerpo_b, "application/json"))
            .mount(&server)
            .await;

        let consulta = BusquedaNecesidadSoce {
            texto: None,
            entidad: Some("VEHÍCULOS".to_string()),
            provincia: None,
            canton: None,
            estado: None,
        };
        let filas = buscar_necesidades_en(&server.uri(), &consulta)
            .await
            .expect("la fusión por variantes de empresa debe responder");
        let codigos: Vec<&str> = filas.iter().map(|f| f.codigo.as_str()).collect();
        assert_eq!(codigos, vec!["NIC-A", "NIC-B"], "{filas:?}");
    }

    #[tokio::test]
    async fn buscar_infimas_en_mock_lee_xjson() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/IC/buscarInfima.cpe"))
            .respond_with(ResponseTemplate::new(200).set_body_string(""))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/servicio/interfazWeb.php"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw("\r\n", "text/html; charset=utf-8")
                    .append_header("X-JSON", format!("({})", FIXTURE_IC.trim())),
            )
            .mount(&server)
            .await;

        let consulta = BusquedaInfimaSoce {
            factura: None,
            cpc: None,
            objeto: Some("LIMPIEZA".to_string()),
            tipo_compra: None,
            entidad: None,
            fecha_desde: None,
            fecha_hasta: None,
        };
        let filas = buscar_infimas_soce_en(&server.uri(), &consulta)
            .await
            .expect("la búsqueda IC del mock debe responder por X-JSON");
        assert_eq!(filas.len(), 2, "{filas:?}");
        assert_eq!(
            filas[0].numero_factura.as_deref(),
            Some("001-101-000003189")
        );
        let peticiones = server.received_requests().await.expect("peticiones");
        assert_eq!(peticiones.len(), 2, "cebado de sesión + POST (1 página)");
        let cuerpo = String::from_utf8_lossy(&peticiones[1].body).into_owned();
        assert!(cuerpo.contains("__action=buscarInfimaxEntidad"), "{cuerpo}");
        assert!(cuerpo.contains("txtObsInfima=LIMPIEZA"), "{cuerpo}");
        assert!(cuerpo.contains("__class=TcomInfima"), "{cuerpo}");
    }

    #[tokio::test]
    async fn buscar_necesidades_fusiona_variantes_de_tilde() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/NCO/FrmNCOListado.cpe"))
            .respond_with(ResponseTemplate::new(200).set_body_string(""))
            .mount(&server)
            .await;
        let fila = |codigo: &str| {
            format!(
                "{{\"codigo_contratacion\":\"{codigo}\",\"objeto_contratacion\":\"VEHICULOS Varios\",\"provincia\":\"GUAYAS - DAULE\"}}"
            )
        };
        let cuerpo_a = format!(
            "{{\"iTotalRecords\":\"10\",\"iTotalDisplayRecords\":\"2\",\"data\":[{},{}]}}",
            fila("NIC-A"),
            fila("NIC-B")
        );
        let cuerpo_b = format!(
            "{{\"iTotalRecords\":\"10\",\"iTotalDisplayRecords\":\"2\",\"data\":[{},{}]}}",
            fila("NIC-B"),
            fila("NIC-C")
        );
        Mock::given(method("POST"))
            .and(path("/NCO/NCORetornaRegistros.cpe"))
            .and(wiremock::matchers::body_string_contains(
                "sSearch=VEHICULOS&",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_raw(cuerpo_a, "application/json"))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/NCO/NCORetornaRegistros.cpe"))
            .and(wiremock::matchers::body_string_contains(
                "sSearch=VEH%C3%8DCULOS&",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_raw(cuerpo_b, "application/json"))
            .mount(&server)
            .await;

        let filas = buscar_necesidades_en(
            &server.uri(),
            &BusquedaNecesidadSoce {
                texto: Some("VEHICULOS".to_string()),
                ..Default::default()
            },
        )
        .await
        .expect("la fusión por variantes debe responder");
        let codigos: Vec<&str> = filas.iter().map(|f| f.codigo.as_str()).collect();
        assert_eq!(codigos, vec!["NIC-A", "NIC-B", "NIC-C"], "{filas:?}");
    }

    #[tokio::test]
    async fn buscar_infimas_fusiona_variantes_de_tilde() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/IC/buscarInfima.cpe"))
            .respond_with(ResponseTemplate::new(200).set_body_string(""))
            .mount(&server)
            .await;
        let fila = |n: &str, co: &str| {
            format!(
                "{{\"nu\":1,\"n\":\"{n}\",\"f\":\"2026-12-01\",\"c\":\"85330.00.1\",\"d\":\"SERVICIO\",\"r\":\"PROV\",\"co\":\"{co}\",\"ca\":\"1\",\"t\":\"10\",\"ct\":\"Otros Servicios\"}}"
            )
        };
        let cuerpo_a = format!(
            "[{},{}]",
            fila("F1", "VEHICULOS UNO"),
            fila("F2", "VEHICULOS DOS")
        );
        let cuerpo_b = format!(
            "[{},{}]",
            fila("F1", "VEHICULOS UNO"),
            fila("F3", "VEHICULOS TRES")
        );
        Mock::given(method("POST"))
            .and(path("/servicio/interfazWeb.php"))
            .and(wiremock::matchers::body_string_contains(
                "txtObsInfima=VEHICULOS",
            ))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw("\r\n", "text/html; charset=utf-8")
                    .append_header("X-JSON", format!("({cuerpo_a})")),
            )
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/servicio/interfazWeb.php"))
            .and(wiremock::matchers::body_string_contains(
                "txtObsInfima=VEH%C3%8DCULOS",
            ))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw("\r\n", "text/html; charset=utf-8")
                    .append_header("X-JSON", format!("({cuerpo_b})")),
            )
            .mount(&server)
            .await;

        let consulta = BusquedaInfimaSoce {
            factura: None,
            cpc: None,
            objeto: Some("VEHICULOS".to_string()),
            tipo_compra: None,
            entidad: None,
            fecha_desde: None,
            fecha_hasta: None,
        };
        let filas = buscar_infimas_soce_en(&server.uri(), &consulta)
            .await
            .expect("la fusión IC por variantes debe responder");
        let codigos: Vec<&str> = filas
            .iter()
            .filter_map(|f| f.numero_factura.as_deref())
            .collect();
        assert_eq!(codigos, vec!["F1", "F2", "F3"], "{filas:?}");
    }

    /// El header `X-JSON` puede traer UTF-8 crudo (tildes en objetos y
    /// razones sociales): `HeaderValue::to_str()` lo rechaza y se perdía
    /// el payload; la lectura por bytes debe parsearlo igual.
    #[tokio::test]
    async fn buscar_infimas_acepta_xjson_con_utf8_crudo() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/IC/buscarInfima.cpe"))
            .respond_with(ResponseTemplate::new(200).set_body_string(""))
            .mount(&server)
            .await;
        let payload = "([{\"n\":\"001-001-000000001\",\"r\":\"HOSPITAL ÍNFIMA ÑANDÚ\",\"d\":\"ADQUISICIÓN DE MOBILIARIO\",\"c\":\"12345.00.1\",\"f\":\"2026-12-14\",\"co\":\"ADQUISICIÓN DE ARMARIO METÁLICO\",\"ca\":\"1\",\"t\":\"10.50\"}])";
        Mock::given(method("POST"))
            .and(path("/servicio/interfazWeb.php"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw("\r\n", "text/html; charset=utf-8")
                    .append_header(
                        "X-JSON",
                        reqwest::header::HeaderValue::from_bytes(payload.as_bytes())
                            .expect("bytes UTF-8 válidos como header"),
                    ),
            )
            .mount(&server)
            .await;
        let consulta = BusquedaInfimaSoce {
            factura: None,
            cpc: None,
            objeto: Some("ARMARIO".to_string()),
            tipo_compra: None,
            entidad: None,
            fecha_desde: None,
            fecha_hasta: None,
        };
        let filas = buscar_infimas_soce_en(&server.uri(), &consulta)
            .await
            .expect("el X-JSON con UTF-8 crudo debe parsear");
        assert_eq!(filas.len(), 1, "{filas:?}");
        assert_eq!(
            filas[0].objeto_compra.as_deref(),
            Some("ADQUISICIÓN DE ARMARIO METÁLICO")
        );
        assert_eq!(
            filas[0].razon_social.as_deref(),
            Some("HOSPITAL ÍNFIMA ÑANDÚ")
        );
    }

    /// Vivo contra el SOCE real (manual): la búsqueda IC por palabra
    /// («ADQUISICION» y «ARMARIO») debe devolver filas en tiempo
    /// razonable. Ignorado por defecto: requiere red y el portal puede
    /// cambiar. Correr con `cargo test -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "live: requiere red contra el SOCE real (manual)"]
    async fn vivo_buscar_infimas_palabra_devuelve_filas() {
        for palabra in ["ADQUISICION", "ARMARIO"] {
            let inicio = std::time::Instant::now();
            let consulta = BusquedaInfimaSoce {
                factura: None,
                cpc: None,
                objeto: Some(palabra.to_string()),
                tipo_compra: None,
                entidad: None,
                fecha_desde: None,
                fecha_hasta: None,
            };
            let filas = buscar_infimas_soce(&consulta)
                .await
                .expect("la búsqueda IC viva debe responder sin error");
            eprintln!(
                "vivo IC {palabra}: {} filas en {:?} (primera: {:?})",
                filas.len(),
                inicio.elapsed(),
                filas.first().and_then(|f| f.objeto_compra.as_deref())
            );
            assert!(
                !filas.is_empty(),
                "la búsqueda IC viva por «{palabra}» devolvió 0 filas"
            );
        }
    }

    /// Vivo contra el SOCE real (manual): búsqueda NIC por entidad, por
    /// código NIC y con el nombre pegado sin espacios. Ignorado por
    /// defecto: requiere red. Correr con `cargo test -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "live: requiere red contra el SOCE real (manual)"]
    async fn vivo_buscar_necesidades_entidad_devuelve_filas() {
        let ente = "EMPRESA PÚBLICA MUNICIPAL DE SERVICIOS DE RASTRO Y PLAZAS DE GANADO";
        let base = BusquedaNecesidadSoce {
            texto: None,
            entidad: Some(ente.to_string()),
            provincia: None,
            canton: None,
            estado: None,
        };
        let inicio = std::time::Instant::now();
        let filas = buscar_necesidades(&base)
            .await
            .expect("la búsqueda NCO viva debe responder sin error");
        eprintln!(
            "vivo NCO entidad: {} filas en {:?}",
            filas.len(),
            inicio.elapsed()
        );
        for f in filas.iter().take(5) {
            eprintln!(
                "  {} | {} | {} | detalle: {:?}",
                f.codigo,
                f.entidad.clone().unwrap_or_default(),
                f.estado.clone().unwrap_or_default(),
                f.url_detalle
            );
        }
        assert!(
            !filas.is_empty(),
            "la búsqueda NCO viva por entidad devolvió 0 filas"
        );

        // Código NIC exacto del primer resultado.
        if let Some(codigo) = filas.first().map(|f| f.codigo.clone()) {
            let por_codigo = BusquedaNecesidadSoce {
                texto: Some(codigo.clone()),
                ..base.clone()
            };
            let res = buscar_necesidades(&por_codigo)
                .await
                .expect("búsqueda NCO por código");
            eprintln!("vivo NCO código {codigo}: {} filas", res.len());
            // Prefijo NIC-<RUC>-: filtra todo lo del ente por RUC.
            if let Some(ruc) = codigo.strip_prefix("NIC-").and_then(|r| r.get(..13)) {
                let prefijo = BusquedaNecesidadSoce {
                    texto: Some(format!("NIC-{ruc}-")),
                    ..base.clone()
                };
                match buscar_necesidades(&prefijo).await {
                    Ok(res) => {
                        eprintln!("vivo NCO prefijo NIC-{ruc}-: {} filas", res.len());
                        let mut estados: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
                        let mut tipos: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
                        for f in res.iter().take(20) {
                            eprintln!(
                                "  {} | tipo={:?} | estado={:?}",
                                f.codigo, f.tipo_necesidad, f.estado
                            );
                            estados.insert(f.estado.clone().unwrap_or_default());
                            tipos.insert(f.tipo_necesidad.clone().unwrap_or_default());
                        }
                        eprintln!("  estados vistos: {estados:?}");
                        eprintln!("  tipos vistos: {tipos:?}");

                        // ¿El estado filtra en el servidor? (columna 5)
                        let (http2, base2) =
                            cliente_para_base(BASE_PROD, TIMEOUT_DESCARGA).unwrap();
                        let cookie2 = primar_sesion(
                            &http2,
                            &format!("{base2}/NCO/FrmNCOListado.cpe"),
                        )
                        .await;
                        for est in [
                            "",
                            "En Curso",
                            "Finalizada",
                            "Finalizado",
                            "Terminada",
                            "Cerrada",
                            "Anulada",
                        ] {
                            match buscar_necesidades_termino(
                                &http2,
                                &base2,
                                &cookie2,
                                &format!("NIC-{ruc}-"),
                                "",
                                est,
                            )
                            .await
                            {
                                Ok(res) => eprintln!("estado {est:?}: {} filas", res.len()),
                                Err(e) => eprintln!("estado {est:?}: error {e:?}"),
                            }
                        }
                    }
                    Err(e) => eprintln!("vivo NCO prefijo: error {e:?}"),
                }
            }
        }

        // Nombre pegado sin espacios (como lo escribe el usuario a veces).
        let sin_espacios = ente.split_whitespace().collect::<Vec<_>>().join("");
        let pegado = BusquedaNecesidadSoce {
            texto: None,
            entidad: Some(sin_espacios.clone()),
            provincia: None,
            canton: None,
            estado: None,
        };
        match buscar_necesidades(&pegado).await {
            Ok(res) => eprintln!("vivo NCO entidad sin espacios: {} filas", res.len()),
            Err(e) => eprintln!("vivo NCO entidad sin espacios: error {e:?}"),
        }

        // Nombre escrito en el campo de TEXTO libre (no en «Entidad»).
        let como_texto = BusquedaNecesidadSoce {
            texto: Some(ente.to_string()),
            entidad: None,
            provincia: None,
            canton: None,
            estado: None,
        };
        match buscar_necesidades(&como_texto).await {
            Ok(res) => eprintln!("vivo NCO texto libre con nombre: {} filas", res.len()),
            Err(e) => eprintln!("vivo NCO texto libre con nombre: error {e:?}"),
        }

        // Documentos anexos de la necesidad encontrada.
        if let Some(url_detalle) = filas.first().and_then(|f| f.url_detalle.clone()) {
            match documentos_necesidad(&url_detalle).await {
                Ok(docs) => {
                    eprintln!("vivo NCO documentos: {} anexos", docs.len());
                    for d in docs.iter().take(5) {
                        eprintln!(
                            "  {} | {} | {}",
                            d.nombre,
                            d.categoria.clone().unwrap_or_default(),
                            d.url
                        );
                    }
                }
                Err(e) => eprintln!("vivo NCO documentos: error {e:?}"),
            }
        }
    }

    /// Vivo contra el SOCE real (manual): documentos anexos del GAD de Ludo.
    #[tokio::test]
    #[ignore = "live: requiere red contra el SOCE real (manual)"]
    async fn vivo_documentos_gad_ludo() {
        let consulta = BusquedaNecesidadSoce {
            texto: None,
            entidad: Some("GOBIERNO AUTONOMO DESCENTRALIZADO PARROQUIAL DE LUDO".to_string()),
            provincia: None,
            canton: None,
            estado: None,
        };
        let filas = buscar_necesidades(&consulta).await.expect("búsqueda NCO");
        eprintln!("filas: {}", filas.len());
        for f in filas.iter().take(5) {
            eprintln!("  {} | {:?}", f.codigo, f.url_detalle);
            if let Some(url) = f.url_detalle.clone() {
                match documentos_necesidad(&url).await {
                    Ok(docs) => {
                        for d in docs {
                            eprintln!("    DOC nombre={:?}", d.nombre);
                            eprintln!("        url={}", d.url);
                            match descargar_bytes(&d.url).await {
                                Ok(b) => eprintln!("        descarga OK: {} bytes", b.len()),
                                Err(e) => eprintln!("        descarga ERROR: {e:?}"),
                            }
                        }
                    }
                    Err(e) => eprintln!("    documentos ERROR: {e:?}"),
                }
            }
        }
    }

    /// Vivo contra el SOCE real (manual): la búsqueda IC por entidad
    /// («EMPRESA PÚBLICA MUNICIPAL DE SERVICIOS DE RASTRO Y PLAZAS DE
    /// GANADO») debe devolver filas. Ignorado por defecto: requiere red.
    #[tokio::test]
    #[ignore = "live: requiere red contra el SOCE real (manual)"]
    async fn vivo_buscar_infimas_entidad_devuelve_filas() {
        let consulta = BusquedaInfimaSoce {
            factura: None,
            cpc: None,
            objeto: None,
            tipo_compra: None,
            entidad: Some(
                "EMPRESA PÚBLICA MUNICIPAL DE SERVICIOS DE RASTRO Y PLAZAS DE GANADO"
                    .to_string(),
            ),
            fecha_desde: None,
            fecha_hasta: None,
        };
        let inicio = std::time::Instant::now();
        let filas = buscar_infimas_soce(&consulta)
            .await
            .expect("la búsqueda IC viva debe responder sin error");
        eprintln!(
            "vivo IC entidad: {} filas en {:?}",
            filas.len(),
            inicio.elapsed()
        );
        for f in filas.iter().take(10) {
            eprintln!(
                "  {} | {} | {}",
                f.numero_factura.clone().unwrap_or_default(),
                f.razon_social.clone().unwrap_or_default(),
                f.objeto_compra.clone().unwrap_or_default()
            );
        }
        assert!(
            !filas.is_empty(),
            "la búsqueda IC viva por entidad devolvió 0 filas"
        );

        // Entidad imposible: si devuelve filas, el portal IGNORA el filtro
        // por entidad (dato decisivo para saber si se puede confiar en él).
        let imposible = BusquedaInfimaSoce {
            entidad: Some("ZZZZZZ ENTIDAD QUE NO EXISTE".to_string()),
            ..consulta.clone()
        };
        match buscar_infimas_soce(&imposible).await {
            Ok(res) => eprintln!("vivo IC entidad imposible: {} filas", res.len()),
            Err(e) => eprintln!("vivo IC entidad imposible: error {e:?}"),
        }

        // Ventanas del año 2026 (las que usa el PAC).
        for (desde, hasta) in [
            ("2026-01-01", "2026-07-18"),
            ("2026-07-19", "2026-12-31"),
        ] {
            let ventana = BusquedaInfimaSoce {
                entidad: consulta.entidad.clone(),
                fecha_desde: Some(desde.to_string()),
                fecha_hasta: Some(hasta.to_string()),
                ..consulta.clone()
            };
            match buscar_infimas_soce(&ventana).await {
                Ok(res) => eprintln!("vivo IC ventana {desde}..{hasta}: {} filas", res.len()),
                Err(e) => eprintln!("vivo IC ventana {desde}..{hasta}: error {e:?}"),
            }
        }
    }

    #[tokio::test]
    async fn buscar_infimas_envia_entidad_y_fechas_y_valida() {        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/IC/buscarInfima.cpe"))
            .respond_with(ResponseTemplate::new(200).set_body_string(""))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/servicio/interfazWeb.php"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw("\r\n", "text/html; charset=utf-8")
                    .append_header("X-JSON", format!("({})", FIXTURE_IC.trim())),
            )
            .mount(&server)
            .await;
        let consulta = BusquedaInfimaSoce {
            factura: None,
            cpc: None,
            objeto: Some("LIMPIEZA".to_string()),
            tipo_compra: None,
            entidad: Some("HOSPITAL".to_string()),
            fecha_desde: Some("2026-01-01".to_string()),
            fecha_hasta: Some("2026-06-30".to_string()),
        };
        let filas = buscar_infimas_soce_en(&server.uri(), &consulta)
            .await
            .expect("con entidad y fechas debe responder");
        assert_eq!(filas.len(), 2, "{filas:?}");
        let peticiones = server.received_requests().await.expect("peticiones");
        let post = peticiones
            .iter()
            .find(|r| r.method == wiremock::http::Method::POST)
            .expect("POST a interfazWeb");
        let cuerpo = String::from_utf8_lossy(&post.body).into_owned();
        assert!(
            cuerpo.contains("txtEntidadContratante=HOSPITAL"),
            "{cuerpo}"
        );
        assert!(cuerpo.contains("f_inicio=2026-01-01"), "{cuerpo}");
        assert!(cuerpo.contains("f_fin=2026-06-30"), "{cuerpo}");

        // Fecha inválida: error sin ninguna petición nueva.
        let antes = peticiones.len();
        let mut mala = consulta.clone();
        mala.fecha_desde = Some("2026-13-40".to_string());
        let err = buscar_infimas_soce_en(&server.uri(), &mala)
            .await
            .expect_err("fecha inválida debe rechazarse");
        assert_eq!(err.codigo, "INVALID_FECHA");
        let despues = server.received_requests().await.expect("peticiones");
        assert_eq!(despues.len(), antes, "sin peticiones tras fecha inválida");
    }

    #[tokio::test]
    async fn busquedas_sin_criterios_no_piden() {
        let server = MockServer::start().await;
        let nco = buscar_necesidades_en(
            &server.uri(),
            &BusquedaNecesidadSoce {
                texto: Some("   ".to_string()),
                ..Default::default()
            },
        )
        .await
        .expect("sin criterios ⇒ vacío sin red");
        assert!(nco.is_empty());
        let consulta_vacia = BusquedaInfimaSoce {
            factura: None,
            cpc: Some(" ".to_string()),
            objeto: None,
            tipo_compra: None,
            entidad: None,
            fecha_desde: None,
            fecha_hasta: None,
        };
        let ic = buscar_infimas_soce_en(&server.uri(), &consulta_vacia)
            .await
            .expect("sin factura/CPC/objeto ⇒ vacío sin red");
        assert!(ic.is_empty());
        let peticiones = server.received_requests().await.expect("peticiones");
        assert!(
            peticiones.is_empty(),
            "sin criterios no debió salir a la red"
        );
    }

    /// ZIP mínimo con entradas dadas (entry, bytes).
    fn zip_bytes_test(entradas: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write as _;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opciones = zip::write::SimpleFileOptions::default();
        for (nombre, contenido) in entradas {
            zip.start_file(*nombre, opciones).unwrap();
            zip.write_all(contenido).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn base64_vectores_conocidos() {
        assert_eq!(base64_codificar(b""), "");
        assert_eq!(base64_codificar(b"f"), "Zg==");
        assert_eq!(base64_codificar(b"fo"), "Zm8=");
        assert_eq!(base64_codificar(b"foo"), "Zm9v");
        assert_eq!(base64_codificar(b"\xff\x00\xfe"), "/wD+");
        assert_eq!(base64_decodificar("Zg=="), Some(b"f".to_vec()));
        assert_eq!(base64_decodificar("Zm8="), Some(b"fo".to_vec()));
        assert_eq!(base64_decodificar("Zm9v"), Some(b"foo".to_vec()));
        assert_eq!(base64_decodificar("/wD+"), Some(vec![0xff, 0x00, 0xfe]));
        assert_eq!(base64_decodificar(""), None);
        assert_eq!(base64_decodificar("Zg="), None);
        assert_eq!(base64_decodificar("Z==="), None);
        assert_eq!(base64_decodificar("Zm=v"), None);
        assert_eq!(base64_decodificar("Zm9!"), None);
    }

    #[tokio::test]
    async fn previsualizar_sniff_y_texto() {
        let server = MockServer::start().await;
        async fn montar(server: &MockServer, ruta: &'static str, cuerpo: Vec<u8>) {
            Mock::given(method("GET"))
                .and(path(ruta))
                .respond_with(
                    ResponseTemplate::new(200).set_body_raw(cuerpo, "application/octet-stream"),
                )
                .mount(server)
                .await;
        }
        // PDF: binario presente aunque la extracción falle.
        montar(&server, "/doc.pdf", b"%PDF-1.4 basura no pdf real".to_vec()).await;
        // DOCX sintético con marcador.
        let docx = zip_bytes_test(&[(
            "word/document.xml",
            b"<w:document><w:body><w:p><w:r><w:t>REQUISITO-MARCADOR-DOCX</w:t></w:r></w:p></w:body></w:document>",
        )]);
        montar(&server, "/doc.docx", docx).await;
        // USHAY sintético con proceso.xml marcado.
        let ushay = zip_bytes_test(&[(
            "proceso.xml",
            b"<proceso><texto>REQUISITO-MARCADOR-USHAY garantia</texto></proceso>",
        )]);
        montar(&server, "/doc.ushay", ushay).await;
        // PNG por firma.
        montar(
            &server,
            "/img.png",
            vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3],
        )
        .await;
        // TXT largo: truncado a 30000.
        montar(&server, "/largo.txt", "a".repeat(31_000).into_bytes()).await;

        let base = server.uri();
        let pdf = previsualizar_documento_en(
            &base,
            "https://www.compraspublicas.gob.ec/doc.pdf",
            "doc.pdf",
        )
        .await
        .expect("pdf previsualiza");
        assert!(pdf.pdf_base64.is_some(), "{pdf:?}");
        assert_eq!(pdf.extension, "pdf");

        let docx_v = previsualizar_documento_en(
            &base,
            "https://www.compraspublicas.gob.ec/doc.docx",
            "doc.docx",
        )
        .await
        .expect("docx previsualiza");
        assert!(
            docx_v
                .texto
                .as_deref()
                .is_some_and(|t| t.contains("REQUISITO-MARCADOR-DOCX")),
            "{docx_v:?}"
        );

        let ushay_v = previsualizar_documento_en(
            &base,
            "https://www.compraspublicas.gob.ec/doc.ushay",
            "pliego.ushay",
        )
        .await
        .expect("ushay previsualiza");
        assert!(
            ushay_v
                .texto
                .as_deref()
                .is_some_and(|t| t.contains("REQUISITO-MARCADOR-USHAY")),
            "{ushay_v:?}"
        );

        let img = previsualizar_documento_en(
            &base,
            "https://www.compraspublicas.gob.ec/img.png",
            "img.png",
        )
        .await
        .expect("imagen previsualiza");
        assert!(
            img.imagen_data_url
                .as_deref()
                .is_some_and(|u| u.starts_with("data:image/png;base64,")),
            "{img:?}"
        );
        assert!(img.texto.is_none());

        let largo = previsualizar_documento_en(
            &base,
            "https://www.compraspublicas.gob.ec/largo.txt",
            "largo.txt",
        )
        .await
        .expect("txt largo previsualiza");
        assert!(largo.texto_truncado, "{largo:?}");
        assert_eq!(largo.texto.as_ref().unwrap().chars().count(), 30_000);
    }

    #[tokio::test]
    async fn previsualizar_host_ajeno_rechaza_sin_red() {
        let err = previsualizar_documento("https://evil.example.com/doc.pdf", "doc.pdf")
            .await
            .expect_err("host ajeno debe rechazarse");
        assert_eq!(err.codigo, "INVALID_FILE_TYPE");
        assert!(!err.mensaje.contains("evil.example"));
    }

    #[tokio::test]
    async fn documentos_soce_en_codigo_sin_numero_no_pide() {
        let server = MockServer::start().await;
        let err = documentos_soce_en(&server.uri(), "SINNUMERO")
            .await
            .expect_err("SINNUMERO no tiene segmento numérico");
        assert_eq!(err.codigo, "INVALID_CODE");
        let peticiones = server.received_requests().await.expect("peticiones");
        assert!(peticiones.is_empty(), "no debió salir ninguna petición");
    }

    #[tokio::test]
    async fn documentos_soce_en_codigo_catalogo_no_pide_nada() {
        let server = MockServer::start().await;
        for codigo in [
            "CE-20260002969199-2455",
            "ce-20260002969199-2455",
            "  CE-1  ",
        ] {
            let docs = documentos_soce_en(&server.uri(), codigo)
                .await
                .expect("CE- devuelve vacío sin consultar el SOCE");
            assert!(docs.is_empty(), "codigo={codigo:?}: {docs:?}");
        }
        let peticiones = server.received_requests().await.expect("peticiones");
        assert!(peticiones.is_empty(), "CE- no debió salir a la red");
    }
}
