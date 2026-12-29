//! Consulta pública de órdenes de compra del Catálogo Electrónico
//! (`ordenesdecompracatalogo.compraspublicas.gob.ec`), usando el mismo flujo
//! que su página: se abre la consulta con una sesión propia, se obtiene el
//! CAPTCHA y se envía la búsqueda a `/obtener_ordenes/`.
//!
//! El CAPTCHA se resuelve de dos formas: la persona escribe el texto de la
//! imagen (modo manual, siempre disponible) o, si el modelo OCR local está
//! instalado, se lee automáticamente con [`crate::captcha_ocr`] y el portal
//! valida la lectura en `/validar_datos/`; si la rechaza se pide una imagen
//! nueva y se reintenta.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use base64::Engine as _;
use serde::{Deserialize, Serialize};

use crate::commands::CommandError;

/// Base del portal público de órdenes de catálogo.
const BASE_CE: &str = "https://ordenesdecompracatalogo.compraspublicas.gob.ec";

fn error_ce() -> CommandError {
    CommandError {
        codigo: "CATALOGO".to_string(),
        mensaje: "El portal del Catálogo Electrónico no respondió. Inténtalo de nuevo."
            .to_string(),
    }
}

fn error_captcha() -> CommandError {
    CommandError {
        codigo: "CAPTCHA".to_string(),
        mensaje: "El CAPTCHA no es válido o expiró. Vuelve a intentarlo con la imagen nueva."
            .to_string(),
    }
}

/// CAPTCHA pendiente de resolver por la persona: token de la sesión e
/// imagen PNG en base64 para mostrarla en la interfaz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptchaCe {
    pub token: String,
    pub imagen_png_base64: String,
}

/// Criterios de búsqueda de órdenes de catálogo (un período a la vez).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BusquedaOrdenesCe {
    /// Nombre o RUC de la entidad contratante (opcional).
    #[serde(default)]
    pub entidad: Option<String>,
    /// RUC de la entidad (opcional; se envía como identificador).
    #[serde(default)]
    pub ruc: Option<String>,
    /// Estado de la orden (`""` = todos).
    #[serde(default)]
    pub estado: Option<String>,
    /// Tipo de catálogo (`""` = todos).
    #[serde(default)]
    pub tipo: Option<String>,
    /// Código de la orden de compra (opcional).
    #[serde(default)]
    pub codigo: Option<String>,
    /// Período: desde y hasta en `YYYY-MM-DD` (obligatorios en el portal).
    pub desde: String,
    pub hasta: String,
}

/// Una entidad contratante resuelta en el portal del catálogo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntidadCe {
    pub id_entidad: String,
    pub rs_entidad: String,
    pub ruc_entidad: Option<String>,
}

/// Resuelve la entidad por RUC o razón social (GET
/// `/consulta_entidad_proveedor/<texto>/E`, JSON del propio portal). Con
/// esto se llena el campo oculto `entidad` del formulario de búsqueda.
fn cache_entidades_ce() -> &'static std::sync::Mutex<std::collections::HashMap<String, (std::time::Instant, Vec<EntidadCe>)>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, (std::time::Instant, Vec<EntidadCe>)>>> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

pub async fn resolver_entidad_ce(texto: &str) -> Result<Vec<EntidadCe>, CommandError> {
    let clave = texto.trim().to_lowercase();
    if clave.chars().count() < 3 {
        return Ok(Vec::new());
    }
    if let Ok(map) = cache_entidades_ce().lock() {
        if let Some((ts, v)) = map.get(&clave) {
            if ts.elapsed() < std::time::Duration::from_secs(120) {
                return Ok(v.clone());
            }
        }
    }
    let cliente = cliente_ce()?;
    let limpio = texto.trim().replace(' ', "%20");
    let url = format!("{BASE_CE}/consulta_entidad_proveedor/{limpio}/E");
    let respuesta = cliente.get(url).send().await.map_err(|_| error_ce())?;
    let cuerpo = respuesta.text().await.map_err(|_| error_ce())?;
    let valor: serde_json::Value = serde_json::from_str(&cuerpo).map_err(|_| error_ce())?;
    let parsed = parsear_entidades_ce(&valor);
    if let Ok(mut map) = cache_entidades_ce().lock() {
        if map.len() > 200 {
            map.retain(|_, (ts, _)| ts.elapsed() < std::time::Duration::from_secs(120));
        }
        map.insert(clave, (std::time::Instant::now(), parsed.clone()));
    }
    Ok(parsed)
}

/// Texto de un campo JSON que puede venir como string o número.
fn texto_json(valor: &serde_json::Value, clave: &str) -> Option<String> {
    match valor.get(clave)? {
        serde_json::Value::String(s) => {
            let t = s.trim().to_string();
            (!t.is_empty()).then_some(t)
        }
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Monto de un campo JSON (número o texto con separadores).
fn numero_json(valor: &serde_json::Value, clave: &str) -> Option<f64> {
    match valor.get(clave)? {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => monto_orden(s),
        _ => None,
    }
}

/// Entidades del JSON de `/consulta_entidad_proveedor` (array o envuelto).
pub fn parsear_entidades_ce(valor: &serde_json::Value) -> Vec<EntidadCe> {
    let lista = valor
        .as_array()
        .cloned()
        .or_else(|| valor.get("datos").and_then(|d| d.as_array()).cloned())
        .unwrap_or_default();
    lista
        .iter()
        .filter_map(|e| {
            Some(EntidadCe {
                id_entidad: texto_json(e, "id_entidad")?,
                rs_entidad: texto_json(e, "rs_entidad").unwrap_or_default(),
                ruc_entidad: texto_json(e, "ruc_entidad"),
            })
        })
        .collect()
}

/// Clave normalizada de un nombre de entidad (sin tildes, solo alfanuméricos, en mayúsculas).
fn clave_entidad(s: &str) -> String {
    crate::sercop::sin_tildes(s)
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// Códigos de entidad a probar en el portal: el RUC (si se indicó), el texto
/// original y sus variantes sin tildes, sin espacios y en mayúsculas.
pub fn candidatos_entidad_ce(consulta: &BusquedaOrdenesCe) -> Vec<String> {
    let mut salida: Vec<String> = Vec::new();
    if let Some(ruc) = consulta.ruc.as_deref() {
        let ruc = ruc.trim();
        if !ruc.is_empty() && !salida.contains(&ruc.to_string()) {
            salida.push(ruc.to_string());
        }
    }
    if let Some(ent) = consulta.entidad.as_deref() {
        let ent = ent.trim();
        if !ent.is_empty() && !salida.contains(&ent.to_string()) {
            salida.push(ent.to_string());
        }
        if !ent.is_empty() {
            let sin = crate::sercop::sin_tildes(ent);
            let sin_nosp = sin.replace(' ', "");
            if !sin_nosp.is_empty() {
                salida.push(sin_nosp.clone());
            }
            if !salida.contains(&sin) {
                salida.push(sin);
            }
            let up = sin_nosp.to_uppercase();
            if !salida.contains(&up) {
                salida.push(up);
            }
        }
    }
    salida
}

/// Puntaje de coincidencia de una entidad candidata contra la consulta:
/// 100 RUC exacto, 90 nombre normalizado exacto, 70 prefijo, 60 nombre
/// parcial del buscado, 50 contiene, 0 nada.
pub fn puntaje_entidad_ce(candidata: &EntidadCe, consulta: &BusquedaOrdenesCe) -> i32 {
    if let Some(r) = consulta.ruc.as_deref() {
        if !r.trim().is_empty() && candidata.ruc_entidad.as_deref() == Some(r.trim()) {
            return 100;
        }
    }
    let buscada = consulta
        .entidad
        .as_deref()
        .map(clave_entidad)
        .filter(|s| !s.is_empty())
        .unwrap_or_default();
    if buscada.is_empty() {
        return 0;
    }
    let nombre = clave_entidad(&candidata.rs_entidad);
    if nombre == buscada {
        90
    } else if nombre.starts_with(&buscada) {
        70
    } else if buscada.starts_with(&nombre) && !nombre.is_empty() {
        60
    } else if nombre.contains(&buscada) {
        50
    } else {
        0
    }
}

/// Una orden de compra de catálogo tal como la lista el portal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrdenCompraCe {
    pub codigo: String,
    pub entidad: String,
    pub ruc_entidad: Option<String>,
    pub tipo_catalogo: String,
    pub estado: String,
    pub proveedor: String,
    pub ruc_proveedor: Option<String>,
    pub monto: Option<f64>,
    pub fecha_emision: String,
    /// Id interno de la orden en el portal (para abrir su detalle público).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oc_id: Option<String>,
    /// Tipo de catálogo interno (para abrir su detalle público).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t_catalogo: Option<String>,
    /// Objeto de contratación (descripción del producto, del detalle público).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objeto: Option<String>,
}

/// Un ítem del detalle público de una orden de compra.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemOrdenCe {
    pub cpc: Option<String>,
    pub descripcion: String,
    pub cantidad: Option<f64>,
    pub valor_unitario: Option<f64>,
    pub descuento: Option<f64>,
    pub subtotal: Option<f64>,
    pub impuesto: Option<String>,
    pub valor_total: Option<f64>,
}

/// Detalle público de una orden de compra del catálogo
/// (`/obtener_detalle_orden/<oc_id>/<t_catalogo>`, sin CAPTCHA).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetalleOrdenCe {
    pub oc_id: String,
    pub t_catalogo: String,
    pub codigo: Option<String>,
    pub estado: Option<String>,
    pub fecha_emision: Option<String>,
    pub entidad: Option<String>,
    pub ruc_entidad: Option<String>,
    pub proveedor: Option<String>,
    pub ruc_proveedor: Option<String>,
    pub nombre_comercial: Option<String>,
    pub items: Vec<ItemOrdenCe>,
    pub subtotal: Option<f64>,
    pub iva: Option<f64>,
    pub total: Option<f64>,
    pub numero_items: Option<usize>,
}

