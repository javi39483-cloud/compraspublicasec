//! Consulta pública de órdenes de compra del Catálogo Electrónico
//! (`ordenesdecompracatalogo.compraspublicas.gob.ec`), usando el mismo flujo
//! que su página: se abre la consulta con una sesión propia, se obtiene el
//! CAPTCHA (imagen que resuelve la persona usuaria) y se envía la búsqueda a
//! `/obtener_ordenes/`. NUNCA se resuelve ni se evade el CAPTCHA: se muestra
//! su imagen y se envía el texto que escribe la persona.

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
pub async fn resolver_entidad_ce(texto: &str) -> Result<Vec<EntidadCe>, CommandError> {
    let cliente = cliente_ce()?;
    let limpio = texto.trim().replace(' ', "%20");
    let url = format!("{BASE_CE}/consulta_entidad_proveedor/{limpio}/E");
    let respuesta = cliente.get(url).send().await.map_err(|_| error_ce())?;
    let cuerpo = respuesta.text().await.map_err(|_| error_ce())?;
    let valor: serde_json::Value = serde_json::from_str(&cuerpo).map_err(|_| error_ce())?;
    Ok(parsear_entidades_ce(&valor))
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
}

/// Sesión abierta a la espera del CAPTCHA: cookie, token CSRF e id del
/// CAPTCHA (caduca; se descarta al usarse o al reemplazarse).
struct SesionCe {
    cookie: String,
    csrf: String,
    captcha_0: String,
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

/// Abre una consulta nueva y devuelve el CAPTCHA a resolver (imagen base64)
/// con el token de la sesión.
pub async fn iniciar_captcha() -> Result<CaptchaCe, CommandError> {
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
    // Imagen del CAPTCHA: /captcha/image/<captcha_0>/
    let imagen = cliente
        .get(format!("{BASE_CE}/captcha/image/{captcha_0}/"))
        .header(reqwest::header::COOKIE, &cookie)
        .send()
        .await
        .map_err(|_| error_ce())?;
    let bytes = imagen.bytes().await.map_err(|_| error_ce())?;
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
        mapa.insert(
            token.clone(),
            SesionCe {
                cookie,
                csrf,
                captcha_0,
            },
        );
    }
    Ok(CaptchaCe {
        token,
        imagen_png_base64: base64::engine::general_purpose::STANDARD.encode(&bytes),
    })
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
    let cliente = cliente_ce()?;
    // El campo `entidad` del formulario es el id interno del portal: se
    // resuelve por RUC o razón social (búsqueda inicial, sin CAPTCHA).
    let texto_entidad = consulta
        .ruc
        .clone()
        .or_else(|| consulta.entidad.clone())
        .unwrap_or_default();
    let mut id_entidad = String::new();
    if !texto_entidad.trim().is_empty() {
        if let Ok(entidades) = resolver_entidad_ce(&texto_entidad).await {
            let elegida = consulta
                .ruc
                .as_ref()
                .and_then(|r| {
                    entidades
                        .iter()
                        .find(|e| e.ruc_entidad.as_deref() == Some(r.trim()))
                })
                .or_else(|| entidades.first());
            if let Some(e) = elegida {
                id_entidad = e.id_entidad.clone();
            }
        }
    }
    // Valida el CAPTCHA escrito por la persona ANTES de buscar (el portal lo
    // revisa en /validar_datos/); si responde inválido, no se envía nada.
    let validacion: serde_json::Value = match cliente
        .post(format!("{BASE_CE}/validar_datos/"))
        .header(reqwest::header::COOKIE, &sesion.cookie)
        .header("X-CSRFToken", &sesion.csrf)
        .form(&[
            ("captcha_key", sesion.captcha_0.clone()),
            ("captcha_value", captcha.trim().to_string()),
            ("desde", consulta.desde.clone()),
            ("hasta", consulta.hasta.clone()),
        ])
        .send()
        .await
    {
        Ok(r) => r
            .text()
            .await
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(serde_json::Value::Null),
        Err(_) => serde_json::Value::Null,
    };
    if validacion.get("is_valid").and_then(|v| v.as_bool()) == Some(false) {
        return Err(error_captcha());
    }
    let pares: Vec<(String, String)> = vec![
        ("csrfmiddlewaretoken".to_string(), sesion.csrf),
        ("captcha_0".to_string(), sesion.captcha_0),
        ("captcha_1".to_string(), captcha.trim().to_string()),
        ("entidad".to_string(), id_entidad),
        ("proveedor".to_string(), String::new()),
        ("producto".to_string(), String::new()),
        ("tipo".to_string(), consulta.tipo.clone().unwrap_or_default()),
        (
            "estado".to_string(),
            consulta.estado.clone().unwrap_or_default(),
        ),
        (
            "codigo".to_string(),
            consulta.codigo.clone().unwrap_or_default(),
        ),
        ("desde".to_string(), consulta.desde.clone()),
        ("hasta".to_string(), consulta.hasta.clone()),
    ];
    let respuesta = cliente
        .post(format!("{BASE_CE}/obtener_ordenes/"))
        .header(reqwest::header::COOKIE, sesion.cookie)
        .header(reqwest::header::REFERER, format!("{BASE_CE}/"))
        .form(&pares)
        .send()
        .await
        .map_err(|_| error_ce())?;
    let html = respuesta.text().await.map_err(|_| error_ce())?;
    let ordenes = parsear_ordenes_ce(&html);
    // CAPTCHA rechazado: el portal responde con la página y el aviso, sin filas.
    if ordenes.is_empty() {
        let bajo = crate::sercop::sin_tildes(&html).to_lowercase();
        if bajo.contains("captcha incorrecto")
            || bajo.contains("codigo de seguridad")
            || bajo.contains("captcha no es valido")
        {
            return Err(error_captcha());
        }
    }
    Ok(ordenes)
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
                    Some(OrdenCompraCe {
                        codigo: texto_json(o, "oc_orden_compra_cod")?,
                        entidad: texto_json(o, "oc_ent_nombre").unwrap_or_default(),
                        ruc_entidad: texto_json(o, "oc_ent_ruc"),
                        tipo_catalogo: texto_json(o, "nombre_catalogo")
                            .or_else(|| texto_json(o, "t_catalogo"))
                            .unwrap_or_default(),
                        estado: texto_json(o, "oc_txt_estado_orden").unwrap_or_default(),
                        proveedor: texto_json(o, "oc_prov_razon_social").unwrap_or_default(),
                        ruc_proveedor: texto_json(o, "oc_prov_ruc"),
                        monto: numero_json(o, "oc_total_monto"),
                        fecha_emision: texto_json(o, "oc_fecha_hora_emision")
                            .unwrap_or_default(),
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
            .map(|c| texto_visible(c))
            .collect();
        if celdas.len() < 7 || !celdas[0].starts_with("CE-") {
            continue;
        }
        let (entidad, ruc_entidad) = razon_y_ruc(&celdas[1]);
        let (proveedor, ruc_proveedor) = razon_y_ruc(&celdas[4]);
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
}
