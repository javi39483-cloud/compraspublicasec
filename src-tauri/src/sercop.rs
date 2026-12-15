//! Cliente SERCOP (datos abiertos): búsqueda `search_ocds` y detalle `record`.
//!
//! # Captura real (verificada en vivo)
//!
//! El 2026-12-15 se capturó la respuesta real de ambos endpoints (el primer
//! intento devolvió 429; tras una espera corta el reintento único devolvió
//! 200). Las fixtures reducidas en `tests/fixtures/` provienen de esa
//! captura (primeros registros, sin datos personales):
//!
//! - `GET /search_ocds`: claves de nivel superior `total`, `page`, `pages`,
//!   `data`. Cada ítem de `data` trae `id`, `ocid`, `year`, `month`,
//!   `method`, `internal_type`, `locality`, `region`, `suppliers`, `buyer`,
//!   `amount` (número como string), `date`, `title`, `description` y
//!   `budget` (string). El parser lee `data[].ocid|title|buyer|method` y el
//!   monto desde `amount` (con respaldo en `budget`), aceptando número JSON
//!   o string numérico. La búsqueda NO trae estado, fecha de fin ni CPC:
//!   `estado`/`fecha_fin` quedan en `None` y `cpc_codes` vacío (el parser
//!   tolera esas claves si algún día aparecen). El payload sí trae `total`
//!   y `pages`, pero el tipo Fase 1 `ProcesoPagina` expone solo `procesos`
//!   y `pagina` (decisión de alcance; se puede ampliar después).
//! - `GET /record`: claves de nivel superior `uri`, `license`, `version`,
//!   `releases`, `publisher`, `publishedDate` (la fixture reducida omite
//!   `extensions` y `publicationPolicy`). No hay `compiledRelease`: el
//!   parser lee `releases[0]` (con tolerancia a `records[].compiledRelease`
//!   o `compiledRelease` si la forma cambiara). De la release lee `ocid`,
//!   `buyer.{id,name}`, `tender.title`, `tender.value.amount`,
//!   `tender.status`, `tender.procurementMethod`,
//!   `tender.procuringEntity.name`, `tender.tenderPeriod.endDate` y
//!   `tender.enquiryPeriod.endDate` (estos dos últimos ausentes en la
//!   muestra ⇒ `fecha_fin = None`). Los ítems salen de
//!   `awards[].items[]`: `description`, `quantity`, CPC desde
//!   `classification.id` (con respaldo en `additionalClassifications[0].id`)
//!   y precio unitario desde `unit.value.amount` (con respaldo en
//! `valueBreakdown` "Precio unitario"). `entidad_ruc` se deriva de
//! `buyer.id` quitando el prefijo `EC-RUC-` (en la muestra:
//! `EC-RUC-1760001120001` ⇒ `1760001120001`); si solo está
//! `procuringEntity.id` —que trae un sufijo extra tipo `-2455`— se toman
//! los dígitos iniciales del RUC.
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::store::{CacheEntry, Store, StoreError};

/// Base oficial de datos abiertos del SERCOP (sin clave de API).
pub const BASE_OFICIAL: &str = "https://datosabiertos.compraspublicas.gob.ec/PLATAFORMA/api";

/// Tamaño máximo de respuesta aceptado en producción (bytes).
pub const MAX_BYTES_PROD: usize = 5_000_000;

const TTL_PROD: Duration = Duration::from_secs(300);
const TIMEOUT_HTTP: Duration = Duration::from_secs(30);
const USER_AGENT: &str = "LicitaEC-Escritorio/0.1";

// ---------------------------------------------------------------------------
// Tipos de dominio
// ---------------------------------------------------------------------------

/// Parámetros de búsqueda contra `search_ocds`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchParams {
    pub year: u32,
    pub page: Option<u32>,
    pub search: Option<String>,
    pub buyer: Option<String>,
    pub supplier: Option<String>,
}

/// Resumen de un proceso tal como lo devuelve la búsqueda.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcesoResumen {
    pub ocid: String,
    pub titulo: Option<String>,
    pub entidad: Option<String>,
    pub metodo: Option<String>,
    pub estado: Option<String>,
    pub monto_usd: Option<f64>,
    pub fecha_fin: Option<String>,
    pub cpc_codes: Vec<String>,
}

impl ProcesoResumen {
    /// Convierte al `Proceso` mínimo de matching CPC.
    ///
    /// Un método desconocido queda como `""`, que `cpc.rs` nunca trata
    /// como Ínfima Cuantía/Direct (la comparación es exacta).
    pub fn a_proceso_cpc(&self) -> crate::cpc::Proceso {
        crate::cpc::Proceso {
            ocid: self.ocid.clone(),
            metodo: self.metodo.clone().unwrap_or_default(),
        }
    }
}

/// Ítem de un proceso (línea del detalle).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemProceso {
    pub codigo_cpc: Option<String>,
    pub descripcion: Option<String>,
    pub cantidad: Option<f64>,
    pub precio_unitario: Option<f64>,
}