/// Sesión abierta a la espera del CAPTCHA: cookie, token CSRF e id del
/// CAPTCHA (caduca; se descarta al usarse o al reemplazarse).
struct SesionCe {
    cookie: String,
    csrf: String,
    captcha_0: String,
    /// Campos ocultos del WAF del portal: deben reenviarse en cada POST.
    as_sfid: String,
    as_fid: String,
}

fn sesiones() -> &'static Mutex<HashMap<String, SesionCe>> {
    static SESIONES: OnceLock<Mutex<HashMap<String, SesionCe>>> = OnceLock::new();
    SESIONES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cliente_ce() -> Result<reqwest::Client, CommandError> {
    // El WAF del portal rechaza peticiones sin cabeceras de navegador:
    // se envían un User-Agent real y los Accept habituales.
    reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/124.0 Safari/537.36",
        )
        .default_headers({
            let mut h = reqwest::header::HeaderMap::new();
            h.insert(
                reqwest::header::ACCEPT,
                reqwest::header::HeaderValue::from_static(
                    "text/html,application/xhtml+xml,application/json;q=0.9,*/*;q=0.8",
                ),
            );
            h.insert(
                reqwest::header::ACCEPT_LANGUAGE,
                reqwest::header::HeaderValue::from_static("es-EC,es;q=0.9"),
            );
            h
        })
        .build()
        .map_err(|_| error_ce())
}

/// Valor de un input del formulario por su `name`.
fn input_valor(html: &str, name: &str) -> Option<String> {
    let marca = format!("name=\"{name}\"");
    let pos = html.find(&marca)?;
    let ventana = &html[pos..(pos + 400).min(html.len())];
    let ini = ventana.find("value=\"")? + "value=\"".len();
    let fin = ventana[ini..].find('"')? + ini;
    Some(ventana[ini..fin].to_string())
}

