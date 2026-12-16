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
const BASE_PROD: &str = "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras";
/// Host único permitido para redirects (mismo criterio que el cliente SERCOP).
const HOST_SOCE: &str = "www.compraspublicas.gob.ec";
/// UA de navegador: el portal sirve la página pública completa a clientes
/// tipo navegador (verificado en vivo).
const USER_AGENT_SOCE: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36";
const TIMEOUT_HTTP: Duration = Duration::from_secs(20);
/// Máximo de documentos devueltos por proceso.
const MAX_DOCUMENTOS: usize = 100;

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
async fn documentos_soce_en(base: &str, codigo: &str) -> Result<Vec<DocumentoSorce>, CommandError> {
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
    let host_redirect = host.clone();
    let http = reqwest::Client::builder()
        .timeout(TIMEOUT_HTTP)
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
        .map_err(|_| error_generico())?;

    let url = format!("{base_limpia}/ProcesoContratacion/tab.php");
    let id_con_coma = format!("{id},");
    let mut respuesta = http
        .get(&url)
        .query(&[("tab", "6"), ("id", id_con_coma.as_str())])
        .send()
        .await
        .map_err(|_| error_generico())?;
    if !respuesta.status().is_success() {
        return Err(error_generico());
    }
    if let Some(largo) = respuesta.content_length() {
        if largo as usize > crate::sercop::MAX_BYTES_PROD {
            return Err(error_generico());
        }
    }
    // Lectura por chunks con tope acumulativo (la página legítima mide
    // ~30 KB; un servidor hostil no puede forzar una descarga sin tope).
    let mut acumulado: Vec<u8> = Vec::new();
    loop {
        match respuesta.chunk().await {
            Ok(Some(chunk)) => {
                if acumulado.len() + chunk.len() > crate::sercop::MAX_BYTES_PROD {
                    return Err(error_generico());
                }
                acumulado.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(_) => return Err(error_generico()),
        }
    }
    // La muestra viva viene en UTF-8; si un día llegara en Latin-1, se
    // decodifica byte a byte en vez de perder las vocales acentuadas.
    let html = match String::from_utf8(acumulado) {
        Ok(texto) => texto,
        Err(e) => e.into_bytes().iter().map(|&b| b as char).collect(),
    };
    Ok(parsear_documentos_soce(&html))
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
}