/// Detalle completo de un proceso (`record`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcesoDetalle {
    pub ocid: String,
    pub titulo: Option<String>,
    pub entidad: Option<String>,
    pub entidad_ruc: Option<String>,
    pub metodo: Option<String>,
    pub estado: Option<String>,
    pub monto_usd: Option<f64>,
    pub fecha_fin: Option<String>,
    pub items: Vec<ItemProceso>,
}

/// Una página de resultados de búsqueda.
///
/// El payload real trae `total` y `pages`, pero el tipo Fase 1 expone solo
/// esta página de procesos y su número (ver nota de módulo).
#[derive(Debug, Clone, PartialEq)]
pub struct ProcesoPagina {
    pub procesos: Vec<ProcesoResumen>,
    pub pagina: u32,
}

/// Resultado de una búsqueda, con procedencia del dato.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchOutcome {
    pub pagina: ProcesoPagina,
    pub desde_cache: bool,
    pub obsoleto: bool,
}

/// Error del cliente SERCOP. Mensajes en español orientados al usuario.
#[derive(Debug)]
pub enum ErrorSercop {
    /// El SERCOP respondió 429 y se agotaron los reintentos sin caché útil.
    RateLimited,
    /// Otro código HTTP (4xx inmediato, o 5xx tras agotar reintentos sin caché).
    HttpStatus(u16),
    /// Fallo de red/timeout tras agotar reintentos sin caché útil.
    Network(String),
    /// El cuerpo no es JSON válido o no tiene la forma esperada.
    Parse(String),
    /// La respuesta supera `max_bytes` (se detecta antes de parsear/cachear).
    TooLarge,
    /// Fallo de la caché local SQLite.
    Cache(StoreError),
}

impl fmt::Display for ErrorSercop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorSercop::RateLimited => write!(
                f,
                "El SERCOP limitó las solicitudes (429). Espera un momento e inténtalo de nuevo."
            ),
            ErrorSercop::HttpStatus(codigo) => {
                write!(f, "El SERCOP respondió con código {codigo}.")
            }
            ErrorSercop::Network(detalle) => {
                write!(f, "Sin conexión con el SERCOP: {detalle}")
            }
            ErrorSercop::Parse(detalle) => {
                write!(f, "Respuesta del SERCOP no válida: {detalle}")
            }
            ErrorSercop::TooLarge => write!(
                f,
                "La respuesta del SERCOP supera el tamaño máximo permitido."
            ),
            ErrorSercop::Cache(e) => write!(f, "Error de caché local: {e}"),
        }
    }
}

impl std::error::Error for ErrorSercop {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ErrorSercop::Cache(e) => Some(e),
            _ => None,
        }
    }
}

impl From<StoreError> for ErrorSercop {
    fn from(e: StoreError) -> Self {
        ErrorSercop::Cache(e)
    }
}

// ---------------------------------------------------------------------------
// Claves de caché y frescura
// ---------------------------------------------------------------------------

fn texto_o_vacio(valor: &Option<String>) -> String {
    match valor {
        Some(t) => t.trim().to_string(),
        None => String::new(),
    }
}

/// Clave de caché de una búsqueda (opciones normalizadas a vacío con trim).
pub(crate) fn clave_busqueda(p: &SearchParams) -> String {
    format!(
        "search:{}:{}:{}:{}:{}",
        p.year,
        p.page.unwrap_or(1),
        texto_o_vacio(&p.search),
        texto_o_vacio(&p.buyer),
        texto_o_vacio(&p.supplier),
    )
}

/// Clave de caché de un detalle.
pub(crate) fn clave_record(ocid: &str) -> String {
    format!("record:{ocid}")
}

/// ¿La entrada guardada en `guardada_en` (RFC3339) sigue fresca según `ttl`?
/// Una marca ilegible se trata como obsoleta; una marca en el futuro
/// (reloj corrido) se trata como fresca.
pub(crate) fn es_fresca(guardada_en: &str, ttl: Duration, ahora: DateTime<Utc>) -> bool {
    match DateTime::parse_from_rfc3339(guardada_en) {
        Ok(guardada) => {
            let edad = ahora.signed_duration_since(guardada.with_timezone(&Utc));
            match edad.to_std() {
                Ok(edad) => edad < ttl,
                Err(_) => true,
            }
        }
        Err(_) => false,
    }
}

// ---------------------------------------------------------------------------
// Cliente
// ---------------------------------------------------------------------------

/// Cliente HTTP del SERCOP con caché SQLite y backoff ante 429/5xx/red.
///
/// El `Mutex<Store>` se bloquea solo el tiempo de `cache_get`/`cache_put`,
/// nunca a través de un `.await` (Store es `!Sync`).
pub struct SercopClient {
    http: reqwest::Client,
    base: String,
    cache: Arc<Mutex<Store>>,
    ttl: Duration,
    retry_delays: Vec<Duration>,
    max_bytes: usize,
}

fn cliente_http() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(TIMEOUT_HTTP)
        .user_agent(USER_AGENT)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