/// Cookie de sesión a partir de las cabeceras `Set-Cookie`.
fn cookie_de(cabeceras: &reqwest::header::HeaderMap) -> String {
    cabeceras
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|v| v.split(';').next())
        .filter(|par| par.contains('='))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Abre una consulta nueva en el portal y devuelve la sesión (cookie, CSRF e
/// id del CAPTCHA) junto con la imagen PNG del CAPTCHA.
async fn abrir_sesion() -> Result<(SesionCe, Vec<u8>), CommandError> {
    let cliente = cliente_ce()?;
    let respuesta = cliente
        .get(format!("{BASE_CE}/"))
        .send()
        .await
        .map_err(|_| error_ce())?;
    let cookie = cookie_de(respuesta.headers());
    let html = respuesta.text().await.map_err(|_| error_ce())?;
    let csrf = input_valor(&html, "csrfmiddlewaretoken").ok_or_else(error_ce)?;
    let captcha_0 = input_valor(&html, "captcha_0").ok_or_else(error_ce)?;
    let as_sfid = input_valor(&html, "as_sfid").unwrap_or_default();
    let as_fid = input_valor(&html, "as_fid").unwrap_or_default();
    // Imagen del CAPTCHA: /captcha/image/<captcha_0>/
    let imagen = cliente
        .get(format!("{BASE_CE}/captcha/image/{captcha_0}/"))
        .header(reqwest::header::COOKIE, &cookie)
        .send()
        .await
        .map_err(|_| error_ce())?;
    let bytes = imagen.bytes().await.map_err(|_| error_ce())?.to_vec();
    Ok((
        SesionCe {
            cookie,
            csrf,
            captcha_0,
            as_sfid,
            as_fid,
        },
        bytes,
    ))
}

/// Abre una consulta nueva y devuelve el CAPTCHA a resolver (imagen base64)
/// con el token de la sesión.
pub async fn iniciar_captcha() -> Result<CaptchaCe, CommandError> {
    let (sesion, bytes) = abrir_sesion().await?;
    let token = format!(
        "{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    {
        let mut mapa = sesiones().lock().unwrap_or_else(|e| e.into_inner());
        // Acotada: se descartan sesiones viejas al superar 16.
        if mapa.len() > 16 {
            mapa.clear();
        }
        mapa.insert(token.clone(), sesion);
    }
    Ok(CaptchaCe {
        token,
        imagen_png_base64: base64::engine::general_purpose::STANDARD.encode(&bytes),
    })
}

/// ¿La página devuelta por el portal indica que el CAPTCHA fue rechazado?
fn captcha_rechazado(html: &str) -> bool {
    let bajo = crate::sercop::sin_tildes(html).to_lowercase();
    bajo.contains("captcha incorrecto")
        || bajo.contains("codigo de seguridad")
        || bajo.contains("captcha no es valido")
}

/// Id interno de la entidad en el portal (`entidad` del formulario). Se
/// resuelve por RUC o razón social; si no se puede, es un error (nunca se
/// consulta el portal sin filtro de entidad). Reintenta: el endpoint del
/// portal responde vacío de forma intermitente (verificado en vivo).
async fn resolver_id_entidad(consulta: &BusquedaOrdenesCe) -> Result<String, CommandError> {
    let texto_entidad = consulta
        .ruc
        .clone()
        .or_else(|| consulta.entidad.clone())
        .unwrap_or_default();
    if texto_entidad.trim().is_empty() {
        return Err(CommandError {
            codigo: "ENTIDAD".to_string(),
            mensaje: "Indicá la entidad contratante (nombre o RUC) para consultar el catálogo."
                .to_string(),
        });
    }
    let mut ultimo = CommandError {
        codigo: "ENTIDAD".to_string(),
        mensaje: format!("No se encontró «{texto_entidad}» en el portal del catálogo."),
    };
    // Cada candidato (RUC, nombre original, sin tildes, unido, mayúsculas) se
    // resuelve por separado: el portal falla con formas y no con otras.
    let candidatos = candidatos_entidad_ce(consulta);
    for intento in 1..=4 {
        if intento > 1 {
            tokio::time::sleep(Duration::from_millis(800)).await;
        }
        let mut mejores: Vec<EntidadCe> = Vec::new();
        for texto in &candidatos {
            match resolver_entidad_ce(texto).await {
                Ok(entidades) => mejores.extend(entidades),
                Err(e) => ultimo = e,
            }
            if !mejores.is_empty() && consulta.ruc.is_some() {
                // Con RUC basta el primer acierto exacto.
                if let Some(e) = mejores
                    .iter()
                    .find(|e| e.ruc_entidad.as_deref() == consulta.ruc.as_deref().map(str::trim))
                {
                    return Ok(e.id_entidad.clone());
                }
            }
        }
        if !mejores.is_empty() {
            // Mejor coincidencia por puntaje (RUC exacto > nombre normalizado).
            if let Some(e) = mejores
                .iter()
                .max_by_key(|e| puntaje_entidad_ce(e, consulta))
            {
                if puntaje_entidad_ce(e, consulta) > 0 {
                    return Ok(e.id_entidad.clone());
                }
            }
        }
    }
    Err(ultimo)
}

/// Valida el CAPTCHA con el portal y consulta las órdenes del período
/// recorriendo todas las páginas de resultados. La sesión es de un solo uso.
async fn validar_y_consultar(
    sesion: SesionCe,
    captcha: &str,
    consulta: &BusquedaOrdenesCe,
    id_entidad: &str,
) -> Result<Vec<OrdenCompraCe>, CommandError> {
    let cliente = cliente_ce()?;
    // Valida el CAPTCHA ANTES de buscar (el portal lo revisa en
    // /validar_datos/); si la respuesta no confirma `is_valid`, no se envía
    // nada (una respuesta rara jamás se toma como válida).
    let validacion: serde_json::Value = match cliente
        .post(format!("{BASE_CE}/validar_datos/"))
        .header(reqwest::header::COOKIE, &sesion.cookie)
        .header("X-CSRFToken", &sesion.csrf)
        .header("X-Requested-With", "XMLHttpRequest")
        // El WAF exige Referer/Origin de navegador en los POST; sin ellos
        // responde 405.
        .header(reqwest::header::REFERER, format!("{BASE_CE}/"))
        .header(reqwest::header::ORIGIN, BASE_CE)
        .form(&[
            ("captcha_key", sesion.captcha_0.clone()),
            ("captcha_value", captcha.trim().to_string()),
            ("desde", consulta.desde.clone()),
            ("hasta", consulta.hasta.clone()),
            ("as_sfid", sesion.as_sfid.clone()),
            ("as_fid", sesion.as_fid.clone()),
        ])
        .send()
        .await
    {
        Ok(r) => {
            let texto = r.text().await.unwrap_or_default();
            serde_json::from_str(&texto).unwrap_or(serde_json::Value::Null)
        }
        Err(_) => serde_json::Value::Null,
    };
    if validacion.get("is_valid").and_then(|v| v.as_bool()) != Some(true) {
        return Err(error_captcha());
    }

    // Resultados paginados de a 25 (parámetros de DataTables).
    const PAGINA: usize = 25;
    /// Tope de seguridad: evita recorrer el portal entero si el servidor no
    /// aplicara los filtros.
    const MAX_PAGINAS: usize = 200;
    let mut todas = Vec::new();
    let mut inicio = 0usize;
    let mut total: Option<usize> = None;
    for _ in 0..MAX_PAGINAS {
        let pares: Vec<(String, String)> = vec![
            ("csrfmiddlewaretoken".to_string(), sesion.csrf.clone()),
            ("captcha_0".to_string(), sesion.captcha_0.clone()),
            ("captcha_1".to_string(), captcha.trim().to_string()),
            ("entidad".to_string(), id_entidad.to_string()),
            ("proveedor".to_string(), String::new()),
            ("producto".to_string(), String::new()),
            (
                "tipo".to_string(),
                consulta.tipo.clone().unwrap_or_else(|| "1".to_string()),
            ),
            (
                "estado".to_string(),
                consulta
                    .estado
                    .clone()
                    .unwrap_or_else(|| "ALL".to_string()),
            ),
            (
                "codigo".to_string(),
                consulta.codigo.clone().unwrap_or_default(),
            ),
            ("desde".to_string(), consulta.desde.clone()),
            ("hasta".to_string(), consulta.hasta.clone()),
            ("draw".to_string(), "1".to_string()),
            ("start".to_string(), inicio.to_string()),
            ("length".to_string(), PAGINA.to_string()),
            ("as_sfid".to_string(), sesion.as_sfid.clone()),
            ("as_fid".to_string(), sesion.as_fid.clone()),
        ];
        let respuesta = cliente
            .post(format!("{BASE_CE}/obtener_ordenes/"))
            .header(reqwest::header::COOKIE, &sesion.cookie)
            .header(reqwest::header::REFERER, format!("{BASE_CE}/"))
            .header(reqwest::header::ORIGIN, BASE_CE)
            // El WAF del portal exige la marca de petición AJAX que envía
            // jQuery; sin ella responde 405.
            .header("X-Requested-With", "XMLHttpRequest")
            .form(&pares)
            .send()
            .await
            .map_err(|_| error_ce())?;
        let cuerpo = respuesta.text().await.map_err(|_| error_ce())?;
        let ordenes = parsear_ordenes_ce(&cuerpo);
        if total.is_none() {
            total = total_de_respuesta(&cuerpo);
        }
        if ordenes.is_empty() {
            // CAPTCHA rechazado: el portal responde con la página y el
            // aviso, sin filas.
            if inicio == 0 && captcha_rechazado(&cuerpo) {
                return Err(error_captcha());
            }
            break;
        }
        let leidas = ordenes.len();
        todas.extend(ordenes);
        if leidas < PAGINA {
            break;
        }
        if let Some(t) = total {
            if todas.len() >= t {
                break;
            }
        }
        inicio += PAGINA;
    }
    Ok(todas)
}

/// Envía la búsqueda con el texto del CAPTCHA que escribió la persona.
/// La sesión es de un solo uso: se descarta se acierte o no.
pub async fn buscar_ordenes_ce(
    token: &str,
    captcha: &str,
    consulta: &BusquedaOrdenesCe,
) -> Result<Vec<OrdenCompraCe>, CommandError> {
    let sesion = {
        let mut mapa = sesiones().lock().unwrap_or_else(|e| e.into_inner());
        mapa.remove(token).ok_or_else(error_captcha)?
    };
    let id_entidad = resolver_id_entidad(consulta).await?;
    validar_y_consultar(sesion, captcha, consulta, &id_entidad).await
}

/// Busca órdenes resolviendo el CAPTCHA con el OCR local, sin intervención
/// de la persona. Si el portal rechaza la lectura pide otra imagen y
/// reintenta hasta `max_intentos`. Si el modelo OCR no está disponible
/// devuelve error y la interfaz ofrece el modo manual.
///
/// Si `consulta.tipo` no indica un catálogo concreto (vacío/`ALL`), se
/// consultan los cuatro tipos del portal (1=Bienes/Servicios/Vigencia,
/// 2=Inclusivo, 3=Medicamentos, 4=Alimentación Escolar) y se fusionan sin
/// duplicar por código.
pub async fn buscar_ordenes_ce_auto(
    consulta: &BusquedaOrdenesCe,
    max_intentos: u32,
) -> Result<Vec<OrdenCompraCe>, CommandError> {
    let tipo = consulta.tipo.as_deref().unwrap_or("").trim();
    if !tipo.is_empty() && !tipo.eq_ignore_ascii_case("ALL") {
        return buscar_ordenes_ce_auto_tipo(consulta, max_intentos).await;
    }
    let mut todas: Vec<OrdenCompraCe> = Vec::new();
    let mut ultimo_error: Option<CommandError> = None;
    for tipo in ["1", "2", "3", "4"] {
        let mut por_tipo = consulta.clone();
        por_tipo.tipo = Some(tipo.to_string());
        match buscar_ordenes_ce_auto_tipo(&por_tipo, max_intentos).await {
            Ok(ordenes) => todas.extend(ordenes),
            Err(e) => ultimo_error = Some(e),
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    if todas.is_empty() {
        if let Some(e) = ultimo_error {
            return Err(e);
        }
    }
    let mut vistos = std::collections::HashSet::new();
    todas.retain(|o| vistos.insert(o.codigo.clone()));
    Ok(todas)
}

/// Búsqueda automática de UN tipo de catálogo (el que trae `consulta.tipo`
/// o el 1 por defecto del portal).
async fn buscar_ordenes_ce_auto_tipo(
    consulta: &BusquedaOrdenesCe,
    max_intentos: u32,
) -> Result<Vec<OrdenCompraCe>, CommandError> {
    if !crate::captcha_ocr::disponible() {
        return Err(CommandError {
            codigo: "OCR".to_string(),
            mensaje: "El OCR local del CAPTCHA no está disponible en esta \
                      instalación. Resuelve el CAPTCHA manualmente."
                .to_string(),
        });
    }
    let mut ultimo = error_captcha();
    // La entidad se resuelve una sola vez (no depende del CAPTCHA ni de la
    // sesión) y se reutiliza en cada reintento.
    let id_entidad = resolver_id_entidad(consulta).await?;
    for intento in 1..=max_intentos.clamp(1, 10) {
        let (sesion, imagen) = abrir_sesion().await?;
        // La inferencia es CPU-intensiva: fuera del runtime async.
        let lectura = tokio::task::spawn_blocking(move || {
            crate::captcha_ocr::leer_captcha(&imagen)
        })
        .await
        .ok()
        .flatten();
        let Some(texto) = lectura else {
            continue;
        };
        // El CAPTCHA del portal tiene 4 letras: una lectura más corta es casi
        // seguro errónea, así que ni se valida (se pide otra imagen).
        if texto.len() < 4 {
            continue;
        }
        match validar_y_consultar(sesion, &texto, consulta, &id_entidad).await {
            Ok(ordenes) => {
                return Ok(ordenes);
            }
            Err(e) if e.codigo == "CAPTCHA" => {
                ultimo = e;
            }
            Err(e) => {
                return Err(e);
            }
        }
    }
    Err(ultimo)
}

/// Períodos de cuatro meses (el máximo que acepta el portal) que cubren un año.
pub fn periodos_del_anio(anio: i32) -> [(String, String); 3] {
    [
        (format!("{anio}-01-01"), format!("{anio}-04-30")),
        (format!("{anio}-05-01"), format!("{anio}-08-31")),
        (format!("{anio}-09-01"), format!("{anio}-12-31")),
    ]
}

/// Código de orden normalizado (`CE-<dígitos>`) para comparar entre el API y
/// el catálogo. El OCID del API trae el código con sufijos
/// (`ocds-…-CE-20260003014667-282237`).
pub fn normalizar_codigo_ce(codigo: &str) -> String {
    let mayusculas = codigo.to_uppercase();
    if let Some(pos) = mayusculas.find("CE-") {
        let digitos: String = mayusculas[pos + 3..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if !digitos.is_empty() {
            return format!("CE-{digitos}");
        }
    }
    mayusculas.trim().to_string()
}

/// Objeto de contratación a partir del HTML del detalle público de una
/// orden: las descripciones de los productos listados en la tabla «Detalle».
fn texto_objeto(html: &str) -> String {
    let Some(inicio) = html.find(">Detalle</th>") else {
        return String::new();
    };
    let mut partes: Vec<String> = Vec::new();
    for celda in html[inicio..].split("<td scope=\"row\">").skip(1) {
        // La descripción del ítem es el primer texto en negrita de la celda.
        let Some(ini) = celda.find("<b>") else { continue };
        let Some(fin) = celda[ini..].find("</b>") else { continue };
        let texto = texto_visible(&celda[ini + 3..ini + fin]);
        if !texto.is_empty() && !partes.contains(&texto) {
            partes.push(texto);
        }
    }
    if partes.len() > 3 {
        let extra = partes.len() - 3;
        partes.truncate(3);
        partes.push(format!("(+{extra} ítems)"));
    }
    partes.join(" | ")
}

/// Objeto de contratación de una orden con un cliente dado: descarga su
/// detalle público (sin CAPTCHA) y extrae las descripciones de los productos.
async fn objeto_con_cliente(
    cliente: &reqwest::Client,
    oc_id: &str,
    t_catalogo: &str,
) -> Option<String> {
    let html = cliente
        .get(format!("{BASE_CE}/obtener_detalle_orden/{oc_id}/{t_catalogo}"))
        .send()
        .await
        .ok()?
        .text()
        .await
        .ok()?;
    let objeto = texto_objeto(&html);
    (!objeto.is_empty()).then_some(objeto)
}

/// Objeto de contratación de una orden: se descarga su detalle público
/// (sin CAPTCHA) y se extraen las descripciones de los productos.
pub async fn objeto_de_orden(oc_id: &str, t_catalogo: &str) -> Option<String> {
    let cliente = cliente_ce().ok()?;
    objeto_con_cliente(&cliente, oc_id, t_catalogo).await
}

/// Descarga el objeto de contratación de todas las órdenes dadas (con
/// `oc_id`/`t_catalogo`) en lotes concurrentes acotados, para no golpear
/// el portal ni demorar la corrida en serie.
async fn llenar_objetos(ordenes: &mut Vec<OrdenCompraCe>) {
    /// Tope por corrida: más allá de esto se deja `objeto: None` (la fila
    /// igual conserva código, proveedor y monto del listado).
    const MAX_DETALLES: usize = 500;
    const LOTE: usize = 8;

    let Ok(cliente) = cliente_ce() else { return };
    let indices: Vec<usize> = ordenes
        .iter()
        .enumerate()
        .filter(|(_, o)| o.oc_id.is_some() && o.t_catalogo.is_some())
        .map(|(i, _)| i)
        .take(MAX_DETALLES)
        .collect();
    for lote in indices.chunks(LOTE) {
        let mut tareas = tokio::task::JoinSet::new();
        for &idx in lote {
            let (Some(oc_id), Some(tipo)) =
                (ordenes[idx].oc_id.clone(), ordenes[idx].t_catalogo.clone())
            else {
                continue;
            };
            let cli = cliente.clone();
            tareas.spawn(async move {
                (idx, objeto_con_cliente(&cli, &oc_id, &tipo).await)
            });
        }
        while let Some(Ok((idx, objeto))) = tareas.join_next().await {
            ordenes[idx].objeto = objeto;
        }
    }
}

/// ¿Es un RUC (13 dígitos)?
fn es_ruc(texto: &str) -> bool {
    let t = texto.trim();
    t.len() == 13 && t.chars().all(|c| c.is_ascii_digit())
}

/// Contenido de una celda `<td …>`: descarta el resto de la etiqueta de
/// apertura (atributos) antes de extraer el texto.
fn contenido_celda(fragmento: &str) -> &str {
    fragmento
        .find('>')
        .map(|i| &fragmento[i + 1..])
        .unwrap_or(fragmento)
}

/// Filas de tabla del HTML como listas de celdas `<td>` en texto plano.
fn filas_de(html: &str) -> Vec<Vec<String>> {
    let mut filas = Vec::new();
    let mut resto = html;
    while let Some(inicio) = resto.find("<tr") {
        resto = &resto[inicio..];
        let Some(fin) = resto.find("</tr>") else { break };
        let celdas: Vec<String> = resto[..fin]
            .split("<td")
            .skip(1)
            .map(|c| texto_visible(contenido_celda(c)))
            .collect();
        if !celdas.is_empty() {
            filas.push(celdas);
        }
        resto = &resto[fin..];
    }
    filas
}

/// Valor del primer `<span>` que aparece después de un marcador del HTML.
fn valor_despues(html: &str, marcador: &str) -> Option<String> {
    let resto = &html[html.find(marcador)?..];
    let resto = &resto[resto.find("<span")?..];
    let ini = resto.find('>')? + 1;
    let fin = resto[ini..].find('<')? + ini;
    Some(resto[ini..fin].trim().to_string())
}

/// Parseo del detalle público de una orden: cabecera, entidad, proveedor,
/// ítems y totales (estructura real de la página, sin CAPTCHA).
pub fn parsear_detalle_orden(html: &str, oc_id: &str, t_catalogo: &str) -> DetalleOrdenCe {
    let mut detalle = DetalleOrdenCe {
        oc_id: oc_id.to_string(),
        t_catalogo: t_catalogo.to_string(),
        codigo: None,
        estado: None,
        fecha_emision: None,
        entidad: None,
        ruc_entidad: None,
        proveedor: None,
        ruc_proveedor: None,
        nombre_comercial: None,
        items: Vec::new(),
        subtotal: None,
        iva: None,
        total: None,
        numero_items: None,
    };
    for celdas in filas_de(html) {
        if detalle.codigo.is_none() && celdas.len() == 3 && celdas[0].starts_with("CE-") {
            // Cabecera: [CE-…, estado, fecha de emisión]
            detalle.codigo = Some(celdas[0].clone());
            detalle.estado = Some(celdas[1].clone());
            detalle.fecha_emision = Some(celdas[2].clone());
        } else if celdas.len() == 8
            && !celdas[0].is_empty()
            && celdas[0].chars().all(|c| c.is_ascii_digit())
        {
            // Ítem: [CPC, descripción, cant, unitario, descuento, subtotal,
            // impuesto, total]
            detalle.items.push(ItemOrdenCe {
                cpc: Some(celdas[0].clone()),
                descripcion: celdas[1].clone(),
                cantidad: monto_orden(&celdas[2]),
                valor_unitario: monto_orden(&celdas[3]),
                descuento: monto_orden(&celdas[4]),
                subtotal: monto_orden(&celdas[5]),
                impuesto: Some(celdas[6].clone()),
                valor_total: monto_orden(&celdas[7]),
            });
        } else if detalle.entidad.is_none() && celdas.len() == 2 && es_ruc(&celdas[1]) {
            // Entidad: [nombre, RUC] (la cabecera «Entidad Contratante / RUC»
            // se descarta porque su segunda celda no es un RUC).
            let (nombre, ruc_en_nombre) = razon_y_ruc(&celdas[0]);
            detalle.entidad = Some(nombre);
            detalle.ruc_entidad = Some(celdas[1].clone()).or(ruc_en_nombre);
        } else if detalle.proveedor.is_none() && celdas.len() == 3 && es_ruc(&celdas[1]) {
            // Proveedor: [razón social, RUC, nombre comercial]
            let (nombre, ruc_en_nombre) = razon_y_ruc(&celdas[0]);
            detalle.proveedor = Some(nombre);
            detalle.ruc_proveedor = Some(celdas[1].clone()).or(ruc_en_nombre);
            detalle.nombre_comercial = Some(celdas[2].clone());
        }
    }
    detalle.subtotal =
        valor_despues(html, "Subtotal</div>").and_then(|v| monto_orden(&v));
    detalle.iva =
        valor_despues(html, "Impuesto al valor agregado").and_then(|v| monto_orden(&v));
    detalle.total = valor_despues(html, ">Total</div>").and_then(|v| monto_orden(&v));
    detalle.numero_items = valor_despues(html, "Número de Items</div>")
        .and_then(|v| v.trim().parse::<usize>().ok());
    detalle
}

/// Detalle público de una orden de compra del catálogo (sin CAPTCHA).
/// `oc_id` y `t_catalogo` deben ser numéricos (vienen del listado del portal).
pub async fn detalle_orden(
    oc_id: &str,
    t_catalogo: &str,
) -> Result<DetalleOrdenCe, CommandError> {
    if oc_id.is_empty()
        || !oc_id.chars().all(|c| c.is_ascii_digit())
        || !t_catalogo.chars().all(|c| c.is_ascii_digit())
    {
        return Err(CommandError {
            codigo: "PARAMS".to_string(),
            mensaje: "Identificador de la orden inválido.".to_string(),
        });
    }
    let cliente = cliente_ce()?;
    let html = cliente
        .get(format!("{BASE_CE}/obtener_detalle_orden/{oc_id}/{t_catalogo}"))
        .send()
        .await
        .map_err(|_| error_ce())?
        .text()
        .await
        .map_err(|_| error_ce())?;
    Ok(parsear_detalle_orden(&html, oc_id, t_catalogo))
}

/// Órdenes del catálogo de una entidad en un año (tres períodos), con el
/// CAPTCHA resuelto por OCR. Si un período falla se omiten sus filas; solo se
/// propaga error si no se pudo traer ningún período.
/// ?rdenes del cat?logo de una entidad en un a?o (tres per?odos), con el
/// CAPTCHA resuelto por OCR. Si un per?odo falla se omiten sus filas; solo se
/// propaga error si no se pudo traer ning?n per?odo.
pub async fn ordenes_por_anio(
    entidad: &str,
    ruc: Option<&str>,
    anio: i32,
) -> Result<Vec<OrdenCompraCe>, CommandError> {
    let texto = entidad.trim();
    let ruc_limpio = ruc.map(str::trim).filter(|r| !r.is_empty());
    let es_ruc = texto.len() == 13 && texto.chars().all(|c| c.is_ascii_digit());
    let ruc_final = ruc_limpio
        .map(str::to_string)
        .or_else(|| es_ruc.then(|| texto.to_string()));
    let mut todas = Vec::new();
    let mut ultimo_error = None;
    for (desde, hasta) in periodos_del_anio(anio) {
        let consulta = BusquedaOrdenesCe {
            // Siempre enviar nombre (si hay) y RUC (si hay): el resolvedor
            // prueba ambos y elige la mejor coincidencia, como en Cat?logos.
            entidad: (!texto.is_empty() && !es_ruc).then(|| texto.to_string())
                .or_else(|| (ruc_final.is_none() && !texto.is_empty()).then(|| texto.to_string())),
            ruc: ruc_final.clone(),
            desde,
            hasta,
            ..Default::default()
        };
        match buscar_ordenes_ce_auto(&consulta, 5).await {
            Ok(ordenes) => todas.extend(ordenes),
            Err(e) => ultimo_error = Some(e),
        }
    }
    if todas.is_empty() {
        if let Some(e) = ultimo_error {
            return Err(e);
        }
    }
    let mut vistos = std::collections::HashSet::new();
    todas.retain(|o| vistos.insert(o.codigo.clone()));
    Ok(todas)
}
/// Órdenes de catálogo complementarias a los resultados del API de compras
/// públicas (para no duplicar en la interfaz lo que el API ya lista).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComplementoCatalogoCe {
    /// Órdenes del catálogo que no están en el API (con su objeto).
    pub ordenes: Vec<OrdenCompraCe>,
    /// Órdenes del catálogo que ya aparecían en el API (omitidas).
    pub omitidas: usize,
}

/// Órdenes de catálogo del año que NO aparecen ya en los resultados del API
/// de compras públicas (que lista los procesos de catálogo con el código
/// `CE-…` en su OCID/título), con su objeto de contratación descargado.
pub async fn ordenes_complementarias(
    entidad: &str,
    ruc: Option<&str>,
    anio: i32,
    codigos_api: &[String],
) -> Result<ComplementoCatalogoCe, CommandError> {
    let ya_listadas: std::collections::HashSet<String> =
        codigos_api.iter().map(|c| normalizar_codigo_ce(c)).collect();
    let del_catalogo = ordenes_por_anio(entidad, ruc, anio).await?;
    let total = del_catalogo.len();
    let mut ordenes: Vec<OrdenCompraCe> = del_catalogo
        .into_iter()
        .filter(|o| !ya_listadas.contains(&normalizar_codigo_ce(&o.codigo)))
        .collect();
    let omitidas = total - ordenes.len();
    // Objeto de contratación desde el detalle público (lotes concurrentes).
    llenar_objetos(&mut ordenes).await;
    Ok(ComplementoCatalogoCe { ordenes, omitidas })
}

/// Texto visible de un fragmento HTML (sin etiquetas, espacios colapsados).
fn texto_visible(fragmento: &str) -> String {
    let mut salida = String::new();
    let mut en_tag = false;
    for c in fragmento.chars() {
        match c {
            '<' => en_tag = true,
            '>' => {
                en_tag = false;
                salida.push(' ');
            }
            _ if !en_tag => salida.push(c),
            _ => {}
        }
    }
    salida
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Separa el RUC final (13 dígitos) de un texto tipo razón social.
fn razon_y_ruc(texto: &str) -> (String, Option<String>) {
    let limpio = texto.trim();
    let digitos: String = limpio
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    let ruc: String = digitos.chars().rev().collect();
    if ruc.len() == 13 {
        let corte = limpio.len() - 13;
        return (
            limpio[..corte].trim().to_string(),
            Some(ruc),
        );
    }
    (limpio.to_string(), None)
}

/// Monto en formato del portal (`563.5000`), tolerando coma decimal.
fn monto_orden(texto: &str) -> Option<f64> {
    let limpio: String = texto
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect();
    if limpio.is_empty() {
        return None;
    }
    limpio.replace(',', ".").parse::<f64>().ok()
}

/// Total de registros que declara la respuesta de DataTables, si viene.
fn total_de_respuesta(cuerpo: &str) -> Option<usize> {
    let valor: serde_json::Value = serde_json::from_str(cuerpo).ok()?;
    valor
        .get("iTotalRecords")
        .or_else(|| valor.get("recordsTotal"))
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
}

/// `(oc_id, t_catalogo)` desde el enlace de detalle de una fila HTML
/// (`/obtener_detalle_orden/<oc_id>/<t_catalogo>`), si la fila lo trae.
fn detalle_desde_href(fila: &str) -> (Option<String>, Option<String>) {
    let Some(pos) = fila.find("/obtener_detalle_orden/") else {
        return (None, None);
    };
    let resto = &fila[pos + "/obtener_detalle_orden/".len()..];
    let mut partes = resto.split('/');
    let oc_id = partes.next().filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()));
    let t_catalogo = partes
        .next()
        .map(|s| s.trim_end_matches(|c: char| !c.is_ascii_digit()))
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()));
    (oc_id.map(str::to_string), t_catalogo.map(str::to_string))
}