/// Backoff de producción: 60s·2^n con tope de 300s (4 reintentos).
fn delays_produccion() -> Vec<Duration> {
    (0..4)
        .map(|n| Duration::from_secs(60u64.checked_shl(n).unwrap_or(u64::MAX).min(300)))
        .collect()
}

impl SercopClient {
    /// Cliente de producción: base oficial, TTL 300s, backoff 60s·2^n (tope
    /// 300s) y máximo 5 MB por respuesta.
    pub fn new(cache: Arc<Mutex<Store>>) -> Self {
        Self::en_test(
            BASE_OFICIAL.to_string(),
            cache,
            TTL_PROD,
            delays_produccion(),
            MAX_BYTES_PROD,
        )
    }

    /// Constructor configurable (tests con servidor mock y delays cortos).
    pub fn en_test(
        base: String,
        cache: Arc<Mutex<Store>>,
        ttl: Duration,
        retry_delays: Vec<Duration>,
        max_bytes: usize,
    ) -> Self {
        SercopClient {
            http: cliente_http(),
            base: base.trim_end_matches('/').to_string(),
            cache,
            ttl,
            retry_delays,
            max_bytes,
        }
    }

    /// Busca procesos. Sirve caché fresca sin consultar la red; ante fallo
    /// tras reintentos devuelve la caché obsoleta si existe
    /// (`desde_cache = true`, `obsoleto = true`).
    pub async fn search(&self, p: &SearchParams) -> Result<SearchOutcome, ErrorSercop> {
        let clave = clave_busqueda(p);
        let pagina_pedida = p.page.unwrap_or(1);

        if let Some(entrada) = self.cache_get(&clave)? {
            if es_fresca(&entrada.guardada_en, self.ttl, Utc::now()) {
                let pagina = parsear_pagina(&entrada.respuesta_json, pagina_pedida)?;
                return Ok(SearchOutcome {
                    pagina,
                    desde_cache: true,
                    obsoleto: false,
                });
            }
        }

        let url = format!("{}/search_ocds", self.base);
        let mut consulta: Vec<(&str, String)> = vec![("year", p.year.to_string())];
        if let Some(pagina) = p.page {
            consulta.push(("page", pagina.to_string()));
        }
        for (nombre, valor) in [
            ("search", &p.search),
            ("buyer", &p.buyer),
            ("supplier", &p.supplier),
        ] {
            if let Some(v) = valor {
                let v = v.trim();
                if !v.is_empty() {
                    consulta.push((nombre, v.to_string()));
                }
            }
        }

        let cuerpo = match self.descargar(&url, &consulta).await {
            Ok(c) => c,
            Err(FallaDescarga::Inmediata(e)) => return Err(e),
            Err(FallaDescarga::Agotada(e)) => {
                if let Some(entrada) = self.cache_get(&clave)? {
                    if let Ok(pagina) = parsear_pagina(&entrada.respuesta_json, pagina_pedida) {
                        return Ok(SearchOutcome {
                            pagina,
                            desde_cache: true,
                            obsoleto: true,
                        });
                    }
                }
                return Err(e);
            }
        };

        let pagina = parsear_pagina(&cuerpo, pagina_pedida)?;
        self.cache_put(&clave, &cuerpo)?;
        Ok(SearchOutcome {
            pagina,
            desde_cache: false,
            obsoleto: false,
        })
    }

    /// Detalle de un proceso por OCID. Con caché obsoleta y fallo tras
    /// reintentos devuelve el detalle guardado (sin bandera: la firma no
    /// expone procedencia para `record`).
    pub async fn record(&self, ocid: &str) -> Result<ProcesoDetalle, ErrorSercop> {
        let clave = clave_record(ocid);

        if let Some(entrada) = self.cache_get(&clave)? {
            if es_fresca(&entrada.guardada_en, self.ttl, Utc::now()) {
                return parsear_detalle(&entrada.respuesta_json, ocid);
            }
        }

        let url = format!("{}/record", self.base);
        let consulta: Vec<(&str, String)> = vec![("ocid", ocid.to_string())];

        let cuerpo = match self.descargar(&url, &consulta).await {
            Ok(c) => c,
            Err(FallaDescarga::Inmediata(e)) => return Err(e),
            Err(FallaDescarga::Agotada(e)) => {
                if let Some(entrada) = self.cache_get(&clave)? {
                    if let Ok(detalle) = parsear_detalle(&entrada.respuesta_json, ocid) {
                        return Ok(detalle);
                    }
                }
                return Err(e);
            }
        };

        let detalle = parsear_detalle(&cuerpo, ocid)?;
        self.cache_put(&clave, &cuerpo)?;
        Ok(detalle)
    }

    /// Descarga con reintentos solo ante 429, 5xx o fallo de red/timeout.
    ///
    /// Intentos = `retry_delays.len() + 1`, durmiendo `retry_delays[i]`
    /// entre intentos. Otros 4xx y los cuerpos que superan `max_bytes` son
    /// inmediatos (sin reintento ni respaldo de caché: son autoritativos).
    /// El tamaño se acota ANTES de parsear/cachear: primero
    /// `content-length` si viene, y luego el largo real de los bytes ya
    /// descargados (descarga completa en memoria; aceptable a la escala de
    /// esta app, con tope de 5 MB en producción).
    async fn descargar(
        &self,
        url: &str,
        consulta: &[(&str, String)],
    ) -> Result<String, FallaDescarga> {
        let intentos = self.retry_delays.len() + 1;
        let mut ultimo: Option<ErrorSercop> = None;

        for i in 0..intentos {
            if i > 0 {
                tokio::time::sleep(self.retry_delays[i - 1]).await;
            }
            let respuesta = match self.http.get(url).query(consulta).send().await {
                Ok(r) => r,
                Err(e) => {
                    ultimo = Some(ErrorSercop::Network(e.to_string()));
                    continue;
                }
            };
            let codigo = respuesta.status().as_u16();
            if codigo == 429 {
                ultimo = Some(ErrorSercop::RateLimited);
                continue;
            }
            if (500..600).contains(&codigo) {
                ultimo = Some(ErrorSercop::HttpStatus(codigo));
                continue;
            }
            if !(200..300).contains(&codigo) {
                return Err(FallaDescarga::Inmediata(ErrorSercop::HttpStatus(codigo)));
            }
            if let Some(largo) = respuesta.content_length() {
                if largo as usize > self.max_bytes {
                    return Err(FallaDescarga::Inmediata(ErrorSercop::TooLarge));
                }
            }
            let bytes = match respuesta.bytes().await {
                Ok(b) => b,
                Err(e) => {
                    ultimo = Some(ErrorSercop::Network(e.to_string()));
                    continue;
                }
            };
            if bytes.len() > self.max_bytes {
                return Err(FallaDescarga::Inmediata(ErrorSercop::TooLarge));
            }
            return match String::from_utf8(bytes.to_vec()) {
                Ok(texto) => Ok(texto),
                Err(e) => Err(FallaDescarga::Inmediata(ErrorSercop::Parse(e.to_string()))),
            };
        }

        Err(FallaDescarga::Agotada(ultimo.unwrap_or_else(|| {
            ErrorSercop::Network("sin respuesta".to_string())
        })))
    }

    fn cache_get(&self, clave: &str) -> Result<Option<CacheEntry>, ErrorSercop> {
        let store = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        Ok(store.cache_get(clave)?)
    }

    fn cache_put(&self, clave: &str, cuerpo: &str) -> Result<(), ErrorSercop> {
        let store = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        Ok(store.cache_put(clave, cuerpo)?)
    }
}

/// Fallo de descarga: inmediato (sin reintento ni caché) o agotado
/// (reintentos consumidos; el llamador puede respaldarse en caché obsoleta).
enum FallaDescarga {
    Inmediata(ErrorSercop),
    Agotada(ErrorSercop),
}

// ---------------------------------------------------------------------------
// Parsing tolerante (nunca panic: campos desconocidos/ausentes ⇒ None)
// ---------------------------------------------------------------------------