/// Órdenes de la tabla de resultados (`<tr><td>Código</td>…`). La tabla trae
/// 7 columnas: Código, Entidad, Tipo catálogo, Estado, Proveedor, Monto y
/// Fecha de Emisión (verificado con la página real).
pub fn parsear_ordenes_ce(html: &str) -> Vec<OrdenCompraCe> {
    // El endpoint real responde JSON con la clave `context` (una entrada por
    // orden); si no es JSON, se parsea la tabla HTML de la página.
    if let Ok(valor) = serde_json::from_str::<serde_json::Value>(html) {
        if let Some(context) = valor.get("context").and_then(|c| c.as_array()) {
            return context
                .iter()
                .filter_map(|o| {
                    let (entidad, ruc_entidad_nombre) = razon_y_ruc(
                        &texto_json(o, "oc_ent_nombre").unwrap_or_default(),
                    );
                    let (proveedor, ruc_proveedor_nombre) = razon_y_ruc(
                        &texto_json(o, "oc_prov_razon_social").unwrap_or_default(),
                    );
                    Some(OrdenCompraCe {
                        codigo: texto_json(o, "oc_orden_compra_cod")?,
                        entidad,
                        ruc_entidad: texto_json(o, "oc_ent_ruc").or(ruc_entidad_nombre),
                        tipo_catalogo: texto_json(o, "nombre_catalogo")
                            .or_else(|| texto_json(o, "t_catalogo"))
                            .unwrap_or_default(),
                        estado: texto_json(o, "oc_txt_estado_orden").unwrap_or_default(),
                        proveedor,
                        ruc_proveedor: texto_json(o, "oc_prov_ruc").or(ruc_proveedor_nombre),
                        monto: numero_json(o, "oc_total_monto"),
                        fecha_emision: texto_json(o, "oc_fecha_hora_emision")
                            .unwrap_or_default(),
                        oc_id: texto_json(o, "oc_id"),
                        t_catalogo: texto_json(o, "t_catalogo"),
                        objeto: None,
                    })
                })
                .collect();
        }
    }
    let mut salida = Vec::new();
    let mut desde = 0usize;
    while let Some(rel) = html[desde..].find("<tr") {
        let inicio = desde + rel;
        let Some(cierre) = html[inicio..].find("</tr>") else {
            break;
        };
        let fila = &html[inicio..inicio + cierre];
        desde = inicio + cierre + 5;
        let celdas: Vec<String> = fila
            .split("<td")
            .skip(1)
            .map(|c| texto_visible(contenido_celda(c)))
            .collect();
        if celdas.len() < 7 || !celdas[0].starts_with("CE-") {
            continue;
        }
        let (entidad, ruc_entidad) = razon_y_ruc(&celdas[1]);
        let (proveedor, ruc_proveedor) = razon_y_ruc(&celdas[4]);
        let (oc_id, t_catalogo) = detalle_desde_href(fila);
        salida.push(OrdenCompraCe {
            codigo: celdas[0].clone(),
            entidad,
            ruc_entidad,
            tipo_catalogo: celdas[2].clone(),
            estado: celdas[3].clone(),
            proveedor,
            ruc_proveedor,
            monto: monto_orden(&celdas[5]),
            fecha_emision: celdas[6].clone(),
            oc_id,
            t_catalogo,
            objeto: None,
        });
    }
    salida
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_la_tabla_real_de_ordenes() {
        // Muestra real de la página (PDF de consulta del usuario).
        let html = "<table><tr><td>Código</td><td>Entidad Contratante</td><td>Tipo catálogo</td><td>Estado</td><td>Proveedor</td><td>Monto</td><td>Fecha de Emisión</td></tr>\
            <tr><td>CE-20260003143378</td><td>EMPRESA PUBLICA MUNICIPAL DE SERVICIOS DE RASTRO Y PLAZAS DE GANADO EMURPLAG EP0160048390001</td><td>Catálogo de vigencia tecnológica</td><td>Revisada</td><td>KMSOLUTIONS S.A.1792094429001</td><td>563.5000</td><td>2026-12-09 15:55:22</td></tr>\
            <tr><td>CE-20260003122758</td><td>EMPRESAPUBLICAMUNICIPALDESERVICIOSDERASTROYPLAZASDEGANADO 0160048390001</td><td>Servicios</td><td>Revisada</td><td>CN7 SEGURIDAD CIA. LTDA. 0190356884001</td><td>51852.5450</td><td>2026-10-21 19:57:54</td></tr>\
            <tr><td colspan=\"2\">Mostrando registros del 1 al 9 de un total de 9</td></tr></table>";
        let ordenes = parsear_ordenes_ce(html);
        assert_eq!(ordenes.len(), 2, "{ordenes:?}");
        assert_eq!(ordenes[0].codigo, "CE-20260003143378");
        assert_eq!(
            ordenes[0].entidad,
            "EMPRESA PUBLICA MUNICIPAL DE SERVICIOS DE RASTRO Y PLAZAS DE GANADO EMURPLAG EP"
        );
        assert_eq!(ordenes[0].ruc_entidad.as_deref(), Some("0160048390001"));
        assert_eq!(ordenes[0].tipo_catalogo, "Catálogo de vigencia tecnológica");
        assert_eq!(ordenes[0].estado, "Revisada");
        assert_eq!(ordenes[0].proveedor, "KMSOLUTIONS S.A.");
        assert_eq!(ordenes[0].ruc_proveedor.as_deref(), Some("1792094429001"));
        assert_eq!(ordenes[0].monto, Some(563.5));
        assert_eq!(ordenes[0].fecha_emision, "2026-12-09 15:55:22");
        assert_eq!(ordenes[1].monto, Some(51852.545));
    }

    #[test]
    fn parsea_la_respuesta_json_de_ordenes() {
        // Estructura documentada del endpoint: dataSrc «context».
        let json = r#"{"draw":1,"context":[{"oc_id":"a1","t_catalogo":"1","oc_orden_compra_cod":"CE-20260003143378","oc_ent_nombre":"EMPRESA X","oc_ent_ruc":"0160048390001","nombre_catalogo":"Catálogo de vigencia tecnológica","oc_txt_estado_orden":"Revisada","oc_prov_razon_social":"KMSOLUTIONS S.A.","oc_prov_ruc":"1792094429001","oc_total_monto":"563.5000","oc_fecha_hora_emision":"2026-12-09 15:55:22"}]}"#;
        let ordenes = parsear_ordenes_ce(json);
        assert_eq!(ordenes.len(), 1, "{ordenes:?}");
        assert_eq!(ordenes[0].codigo, "CE-20260003143378");
        assert_eq!(ordenes[0].entidad, "EMPRESA X");
        assert_eq!(ordenes[0].ruc_entidad.as_deref(), Some("0160048390001"));
        assert_eq!(ordenes[0].tipo_catalogo, "Catálogo de vigencia tecnológica");
        assert_eq!(ordenes[0].estado, "Revisada");
        assert_eq!(ordenes[0].proveedor, "KMSOLUTIONS S.A.");
        assert_eq!(ordenes[0].ruc_proveedor.as_deref(), Some("1792094429001"));
        assert_eq!(ordenes[0].monto, Some(563.5));
        assert_eq!(ordenes[0].fecha_emision, "2026-12-09 15:55:22");
    }

    #[test]
    fn candidatos_de_entidad_cubren_nombre_unido_separado_y_ruc() {
        let por_nombre = candidatos_entidad_ce(&BusquedaOrdenesCe {
            entidad: Some("Empresa Pública Municipal de Loja".to_string()),
            ruc: None,
            ..Default::default()
        });
        assert!(por_nombre.contains(&"Empresa Pública Municipal de Loja".to_string()));
        assert!(por_nombre.contains(&"EmpresaPublicaMunicipaldeLoja".to_string()));
        assert!(por_nombre.contains(&"Empresa Publica Municipal de Loja".to_string()));
        assert!(por_nombre.contains(&"EMPRESAPUBLICAMUNICIPALDELOJA".to_string()));

        let por_ruc = candidatos_entidad_ce(&BusquedaOrdenesCe {
            entidad: Some("Empresa Pública Municipal de Loja".to_string()),
            ruc: Some("0160048390001".to_string()),
            ..Default::default()
        });
        assert_eq!(por_ruc.first().map(String::as_str), Some("0160048390001"));
        assert!(por_ruc.iter().any(|c| c == "EmpresaPublicaMunicipaldeLoja"));
        assert!(!por_ruc.is_empty());
        assert!(candidatos_entidad_ce(&BusquedaOrdenesCe::default()).is_empty());
    }

    #[test]
    fn puntaje_de_entidad_prefiere_ruc_exacto_y_nombre_normalizado() {
        let candidata = EntidadCe {
            id_entidad: "1234".to_string(),
            rs_entidad: "EMPRESA PUBLICA MUNICIPAL DE LOJA".to_string(),
            ruc_entidad: Some("0160048390001".to_string()),
        };
        let consulta = BusquedaOrdenesCe {
            entidad: Some("empresa pública municipal de loja".to_string()),
            ruc: Some("0160048390001".to_string()),
            ..Default::default()
        };
        assert_eq!(puntaje_entidad_ce(&candidata, &consulta), 100);
        let solo_nombre = BusquedaOrdenesCe {
            entidad: Some("empresapublicamunicipaldeloja".to_string()),
            ..Default::default()
        };
        assert_eq!(puntaje_entidad_ce(&candidata, &solo_nombre), 90);
        let prefijo = BusquedaOrdenesCe {
            entidad: Some("EMPRESA PUBLICA MUNICIPAL".to_string()),
            ..Default::default()
        };
        assert_eq!(puntaje_entidad_ce(&candidata, &prefijo), 70);
        let otra = BusquedaOrdenesCe {
            entidad: Some("OTRA ENTIDAD".to_string()),
            ..Default::default()
        };
        assert_eq!(puntaje_entidad_ce(&candidata, &otra), 0);
    }

    #[test]
    fn parsea_entidades_del_portal() {
        let json = serde_json::json!([
            {"id_entidad": 1234, "rs_entidad": "EMPRESA X", "ruc_entidad": "0160048390001"}
        ]);
        let entidades = parsear_entidades_ce(&json);
        assert_eq!(entidades.len(), 1);
        // El id puede venir como número: se normaliza a texto.
        assert_eq!(entidades[0].id_entidad, "1234");
        assert_eq!(entidades[0].ruc_entidad.as_deref(), Some("0160048390001"));
    }

    #[test]
    fn lee_los_campos_del_formulario() {
        let html = "<input type=\"hidden\" name=\"csrfmiddlewaretoken\" value=\"abc123\">\
                    <input type=\"hidden\" name=\"captcha_0\" value=\"def456\" required>";
        assert_eq!(input_valor(html, "csrfmiddlewaretoken").as_deref(), Some("abc123"));
        assert_eq!(input_valor(html, "captcha_0").as_deref(), Some("def456"));
        assert_eq!(input_valor(html, "otro"), None);
    }

    #[test]
    fn razon_y_ruc_separa_el_identificador_final() {
        let (r, ruc) = razon_y_ruc("PROVEEDOR X 1792094429001");
        assert_eq!(r, "PROVEEDOR X");
        assert_eq!(ruc.as_deref(), Some("1792094429001"));
        let (r2, ruc2) = razon_y_ruc("SIN RUC");
        assert_eq!(r2, "SIN RUC");
        assert_eq!(ruc2, None);
    }

    #[test]
    fn detecta_avisos_de_captcha_rechazado() {
        assert!(captcha_rechazado("CAPTCHA incorrecto, intente de nuevo"));
        assert!(captcha_rechazado("El código de seguridad no coincide"));
        assert!(captcha_rechazado("captcha no es válido"));
        assert!(!captcha_rechazado(
            "<table><tr><td>CE-20260003143378</td></tr></table>"
        ));
    }

    #[test]
    fn normaliza_codigos_ce_del_api() {
        // El OCID del API trae el código CE con sufijos.
        assert_eq!(
            normalizar_codigo_ce("ocds-5wno2w-CE-20260003014667-282237"),
            "CE-20260003014667"
        );
        assert_eq!(
            normalizar_codigo_ce("CE-20260003014667"),
            "CE-20260003014667"
        );
        assert_eq!(
            normalizar_codigo_ce(" ce-20260003014667 "),
            "CE-20260003014667"
        );
        assert_eq!(normalizar_codigo_ce("SIN-CODIGO"), "SIN-CODIGO");
    }

    #[test]
    fn los_periodos_del_anio_cubren_el_anio() {
        let periodos = periodos_del_anio(2026);
        assert_eq!(
            periodos[0],
            ("2026-01-01".to_string(), "2026-04-30".to_string())
        );
        assert_eq!(
            periodos[1],
            ("2026-05-01".to_string(), "2026-08-31".to_string())
        );
        assert_eq!(
            periodos[2],
            ("2026-09-01".to_string(), "2026-12-31".to_string())
        );
    }

    #[test]
    fn extrae_el_objeto_del_detalle_de_una_orden() {
        // Fragmento del detalle público real (CE-20260003143378).
        let html = r#"<table>
            <tr><th colspan="8" class="text-uppercase text-center text-white">Detalle</th></tr>
            <tr>
                <td scope="row">45160031118</td>
                <td scope="row"> <b>*IMPRESORA MULTIFUNCION LED O LASER COLOR A4</b>
                    <strong><p class="text-align">MARCA: KYOCERA</p></strong>
                    <ul><li><p class="text-align">CPC: 45160031118</p></li></ul>
                </td>
                <td scope="row">1</td>
                <td scope="row">490,0000</td>
            </tr>
        </table>"#;
        assert_eq!(
            texto_objeto(html),
            "*IMPRESORA MULTIFUNCION LED O LASER COLOR A4"
        );
        assert_eq!(texto_objeto("<html>sin detalle</html>"), "");
    }

    #[test]
    fn parsea_el_detalle_publico_de_una_orden() {
        // Estructura real del detalle público (CE-20260003143378).
        let html = r#"<table class="table table-bordered table-striped table-sm">
            <tbody>
                <tr>
                    <td class="text-center">CE-20260003143378</td>
                    <td class="text-center">Revisada</td>
                    <td class="text-center">2026-12-09 15:55:22</td>
                </tr>
                <tr class="Primary">
                    <td colspan="2" class="text-center"><strong>Entidad Contratante</strong></td>
                    <td class="text-center"><strong>RUC</strong></td>
                </tr>
                <tr class="table-light">
                    <td class="text-center" colspan="2">EMPRESA PUBLICA MUNICIPAL DE RASTRO</td>
                    <td class="text-center">0160048390001</td>
                </tr>
                <tr class="Primary">
                    <td class="text-center"><strong>Razón Social</strong></td>
                    <td class="text-center"><strong>RUC</strong></td>
                    <td class="text-center"><strong>Nombre Comercial</strong></td>
                </tr>
                <tr class="table-light">
                    <td class="text-center">KMSOLUTIONS S.A.</td>
                    <td class="text-center">1792094429001</td>
                    <td class="text-center">KMSOLUTIONS S.A.</td>
                </tr>
            </tbody>
        </table>
        <table class="table table-bordered">
            <tbody>
                <tr class="Primary">
                    <td><strong>CPC</strong></td>
                    <td><strong>Descripción</strong></td>
                    <td><strong>Cant</strong></td>
                    <td><strong>V. Unitario</strong></td>
                    <td><strong>Descuento</strong></td>
                    <td><strong>Sub. Total</strong></td>
                    <td><strong>Impuesto(%)</strong></td>
                    <td><strong>V. Total</strong></td>
                </tr>
                <tr>
                    <td scope="row">45160031118</td>
                    <td scope="row"> <b>*IMPRESORA MULTIFUNCION</b> MARCA: KYOCERA</td>
                    <td scope="row">1</td>
                    <td scope="row">490,0000</td>
                    <td scope="row">0,0000</td>
                    <td scope="row">490,0000 </td>
                    <td scope="row">15</td>
                    <td scope="row">563,5000</td>
                </tr>
            </tbody>
        </table>
        <div class="row text-white"><div class="col-4">Subtotal</div><div class="col-3"><span class="text-dark">490,0000</span></div></div>
        <div class="row text-white"><div class="col-4">Impuesto al valor agregado (15%)</div><div class="col-3"><span class="text-dark">73,5000</span></div></div>
        <div class="row text-white"><div class="col-4">Total</div><div class="col-3"><span class="text-dark">563,5000</span></div></div>
        <div class="row text-white"><div class="col-4">Número de Items</div><div class="col-3"><span class="text-dark">1</span></div></div>
        <div class="row text-white"><div class="col-4">Total de la orden </div><div class="col-3"><span class="text-dark">563,5000</span></div></div>"#;
        let detalle = parsear_detalle_orden(html, "3143378", "1");
        assert_eq!(detalle.codigo.as_deref(), Some("CE-20260003143378"));
        assert_eq!(detalle.estado.as_deref(), Some("Revisada"));
        assert_eq!(detalle.fecha_emision.as_deref(), Some("2026-12-09 15:55:22"));
        assert_eq!(
            detalle.entidad.as_deref(),
            Some("EMPRESA PUBLICA MUNICIPAL DE RASTRO")
        );
        assert_eq!(detalle.ruc_entidad.as_deref(), Some("0160048390001"));
        assert_eq!(detalle.proveedor.as_deref(), Some("KMSOLUTIONS S.A."));
        assert_eq!(detalle.ruc_proveedor.as_deref(), Some("1792094429001"));
        assert_eq!(detalle.items.len(), 1);
        assert_eq!(detalle.items[0].cpc.as_deref(), Some("45160031118"));
        assert_eq!(detalle.items[0].valor_total, Some(563.5));
        assert_eq!(detalle.subtotal, Some(490.0));
        assert_eq!(detalle.iva, Some(73.5));
        assert_eq!(detalle.total, Some(563.5));
        assert_eq!(detalle.numero_items, Some(1));
    }

    /// Consulta real al portal (red): `cargo test consulta_real -- --ignored`.
    #[tokio::test]
    #[ignore = "requiere red y el portal responde en vivo"]
    async fn consulta_real_con_ocr() {
        let consulta = BusquedaOrdenesCe {
            ruc: Some("0160048390001".to_string()),
            desde: "2026-09-21".to_string(),
            hasta: "2026-12-22".to_string(),
            ..Default::default()
        };
        let ordenes = buscar_ordenes_ce_auto(&consulta, 5)
            .await
            .expect("la consulta automática debe funcionar");
        assert_eq!(ordenes.len(), 9, "{ordenes:?}");
    }

    /// Consulta real complementaria (red): `cargo test complemento_real -- --ignored`.
    #[tokio::test]
    #[ignore = "requiere red y el portal responde en vivo"]
    async fn complemento_real_con_ocr() {
        // Un código que el API ya lista no debe volver a aparecer.
        let ya_en_api = vec!["ocds-5wno2w-CE-20260003143378-1".to_string()];
        let res = ordenes_complementarias("0160048390001", Some("0160048390001"), 2026, &ya_en_api)
            .await
            .expect("la consulta complementaria debe funcionar");
        println!(
            "omitidas={} nuevas={}",
            res.omitidas,
            res.ordenes.len()
        );
        for o in &res.ordenes {
            println!(
                "{} | {:?} | {} | {}",
                o.codigo,
                o.objeto,
                o.proveedor,
                o.monto.unwrap_or(0.0)
            );
        }
        assert!(res.omitidas >= 1, "el código del API debe omitirse");
        assert!(
            !res.ordenes.iter().any(|o| o.codigo == "CE-20260003143378"),
            "la orden ya listada por el API no debe repetirse"
        );
        assert!(
            res.ordenes.iter().any(|o| o.objeto.is_some()),
            "al menos una orden nueva debe traer su objeto"
        );
    }
}