fn texto(valor: Option<&Value>) -> Option<String> {
    match valor {
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn numero(valor: Option<&Value>) -> Option<f64> {
    match valor {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn en<'a>(valor: &'a Value, ruta: &[&str]) -> Option<&'a Value> {
    let mut actual = valor;
    for paso in ruta {
        actual = actual.get(*paso)?;
    }
    Some(actual)
}

fn texto_en(valor: &Value, ruta: &[&str]) -> Option<String> {
    texto(en(valor, ruta))
}

fn numero_en(valor: &Value, ruta: &[&str]) -> Option<f64> {
    numero(en(valor, ruta))
}

/// Extrae el RUC de un id tipo `EC-RUC-1760001120001` (o con sufijo
/// `-2455`): dígitos iniciales tras quitar el prefijo, mínimo 10.
fn ruc_desde_id(id: &str) -> Option<String> {
    let resto = id
        .strip_prefix("EC-RUC-")
        .or_else(|| id.strip_prefix("ec-ruc-"))
        .unwrap_or(id);
    let digitos: String = resto.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digitos.len() >= 10 {
        Some(digitos.chars().take(13).collect())
    } else {
        None
    }
}

fn resumen_desde(item: &Value) -> Option<ProcesoResumen> {
    let ocid = texto(item.get("ocid"))?;
    let cpc_codes = match item.get("cpc_codes").and_then(|v| v.as_array()) {
        Some(arr) => arr.iter().filter_map(|v| texto(Some(v))).collect(),
        None => match item.get("items").and_then(|v| v.as_array()) {
            Some(arr) => arr
                .iter()
                .filter_map(|it| texto_en(it, &["classification", "id"]))
                .collect(),
            None => Vec::new(),
        },
    };
    Some(ProcesoResumen {
        ocid,
        titulo: texto(item.get("title")).or_else(|| texto(item.get("titulo"))),
        entidad: texto(item.get("buyer")).or_else(|| texto(item.get("entidad"))),
        metodo: texto(item.get("method"))
            .or_else(|| texto(item.get("metodo")))
            .or_else(|| texto(item.get("procurementMethod"))),
        estado: texto(item.get("status")).or_else(|| texto(item.get("estado"))),
        monto_usd: numero(item.get("amount"))
            .or_else(|| numero(item.get("monto_usd")))
            .or_else(|| numero(item.get("budget"))),
        fecha_fin: texto(item.get("fecha_fin"))
            .or_else(|| texto(item.get("endDate")))
            .or_else(|| texto_en(item, &["tenderPeriod", "endDate"])),
        cpc_codes,
    })
}

fn parsear_pagina(cuerpo: &str, pagina_fallback: u32) -> Result<ProcesoPagina, ErrorSercop> {
    let raiz: Value =
        serde_json::from_str(cuerpo).map_err(|e| ErrorSercop::Parse(e.to_string()))?;
    let items: &Vec<Value> = match raiz.get("data").and_then(|v| v.as_array()) {
        Some(arr) => arr,
        None => match raiz.as_array() {
            Some(arr) => arr,
            None => match raiz.get("results").and_then(|v| v.as_array()) {
                Some(arr) => arr,
                None => {
                    return Err(ErrorSercop::Parse(
                        "la respuesta de búsqueda no trae la lista 'data'".to_string(),
                    ));
                }
            },
        },
    };
    let pagina = raiz
        .get("page")
        .and_then(|v| v.as_u64())
        .map(|n| n as u32)
        .unwrap_or(pagina_fallback);
    Ok(ProcesoPagina {
        procesos: items.iter().filter_map(resumen_desde).collect(),
        pagina,
    })
}

/// Ubica el objeto release: `releases[0]`, o `records[0].compiledRelease`,
/// o `compiledRelease` raíz, o la raíz misma si ya parece una release.
fn encontrar_release<'a>(raiz: &'a Value) -> Option<&'a Value> {
    if let Some(r) = raiz
        .get("releases")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
    {
        return Some(r);
    }
    if let Some(primero) = raiz
        .get("records")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
    {
        if let Some(c) = primero.get("compiledRelease") {
            return Some(c);
        }
        if let Some(r) = primero
            .get("releases")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
        {
            return Some(r);
        }
        return Some(primero);
    }
    if let Some(c) = raiz.get("compiledRelease") {
        return Some(c);
    }
    if raiz.get("tender").is_some() || raiz.get("ocid").is_some() {
        return Some(raiz);
    }
    None
}

fn item_desde(item: &Value) -> ItemProceso {
    let codigo_cpc = texto_en(item, &["classification", "id"])
        .or_else(|| {
            item.get("additionalClassifications")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|c| texto_en(c, &["id"]))
        })
        .or_else(|| texto(item.get("codigo_cpc")));
    let precio_unitario = numero_en(item, &["unit", "value", "amount"])
        .or_else(|| numero_en(item, &["value", "amount"]))
        .or_else(|| {
            item.get("valueBreakdown")
                .and_then(|v| v.as_array())
                .and_then(|arr| {
                    arr.iter().find(|e| {
                        texto(e.get("description"))
                            .map(|d| d.to_lowercase().contains("precio unitario"))
                            .unwrap_or(false)
                    })
                })
                .and_then(|e| numero_en(e, &["value", "amount"]))
        })
        .or_else(|| numero(item.get("precio_unitario")));
    ItemProceso {
        codigo_cpc,
        descripcion: texto(item.get("description")).or_else(|| texto(item.get("descripcion"))),
        cantidad: numero(item.get("quantity")).or_else(|| numero(item.get("cantidad"))),
        precio_unitario,
    }
}

fn items_desde(release: &Value) -> Vec<ItemProceso> {
    let mut items = Vec::new();
    if let Some(awards) = release.get("awards").and_then(|v| v.as_array()) {
        for award in awards {
            if let Some(its) = award.get("items").and_then(|v| v.as_array()) {
                items.extend(its.iter().map(item_desde));
            }
        }
    }
    if items.is_empty() {
        if let Some(tender) = release.get("tender") {
            if let Some(its) = tender.get("items").and_then(|v| v.as_array()) {
                items.extend(its.iter().map(item_desde));
            }
        }
    }
    items
}

fn parsear_detalle(cuerpo: &str, ocid_pedido: &str) -> Result<ProcesoDetalle, ErrorSercop> {
    let raiz: Value =
        serde_json::from_str(cuerpo).map_err(|e| ErrorSercop::Parse(e.to_string()))?;
    let release = encontrar_release(&raiz).ok_or_else(|| {
        ErrorSercop::Parse(
            "el detalle no trae releases[0] ni records[].compiledRelease".to_string(),
        )
    })?;
    let tender = release.get("tender");

    let entidad_ruc = texto_en(release, &["buyer", "id"])
        .and_then(|id| ruc_desde_id(&id))
        .or_else(|| {
            tender
                .and_then(|t| texto_en(t, &["procuringEntity", "id"]))
                .and_then(|id| ruc_desde_id(&id))
        })
        .or_else(|| {
            release
                .get("parties")
                .and_then(|v| v.as_array())
                .and_then(|parties| {
                    parties.iter().find(|p| {
                        p.get("roles")
                            .and_then(|v| v.as_array())
                            .map(|roles| {
                                roles
                                    .iter()
                                    .any(|r| texto(Some(r)).as_deref() == Some("buyer"))
                            })
                            .unwrap_or(false)
                    })
                })
                .and_then(|p| texto_en(p, &["identifier", "id"]))
                .and_then(|id| ruc_desde_id(&id))
        });

    let monto_usd = tender
        .and_then(|t| numero_en(t, &["value", "amount"]))
        .or_else(|| {
            release
                .get("awards")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|aw| numero_en(aw, &["value", "amount"]))
        })
        .or_else(|| numero_en(release, &["value", "amount"]));

    Ok(ProcesoDetalle {
        ocid: texto(release.get("ocid")).unwrap_or_else(|| ocid_pedido.to_string()),
        titulo: tender
            .and_then(|t| texto_en(t, &["title"]))
            .or_else(|| texto(release.get("title"))),
        entidad: tender
            .and_then(|t| texto_en(t, &["procuringEntity", "name"]))
            .or_else(|| texto_en(release, &["buyer", "name"])),
        entidad_ruc,
        metodo: tender.and_then(|t| texto_en(t, &["procurementMethod"])),
        estado: tender
            .and_then(|t| texto_en(t, &["status"]))
            .or_else(|| texto(release.get("status"))),
        monto_usd,
        fecha_fin: tender
            .and_then(|t| texto_en(t, &["tenderPeriod", "endDate"]))
            .or_else(|| tender.and_then(|t| texto_en(t, &["enquiryPeriod", "endDate"]))),
        items: items_desde(release),
    })
}

// ---------------------------------------------------------------------------
// Tests (wiremock contra las fixtures capturadas)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const SEARCH_FIXTURE: &str = include_str!("../tests/fixtures/search_sample.json");
    const RECORD_FIXTURE: &str = include_str!("../tests/fixtures/record_sample.json");
    const OCID: &str = "ocds-5wno2w-CE-20260002969199-2455";

    fn params_base() -> SearchParams {
        SearchParams {
            year: 2026,
            page: Some(1),
            search: None,
            buyer: None,
            supplier: None,
        }
    }

    fn tienda_temp() -> (tempfile::TempDir, Arc<Mutex<Store>>) {
        let dir = tempfile::tempdir().unwrap();
        let ruta: PathBuf = dir.path().join("test.db");
        let store = Store::open_en(&ruta).unwrap();
        (dir, Arc::new(Mutex::new(store)))
    }

    fn cliente(
        server: &MockServer,
        cache: Arc<Mutex<Store>>,
        ttl: Duration,
        delays: Vec<Duration>,
        max_bytes: usize,
    ) -> SercopClient {
        SercopClient::en_test(server.uri(), cache, ttl, delays, max_bytes)
    }

    fn delays_cortos() -> Vec<Duration> {
        vec![Duration::from_millis(1), Duration::from_millis(1)]
    }

    async fn hits(server: &MockServer) -> usize {
        server
            .received_requests()
            .await
            .expect("wiremock debe registrar peticiones")
            .len()
    }

    async fn montar_ok(server: &MockServer, ruta: &str, cuerpo: &'static str) {
        Mock::given(method("GET"))
            .and(path(ruta))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(cuerpo.to_string(), "application/json"),
            )
            .mount(server)
            .await;
    }

    // --- helpers puros -----------------------------------------------------

    #[test]
    fn clave_busqueda_normaliza_opciones() {
        let p = SearchParams {
            year: 2026,
            page: None,
            search: Some("  sunitinib ".to_string()),
            buyer: None,
            supplier: Some("   ".to_string()),
        };
        assert_eq!(clave_busqueda(&p), "search:2026:1:sunitinib::");
        assert_eq!(clave_busqueda(&params_base()), "search:2026:1:::");
        assert_eq!(clave_record(OCID), format!("record:{OCID}"));
    }

    #[test]
    fn es_fresca_segun_ttl() {
        let ahora = DateTime::parse_from_rfc3339("2026-12-15T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        // Hace 10 s: fresca con TTL 300 s, obsoleta con TTL 5 s y con TTL 0.
        let guardada = "2026-12-15T11:59:50Z";
        assert!(es_fresca(guardada, Duration::from_secs(300), ahora));
        assert!(!es_fresca(guardada, Duration::from_secs(5), ahora));
        assert!(!es_fresca(guardada, Duration::ZERO, ahora));
        // Marca ilegible ⇒ obsoleta.
        assert!(!es_fresca("no-es-fecha", Duration::from_secs(300), ahora));
    }

    // --- (a) búsqueda exitosa ---------------------------------------------

    #[tokio::test]
    async fn search_ok_parsea_fixture_y_mapea_a_cpc() {
        let server = MockServer::start().await;
        montar_ok(&server, "/search_ocds", SEARCH_FIXTURE).await;
        let (_dir, cache) = tienda_temp();
        let cliente = cliente(
            &server,
            cache,
            Duration::from_secs(300),
            delays_cortos(),
            MAX_BYTES_PROD,
        );

        let out = cliente.search(&params_base()).await.unwrap();
        assert!(!out.desde_cache);
        assert!(!out.obsoleto);
        assert_eq!(out.pagina.pagina, 1);
        assert_eq!(out.pagina.procesos.len(), 2);

        let p = &out.pagina.procesos[0];
        assert_eq!(p.ocid, OCID);
        assert_eq!(
            p.titulo.as_deref(),
            Some("Orden de compra CE-20260002969199")
        );
        assert_eq!(
            p.entidad.as_deref(),
            Some("MINISTERIO DE SALUD PUBLICA MATRIZ")
        );
        assert_eq!(p.metodo.as_deref(), Some("direct"));
        assert_eq!(p.estado, None);
        assert_eq!(p.fecha_fin, None);
        assert_eq!(p.monto_usd, Some(103723.2));
        assert!(p.cpc_codes.is_empty());

        let cpc = p.a_proceso_cpc();
        assert_eq!(cpc.ocid, OCID);
        assert_eq!(cpc.metodo, "direct");
        // Método desconocido (None) ⇒ "" y NO se trata como Ínfima/Direct.
        let sin_metodo = ProcesoResumen {
            ocid: "ocid-x".to_string(),
            titulo: None,
            entidad: None,
            metodo: None,
            estado: None,
            monto_usd: None,
            fecha_fin: None,
            cpc_codes: vec![],
        };
        let cpc2 = sin_metodo.a_proceso_cpc();
        assert_eq!(cpc2.metodo, "");
        assert!(!cpc2.metodo_es_directo_infima());
        assert_eq!(hits(&server).await, 1);
    }

    // --- (b) reintentos ante 429 -------------------------------------------

    #[tokio::test]
    async fn search_reintenta_429_y_luego_ok() {
        let server = MockServer::start().await;
        // wiremock casa el primer mock montado que coincide: el 429
        // (limitado a 2 usos) se monta primero y el 200 detrás.
        Mock::given(method("GET"))
            .and(path("/search_ocds"))
            .respond_with(ResponseTemplate::new(429))
            .up_to_n_times(2)
            .mount(&server)
            .await;
        montar_ok(&server, "/search_ocds", SEARCH_FIXTURE).await;
        let (_dir, cache) = tienda_temp();
        let cliente = cliente(
            &server,
            cache,
            Duration::from_secs(300),
            delays_cortos(),
            MAX_BYTES_PROD,
        );

        let out = cliente.search(&params_base()).await.unwrap();
        assert_eq!(out.pagina.procesos.len(), 2);
        assert_eq!(hits(&server).await, 3);
    }

    // --- (c) 429 siempre, sin caché ----------------------------------------

    #[tokio::test]
    async fn search_429_siempre_sin_cache_es_rate_limited() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/search_ocds"))
            .respond_with(ResponseTemplate::new(429))
            .mount(&server)
            .await;
        let (_dir, cache) = tienda_temp();
        let cliente = cliente(
            &server,
            cache,
            Duration::from_secs(300),
            delays_cortos(),
            MAX_BYTES_PROD,
        );

        let err = cliente.search(&params_base()).await.unwrap_err();
        assert!(matches!(err, ErrorSercop::RateLimited), "fue: {err:?}");
        assert_eq!(hits(&server).await, 3); // intentos = delays + 1
    }

    // --- (d) caché ----------------------------------------------------------

    #[tokio::test]
    async fn search_cache_fresca_no_vuelve_al_servidor() {
        let server = MockServer::start().await;
        montar_ok(&server, "/search_ocds", SEARCH_FIXTURE).await;
        let (_dir, cache) = tienda_temp();
        let cliente = cliente(
            &server,
            cache.clone(),
            Duration::from_secs(300),
            delays_cortos(),
            MAX_BYTES_PROD,
        );

        let primera = cliente.search(&params_base()).await.unwrap();
        assert!(!primera.desde_cache);
        let segunda = cliente.search(&params_base()).await.unwrap();
        assert!(segunda.desde_cache);
        assert!(!segunda.obsoleto);
        assert_eq!(segunda.pagina.procesos[0].ocid, OCID);
        assert_eq!(hits(&server).await, 1);
    }

    #[tokio::test]
    async fn search_cache_obsoleta_reconsulta() {
        let server = MockServer::start().await;
        montar_ok(&server, "/search_ocds", SEARCH_FIXTURE).await;
        let (_dir, cache) = tienda_temp();
        // TTL 0 ⇒ siempre obsoleta.
        let cliente = cliente(
            &server,
            cache,
            Duration::ZERO,
            delays_cortos(),
            MAX_BYTES_PROD,
        );

        cliente.search(&params_base()).await.unwrap();
        let segunda = cliente.search(&params_base()).await.unwrap();
        assert!(!segunda.desde_cache);
        assert!(!segunda.obsoleto);
        assert_eq!(hits(&server).await, 2);
    }

    #[tokio::test]
    async fn search_cache_obsoleta_se_devuelve_si_falla_tras_reintentos() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/search_ocds"))
            .respond_with(ResponseTemplate::new(429))
            .mount(&server)
            .await;
        let (_dir, cache) = tienda_temp();
        // Semilla obsoleta servida por TTL 0.
        cache
            .lock()
            .unwrap()
            .cache_put(&clave_busqueda(&params_base()), SEARCH_FIXTURE)
            .unwrap();
        let cliente = cliente(
            &server,
            cache,
            Duration::ZERO,
            delays_cortos(),
            MAX_BYTES_PROD,
        );

        let out = cliente.search(&params_base()).await.unwrap();
        assert!(out.desde_cache);
        assert!(out.obsoleto);
        assert_eq!(out.pagina.procesos.len(), 2);
        assert_eq!(hits(&server).await, 3);
    }

    // --- (e) detalle ---------------------------------------------------------

    #[tokio::test]
    async fn record_ok_parsea_detalle_e_items() {
        let server = MockServer::start().await;
        montar_ok(&server, "/record", RECORD_FIXTURE).await;
        let (_dir, cache) = tienda_temp();
        let cliente = cliente(
            &server,
            cache,
            Duration::from_secs(300),
            delays_cortos(),
            MAX_BYTES_PROD,
        );

        let d = cliente.record(OCID).await.unwrap();
        assert_eq!(d.ocid, OCID);
        assert_eq!(
            d.titulo.as_deref(),
            Some("Orden de compra CE-20260002969199")
        );
        assert_eq!(
            d.entidad.as_deref(),
            Some("MINISTERIO DE SALUD PUBLICA MATRIZ")
        );
        assert_eq!(d.entidad_ruc.as_deref(), Some("1760001120001"));
        assert_eq!(d.metodo.as_deref(), Some("direct"));
        assert_eq!(d.estado.as_deref(), Some("complete"));
        assert_eq!(d.monto_usd, Some(103723.2));
        assert_eq!(d.fecha_fin, None);
        assert_eq!(d.items.len(), 1);
        let it = &d.items[0];
        assert_eq!(it.codigo_cpc.as_deref(), Some("3525011366"));
        assert_eq!(it.descripcion.as_deref(), Some("Sunitinib"));
        assert_eq!(it.cantidad, Some(1120.0));
        assert_eq!(it.precio_unitario, Some(92.61));
        assert_eq!(hits(&server).await, 1);
    }

    #[tokio::test]
    async fn record_cache_obsoleta_se_devuelve_si_falla_tras_reintentos() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/record"))
            .respond_with(ResponseTemplate::new(429))
            .mount(&server)
            .await;
        let (_dir, cache) = tienda_temp();
        cache
            .lock()
            .unwrap()
            .cache_put(&clave_record(OCID), RECORD_FIXTURE)
            .unwrap();
        let cliente = cliente(
            &server,
            cache,
            Duration::ZERO,
            delays_cortos(),
            MAX_BYTES_PROD,
        );

        let d = cliente.record(OCID).await.unwrap();
        assert_eq!(d.ocid, OCID);
        assert_eq!(d.items.len(), 1);
        assert_eq!(hits(&server).await, 3);
    }

    // --- (f) 404 sin reintento ----------------------------------------------

    #[tokio::test]
    async fn record_404_no_reintenta() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/record"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        let (_dir, cache) = tienda_temp();
        let cliente = cliente(
            &server,
            cache,
            Duration::from_secs(300),
            delays_cortos(),
            MAX_BYTES_PROD,
        );

        let err = cliente.record(OCID).await.unwrap_err();
        assert!(matches!(err, ErrorSercop::HttpStatus(404)), "fue: {err:?}");
        assert_eq!(hits(&server).await, 1);
    }

    // --- (g) cuerpo excedido -------------------------------------------------

    #[tokio::test]
    async fn search_cuerpo_excesivo_too_large_y_no_cachea() {
        let server = MockServer::start().await;
        montar_ok(&server, "/search_ocds", SEARCH_FIXTURE).await;
        let (_dir, cache) = tienda_temp();
        let cliente = cliente(
            &server,
            cache.clone(),
            Duration::from_secs(300),
            delays_cortos(),
            10,
        );

        let err = cliente.search(&params_base()).await.unwrap_err();
        assert!(matches!(err, ErrorSercop::TooLarge), "fue: {err:?}");
        let guardada = cache
            .lock()
            .unwrap()
            .cache_get(&clave_busqueda(&params_base()))
            .unwrap();
        assert!(guardada.is_none());
    }
}
