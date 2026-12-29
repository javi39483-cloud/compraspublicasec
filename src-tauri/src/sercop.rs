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
//!   tolera esas claves si algún día aparecen). El payload trae `total`
//!   y `pages`, expuestos en `ProcesoPagina.total/paginas` cuando vienen.
//!   Los ítems además traen `suppliers`/`date`/`region`/`locality`,
//!   expuestos como `proveedor`/`fecha`/`provincia`/`canton`.
//! - `GET /record`: claves de nivel superior `uri`, `license`, `version`,
//!   `releases`, `publisher`, `publishedDate` (la fixture reducida omite
//!   `extensions` y `publicationPolicy`). No hay `compiledRelease`: el
//!   parser lee `releases[0]` (con tolerancia a `records[].compiledRelease`
//!   o `compiledRelease` si la forma cambiara). De la release lee `ocid`,
//!   `buyer.{id,name}`, `tender.title`, `tender.value.amount`,
//!   `tender.status`, `tender.procurementMethod`,
//!   `tender.procuringEntity.name`, `tender.tenderPeriod.endDate` y
//!   `tender.enquiryPeriod.endDate` (estos dos últimos ausentes en la
//!   muestra ⇒ `fecha_fin = None`; hoy `fecha_ofertas_hasta`/
//!   `fecha_preguntas_hasta` guardan cada fecha por separado y
//!   `fecha_fin` conserva el respaldo histórico). El cronograma suma
//!   `enquiryPeriod.maxExtentDate` (`fecha_respuestas_hasta`),
//!   `awardPeriod.endDate` (`fecha_adjudicacion_estimada`) y
//!   `auctions.period.{startDate,endDate}` (`subasta_inicio`/`fin`;
//!   `auctions` como objeto o array tolerantes). El detalle extendido
//!   (publicación, categoría, oferentes, adjudicación, dirección de la
//!   entidad, participantes y contratos) sale de `date`,
//!   `tender.{mainProcurementCategory,numberOfTenderers}`, `awards[]`,
//!   `parties[]` y `contracts[]`; `planning.budget` de la captura viva
//!   no trae monto ⇒ `presupuesto_referencial = None`. Los ítems salen
//!   de `tender.items[]` si el tender los trae (precios referenciales) y,
//!   si no, de `awards[].items[]`: `description`, `quantity`, CPC desde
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
pub(crate) const BASE_OFICIAL: &str = "https://datosabiertos.compraspublicas.gob.ec/PLATAFORMA/api";

/// Tamaño máximo de respuesta aceptado en producción (bytes).
pub(crate) const MAX_BYTES_PROD: usize = 5_000_000;

const TTL_PROD: Duration = Duration::from_secs(300);
const TIMEOUT_HTTP: Duration = Duration::from_secs(45);
const USER_AGENT: &str = "COMPRASPUBLICASEC/0.1";

// ---------------------------------------------------------------------------
// Tipos de dominio
// ---------------------------------------------------------------------------

/// Parámetros de búsqueda contra `search_ocds`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchParams {
    pub year: u32,
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub search: Option<String>,
    #[serde(default)]
    pub buyer: Option<String>,
    #[serde(default)]
    pub supplier: Option<String>,
    #[serde(default)]
    pub tipo: Option<String>,
    #[serde(default)]
    pub metodo: Option<String>,
}

/// Resumen de un proceso tal como lo devuelve la búsqueda.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcesoResumen {
    pub ocid: String,
    pub titulo: Option<String>,
    pub entidad: Option<String>,
    pub metodo: Option<String>,
    /// Tipo oficial en español (`internal_type`, p. ej.
    /// "Subasta Inversa Electrónica"). `metodo` conserva el código OCP crudo.
    pub tipo_proceso: Option<String>,
    pub estado: Option<String>,
    pub monto_usd: Option<f64>,
    pub fecha_fin: Option<String>,
    pub cpc_codes: Vec<String>,
    /// Proveedor adjudicatario (`suppliers`), si la búsqueda lo trae.
    pub proveedor: Option<String>,
    /// Fecha del proceso (`date`, ISO), si la búsqueda la trae.
    pub fecha: Option<String>,
    /// Provincia (`region`), si la búsqueda la trae.
    pub provincia: Option<String>,
    /// Cantón (`locality`), si la búsqueda la trae.
    pub canton: Option<String>,
    /// Textos de producto de la fila de búsqueda: descripciones de
    /// `items[]` si los trae (hasta 5), o el campo `description` del
    /// resultado (el resumen «…productos: X» que indexa el servidor).
    /// Solo exhibición/filtro cliente: el detalle manda.
    #[serde(default)]
    pub productos: Vec<String>,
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
    /// `items[].id` OCDS si lo trae (clave de cruce pliego↔contrato).
    /// `#[serde(default)]`: los JSON cacheados antes de este campo siguen
    /// deserializando.
    #[serde(default)]
    pub id: Option<String>,
    pub codigo_cpc: Option<String>,
    pub descripcion: Option<String>,
    pub cantidad: Option<f64>,
    /// Unidad de medida OCDS (`unit.name`), si el ítem la trae.
    #[serde(default)]
    pub unidad: Option<String>,
    pub precio_unitario: Option<f64>,
}

/// Participante de un proceso (`parties[]` con rol tenderer/supplier).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParticipanteProceso {
    pub nombre: String,
    /// RUC derivado del id (`identifier.id` o `id`) con la heurística de
    /// [`ruc_desde_id`]; `None` si no se puede derivar.
    pub ruc: Option<String>,
    /// Roles OCDS crudos de la parte (p. ej. `["tenderer", "supplier"]`).
    pub roles: Vec<String>,
    pub provincia: Option<String>,
    pub canton: Option<String>,
}

/// Factura de un contrato (`contracts[].invoices[]` OCDS).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FacturaProceso {
    pub id: Option<String>,
    pub monto: Option<f64>,
    pub fecha: Option<String>,
    /// Estado OCDS crudo (`status`); la UI lo muestra tal cual.
    pub estado: Option<String>,
}

/// Contrato de un proceso (`contracts[]` OCDS).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContratoProceso {
    pub id: Option<String>,
    pub monto: Option<f64>,
    /// Estado OCDS crudo (`status`: active/terminated/...); la UI traduce.
    pub estado: Option<String>,
    pub fecha_firma: Option<String>,
    pub inicio: Option<String>,
    pub fin: Option<String>,
    pub duracion_dias: Option<i64>,
    /// Ítems del contrato (`contracts[].items[]`), si los trae.
    /// `#[serde(default)]` por JSON cacheados previos a este campo.
    #[serde(default)]
    pub items: Vec<ItemProceso>,
    /// Facturas del contrato (`contracts[].invoices[]`).
    #[serde(default)]
    pub facturas: Vec<FacturaProceso>,
}

/// Detalle completo de un proceso (`record`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcesoDetalle {
    pub ocid: String,
    /// Código del proceso (`tender.id`, p. ej. `CE-20260002969199-2455`).
    /// El payload NO trae URL por proceso: el `uri` raíz es el portal
    /// genérico de datos abiertos.
    pub codigo_proceso: Option<String>,
    pub titulo: Option<String>,
    pub entidad: Option<String>,
    pub entidad_ruc: Option<String>,
    pub metodo: Option<String>,
    /// `tender.procurementMethodDetails` (texto libre oficial si existe).
    pub tipo_proceso: Option<String>,
    pub estado: Option<String>,
    pub monto_usd: Option<f64>,
    /// Cierre para la cuenta regresiva: `tenderPeriod.endDate` con respaldo
    /// en `enquiryPeriod.endDate` (compat histórica; ver también
    /// `fecha_ofertas_hasta`/`fecha_preguntas_hasta`).
    pub fecha_fin: Option<String>,
    /// Fecha de publicación de la release (`date`).
    #[serde(default)]
    pub fecha_publicacion: Option<String>,
    /// Hasta cuándo se reciben preguntas (`tender.enquiryPeriod.endDate`).
    #[serde(default)]
    pub fecha_preguntas_hasta: Option<String>,
    /// Hasta cuándo se reciben ofertas (`tender.tenderPeriod.endDate`).
    #[serde(default)]
    pub fecha_ofertas_hasta: Option<String>,
    /// Hasta cuándo se responden preguntas (`enquiryPeriod.maxExtentDate`).
    #[serde(default)]
    pub fecha_respuestas_hasta: Option<String>,
    /// Adjudicación estimada (`tender.awardPeriod.endDate`).
    #[serde(default)]
    pub fecha_adjudicacion_estimada: Option<String>,
    /// Inicio de la puja/subasta (`auctions.period.startDate`; objeto o
    /// primer elemento con periodo si viene como array).
    #[serde(default)]
    pub subasta_inicio: Option<String>,
    /// Fin de la puja/subasta (`auctions.period.endDate`).
    #[serde(default)]
    pub subasta_fin: Option<String>,
    /// Categoría principal OCDS cruda (`tender.mainProcurementCategory`:
    /// goods/works/services); la UI traduce.
    #[serde(default)]
    pub categoria_principal: Option<String>,
    /// Número de oferentes (`tender.numberOfTenderers`).
    #[serde(default)]
    pub numero_oferentes: Option<u64>,
    /// Proveedor(es) adjudicado(s): `awards[].suppliers[].name` sin
    /// duplicados (orden de primera aparición), unidos con `", "`.
    #[serde(default)]
    pub proveedor_adjudicado: Option<String>,
    /// RUC del primer proveedor adjudicado (heurística [`ruc_desde_id`]
    /// sobre el `id` del supplier).
    #[serde(default)]
    pub proveedor_ruc: Option<String>,
    /// Suma de los montos de adjudicaciones que traen monto
    /// (`awards[].value.amount`); `None` si ninguna adjudicación lo trae.
    #[serde(default)]
    pub monto_adjudicado: Option<f64>,
    /// Primera fecha de adjudicación presente (`awards[].date`).
    #[serde(default)]
    pub fecha_adjudicacion: Option<String>,
    /// Presupuesto referencial desde `planning` (rutas `*.amount.amount`
    /// habituales de OCDS); en la captura viva SIE `planning.budget` solo
    /// trae `id`, así que suele quedar `None`.
    #[serde(default)]
    pub presupuesto_referencial: Option<f64>,
    /// Dirección de la entidad contratante (`parties[]` buyer/
    /// procuringEntity → `address.streetAddress`, con respaldo en
    /// `tender.procuringEntity.address` si viniera).
    #[serde(default)]
    pub direccion_entidad: Option<String>,
    /// Provincia de la entidad (`address.region` de la misma parte).
    #[serde(default)]
    pub provincia_entidad: Option<String>,
    /// Cantón de la entidad (`address.locality` de la misma parte).
    #[serde(default)]
    pub canton_entidad: Option<String>,
    /// Oferentes y proveedores (`parties[]` con rol tenderer/supplier).
    #[serde(default)]
    pub participantes: Vec<ParticipanteProceso>,
    /// Contratos del proceso (`contracts[]`).
    #[serde(default)]
    pub contratos: Vec<ContratoProceso>,
    pub items: Vec<ItemProceso>,
    /// Ítems adjudicados (`awards[].items[]`) SIEMPRE que existan (vacío
    /// si no hay adjudicaciones), aunque `items` prefiera los del tender:
    /// es el lado «comprado» de la comparación de precios.
    /// `#[serde(default)]` por JSON cacheados previos a este campo.
    #[serde(default)]
    pub items_adjudicados: Vec<ItemProceso>,
    pub documentos: Vec<DocumentoProceso>,
}

/// Documento de un proceso (`documents[]` OCDS, si el record lo trae).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentoProceso {
    pub titulo: String,
    pub url: String,
    pub formato: Option<String>,
    pub fecha: Option<String>,
}

/// Una página de resultados de búsqueda.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProcesoPagina {
    pub procesos: Vec<ProcesoResumen>,
    pub pagina: u32,
    /// Total oficial de resultados (`total` del payload), si viene.
    pub total: Option<u64>,
    /// Total oficial de páginas (`pages` del payload), si viene.
    pub paginas: Option<u32>,
}

/// Resultado de una búsqueda, con procedencia del dato.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchOutcome {
    pub pagina: ProcesoPagina,
    pub desde_cache: bool,
    pub obsoleto: bool,
    /// Marca RFC3339 de la entrada de caché cuando el dato viene de ella
    /// (`desde_cache`); `None` si viene fresco de la red. Permite mostrar
    /// «actualizado <hora>» en la UI.
    pub guardada_en: Option<String>,
}

/// Resultado de un detalle, con procedencia del dato (espejo de
/// [`SearchOutcome`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecordOutcome {
    pub detalle: ProcesoDetalle,
    pub desde_cache: bool,
    pub obsoleto: bool,
    /// Marca RFC3339 de la entrada de caché cuando el dato viene de ella;
    /// `None` si viene fresco de la red.
    pub guardada_en: Option<String>,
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
    /// No se pudo construir el cliente HTTP (fallo de inicialización).
    Cliente(String),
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
            ErrorSercop::Cliente(detalle) => {
                write!(f, "No se pudo iniciar el cliente de red: {detalle}")
            }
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
///
/// Inyectiva: cada campo de texto va con prefijo de longitud en bytes
/// (`{len}:{valor}`), así valores que contienen `:` no pueden colisionar
/// entre campos distintos. Año y página son numéricos (sin `:` posible).
/// Es un esquema interno de caché, sin compatibilidad que preservar.
pub(crate) fn clave_busqueda(p: &SearchParams) -> String {
    fn segmento(valor: &str) -> String {
        format!("{}:{}", valor.len(), valor)
    }
    format!(
        "search:{}:{}:{}:{}:{}:{}:{}",
        p.year,
        p.page.unwrap_or(1),
        segmento(&texto_o_vacio(&p.search)),
        segmento(&texto_o_vacio(&p.buyer)),
        segmento(&texto_o_vacio(&p.supplier)),
        segmento(&texto_o_vacio(&p.tipo)),
        segmento(&texto_o_vacio(&p.metodo)),
    )
}

/// Quita las tildes (áéíóúü→aeiouu, ñ→n; mayúsculas igual) carácter a
/// carácter. Sin dependencia nueva: los índices del SERCOP son sensibles
/// a tildes (verificado en vivo: «VEHICULOS» y «VEHÍCULOS» dan totales
/// distintos), así que la búsqueda se fusiona por variantes.
pub(crate) fn sin_tildes(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            'Á' => 'A',
            'É' => 'E',
            'Í' => 'I',
            'Ó' => 'O',
            'Ú' | 'Ü' => 'U',
            'ñ' => 'n',
            'Ñ' => 'N',
            otro => otro,
        })
        .collect()
}

/// Diccionario término sin tilde (minúsculas) → término acentuado
/// (minúsculas) para palabras frecuentes de contratación pública
/// española. Solo palabras que genuinamente llevan tilde.
const DICCIONARIO_TILDES: &[(&str, &str)] = &[
    ("vehiculos", "vehículos"),
    ("vehiculo", "vehículo"),
    ("construccion", "construcción"),
    ("adquisicion", "adquisición"),
    ("contratacion", "contratación"),
    ("consultoria", "consultoría"),
    ("auditoria", "auditoría"),
    ("instalacion", "instalación"),
    ("publico", "público"),
    ("publica", "pública"),
    ("publicos", "públicos"),
    ("publicas", "públicas"),
    ("medico", "médico"),
    ("medica", "médica"),
    ("electrico", "eléctrico"),
    ("electrica", "eléctrica"),
    ("electronico", "electrónico"),
    ("electronica", "electrónica"),
    ("tecnica", "técnica"),
    ("tecnico", "técnico"),
    ("tecnicas", "técnicas"),
    ("tecnicos", "técnicos"),
    ("educacion", "educación"),
    ("informacion", "información"),
    ("comunicacion", "comunicación"),
    ("investigacion", "investigación"),
    ("administracion", "administración"),
    ("reparacion", "reparación"),
    ("renovacion", "renovación"),
    ("ampliacion", "ampliación"),
    ("perforacion", "perforación"),
    ("excavacion", "excavación"),
    ("demolicion", "demolición"),
    ("senalizacion", "señalización"),
    ("pavimentacion", "pavimentación"),
    ("numero", "número"),
    ("codigo", "código"),
    ("articulo", "artículo"),
    ("credito", "crédito"),
    ("area", "área"),
    ("dia", "día"),
    ("dias", "días"),
    ("pais", "país"),
    ("camara", "cámara"),
    ("helicoptero", "helicóptero"),
    ("avion", "avión"),
    ("diseno", "diseño"),
    ("campana", "campaña"),
    ("logistica", "logística"),
    ("quimico", "químico"),
    ("biologico", "biológico"),
    ("farmaceutico", "farmacéutico"),
    ("higienico", "higiénico"),
    ("termico", "térmico"),
    ("mecanico", "mecánico"),
    ("plastico", "plástico"),
    ("domestico", "doméstico"),
    ("telefonico", "telefónico"),
    ("optico", "óptico"),
    ("geografico", "geográfico"),
    ("historico", "histórico"),
    ("juridico", "jurídico"),
    ("atmosferico", "atmosférico"),
    ("sismico", "sísmico"),
    ("volcanico", "volcánico"),
    ("maritimo", "marítimo"),
    ("aeronautico", "aeronáutico"),
    ("agricola", "agrícola"),
    ("energetico", "energético"),
    ("eolico", "eólico"),
    ("hidraulico", "hidráulico"),
    ("neumatico", "neumático"),
    ("ergonomico", "ergonómico"),
    ("sintetico", "sintético"),
    ("analgesico", "analgésico"),
    ("antibiotico", "antibiótico"),
    ("antiseptico", "antiséptico"),
    ("diagnostico", "diagnóstico"),
    ("pronostico", "pronóstico"),
];

/// Agrega las tildes del diccionario token a token (separación por
/// espacios; los tokens no reconocidos quedan intactos). Preserva el
/// patrón de caso del token: TODO MAYÚSCULAS → acentuado en mayúsculas;
/// Inicial Mayúscula → acentuado capitalizado; resto en minúsculas.
pub(crate) fn con_tildes_diccionario(termino: &str) -> String {
    termino
        .split_whitespace()
        .map(|token| {
            let clave = sin_tildes(token).to_lowercase();
            let Some(acentuado) = DICCIONARIO_TILDES
                .iter()
                .find(|(k, _)| *k == clave)
                .map(|(_, v)| *v)
            else {
                return token.to_string();
            };
            let es_mayusculas = token.chars().any(|c| c.is_alphabetic())
                && token
                    .chars()
                    .filter(|c| c.is_alphabetic())
                    .all(|c| c.is_uppercase());
            if es_mayusculas {
                acentuado.to_uppercase()
            } else if token.chars().next().is_some_and(|c| c.is_uppercase()) {
                let mut chars = acentuado.chars();
                match chars.next() {
                    Some(primero) => primero.to_uppercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                }
            } else {
                acentuado.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Variantes de búsqueda de un término (recortado): [original, con
/// tildes del diccionario, sin tildes], deduplicadas conservando ese
/// orden. Cada variante solo entra si difiere de la original (y la
/// tercera, además, de la segunda). Término vacío ⇒ lista vacía (el
/// llamador trata vacío como «una sola búsqueda sin término»).
pub(crate) fn variantes_busqueda(termino: &str) -> Vec<String> {
    let original = termino.trim();
    if original.is_empty() {
        return Vec::new();
    }
    let mut variantes = vec![original.to_string()];
    let con_tildes = con_tildes_diccionario(original);
    if con_tildes != original {
        variantes.push(con_tildes);
    }
    let sin = sin_tildes(original);
    if sin != original && !variantes.contains(&sin) {
        variantes.push(sin);
    }
    variantes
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

/// ¿Se permite seguir un redirect hacia `url`? Solo mismo host que la base
/// configurada, con menos de 3 saltos previos y, si `solo_https`, sin
/// bajar a http.
pub(crate) fn redirect_permitido(
    url: &reqwest::Url,
    host_permitido: &str,
    solo_https: bool,
    saltos: usize,
) -> bool {
    saltos < 3 && url.host_str() == Some(host_permitido) && (!solo_https || url.scheme() == "https")
}

fn cliente_http(host_permitido: &str, solo_https: bool) -> Result<reqwest::Client, ErrorSercop> {
    let host = host_permitido.to_string();
    reqwest::Client::builder()
        .timeout(TIMEOUT_HTTP)
        .user_agent(USER_AGENT)
        .https_only(solo_https)
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if redirect_permitido(attempt.url(), &host, solo_https, attempt.previous().len()) {
                attempt.follow()
            } else {
                attempt.error("redirect no permitido")
            }
        }))
        .build()
        .map_err(|e| ErrorSercop::Cliente(e.without_url().to_string()))
}

/// Backoff de producción para escritorio interactivo: 1s, 3s y 9s (3
/// reintentos; ante un 429 persistente el usuario ve el error o la caché
/// obsoleta en ~13s en vez de minutos). La amabilidad con la API la dan el
/// tope de intentos, la caché de 5 min y los redirects acotados.
fn delays_produccion() -> Vec<Duration> {
    vec![
        Duration::from_secs(1),
        Duration::from_secs(3),
        Duration::from_secs(9),
    ]
}

impl SercopClient {
    /// Cliente de producción: base oficial, TTL 300s, backoff interactivo
    /// 1s/3s/9s, máximo 5 MB por respuesta y solo-https con redirects
    /// acotados al host oficial.
    pub fn new(cache: Arc<Mutex<Store>>) -> Result<Self, ErrorSercop> {
        Self::con_config(
            BASE_OFICIAL.to_string(),
            cache,
            TTL_PROD,
            delays_produccion(),
            MAX_BYTES_PROD,
            true,
        )
    }

    /// Constructor configurable (tests con servidor mock y delays cortos):
    /// http permitido y host derivado de `base` (el mock) para redirects.
    #[cfg(test)]
    pub(crate) fn en_test(
        base: String,
        cache: Arc<Mutex<Store>>,
        ttl: Duration,
        retry_delays: Vec<Duration>,
        max_bytes: usize,
    ) -> Result<Self, ErrorSercop> {
        Self::con_config(base, cache, ttl, retry_delays, max_bytes, false)
    }

    fn con_config(
        base: String,
        cache: Arc<Mutex<Store>>,
        ttl: Duration,
        retry_delays: Vec<Duration>,
        max_bytes: usize,
        solo_https: bool,
    ) -> Result<Self, ErrorSercop> {
        let base = base.trim_end_matches('/').to_string();
        let host_permitido = reqwest::Url::parse(&base)
            .ok()
            .and_then(|u| u.host_str().map(|h| h.to_string()))
            .unwrap_or_default();
        Ok(SercopClient {
            http: cliente_http(&host_permitido, solo_https)?,
            base,
            cache,
            ttl,
            retry_delays,
            max_bytes,
        })
    }

    /// Busca procesos fusionando variantes de tilde del término (el
    /// servidor oficial es sensible a tildes: «VEHICULOS» pierde los
    /// registros «VEHÍCULOS» y viceversa — verificado en vivo). Con una
    /// sola variante (sin término o sin diferencia) el comportamiento es
    /// exactamente el de [`SercopClient::search_una_variante`].
    ///
    /// Con varias: se pide la MISMA página por variante (secuencial,
    /// reutilizando caché/reintentos por variante), se concatenan los
    /// ítems en orden de variante deduplicando por OCID (gana la primera
    /// aparición) y NO se truncan a page-size. Si una variante falla tras
    /// reintentos y al menos otra tuvo éxito, se continúa con las
    /// exitosas; si todas fallan, se propaga el primer error. El total
    /// fusionado es APROXIMADO: suma de totales por variante menos los
    /// duplicados vistos en ESTA página (los duplicados en otras páginas
    /// no se descuentan); `paginas = ceil(total / page_size)` con el
    /// page-size derivado de la primera página exitosa (o 10 por defecto).
    pub async fn search(&self, p: &SearchParams) -> Result<SearchOutcome, ErrorSercop> {
        let termino = p.search.as_deref().unwrap_or("").trim();
        let variantes = variantes_busqueda(termino);
        if variantes.len() <= 1 {
            return self.search_una_variante(p).await;
        }
        let pagina_pedida = p.page.unwrap_or(1);
        let mut exitosos: Vec<SearchOutcome> = Vec::new();
        let mut primer_error: Option<ErrorSercop> = None;
        for variante in &variantes {
            let mut p_var = p.clone();
            p_var.search = Some(variante.clone());
            match self.search_una_variante(&p_var).await {
                Ok(outcome) => exitosos.push(outcome),
                Err(e) => {
                    if primer_error.is_none() {
                        primer_error = Some(e);
                    }
                }
            }
        }
        let Some(primero) = exitosos.first() else {
            return Err(primer_error.expect("sin éxitos debe haber error"));
        };
        let mut vistos: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut procesos: Vec<ProcesoResumen> = Vec::new();
        let mut total_max: u64 = 0;
        let mut paginas_max: Option<u32> = None;
        let mut todos_totales: Option<u64> = Some(0);
        for outcome in &exitosos {
            match outcome.pagina.total {
                Some(t) => {
                    total_max = total_max.max(t);
                    if let Some(pgs) = outcome.pagina.paginas {
                        paginas_max = Some(paginas_max.unwrap_or(0).max(pgs));
                    }
                }
                None => todos_totales = None,
            }
            for proc in &outcome.pagina.procesos {
                if vistos.insert(proc.ocid.clone()) {
                    procesos.push(proc.clone());
                }
            }
        }
        let tamano_pagina: u32 = {
            let derivado = match (primero.pagina.total, primero.pagina.paginas) {
                (Some(total), Some(paginas)) if paginas > 0 => {
                    ((total + paginas as u64 - 1) / paginas as u64) as u32
                }
                _ => primero.pagina.procesos.len() as u32,
            };
            if derivado > 0 { derivado } else { 10 }
        };
        // Las variantes son la misma consulta con distinta acentuaci?n/espacios:
        // el total real es el m?ximo (no la suma, que infla p?ginas).
        let total_fusionado = todos_totales.map(|_| total_max);
        let paginas_fusionadas =
            paginas_max.or_else(|| total_fusionado.map(|t| ((t + tamano_pagina as u64 - 1) / tamano_pagina as u64) as u32));
        let desde_cache = exitosos.iter().all(|o| o.desde_cache);
        Ok(SearchOutcome {
            pagina: ProcesoPagina {
                procesos,
                pagina: pagina_pedida,
                total: total_fusionado,
                paginas: paginas_fusionadas,
            },
            desde_cache,
            obsoleto: exitosos.iter().any(|o| o.obsoleto),
            guardada_en: if desde_cache {
                exitosos.iter().find_map(|o| o.guardada_en.clone())
            } else {
                None
            },
        })
    }

    /// Busca procesos con UN término tal cual. Sirve caché fresca sin
    /// consultar la red; ante fallo tras reintentos devuelve la caché
    /// obsoleta si existe (`desde_cache = true`, `obsoleto = true`).
    async fn search_una_variante(&self, p: &SearchParams) -> Result<SearchOutcome, ErrorSercop> {
        let clave = clave_busqueda(p);
        let pagina_pedida = p.page.unwrap_or(1);

        if let Some(entrada) = self.cache_get(&clave)? {
            if es_fresca(&entrada.guardada_en, self.ttl, Utc::now()) {
                let pagina = parsear_pagina(&entrada.respuesta_json, pagina_pedida)?;
                return Ok(SearchOutcome {
                    pagina,
                    desde_cache: true,
                    obsoleto: false,
                    guardada_en: Some(entrada.guardada_en),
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
            ("type", &p.tipo),
            ("method", &p.metodo),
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
                            guardada_en: Some(entrada.guardada_en),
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
            guardada_en: None,
        })
    }

    /// Detalle de un proceso por OCID, con procedencia del dato. Con caché
    /// obsoleta y fallo tras reintentos devuelve el detalle guardado
    /// (`desde_cache = true`, `obsoleto = true`, con su `guardada_en`).
    pub async fn record(&self, ocid: &str) -> Result<RecordOutcome, ErrorSercop> {
        let clave = clave_record(ocid);

        if let Some(entrada) = self.cache_get(&clave)? {
            if es_fresca(&entrada.guardada_en, self.ttl, Utc::now()) {
                let detalle = parsear_detalle(&entrada.respuesta_json, ocid)?;
                return Ok(RecordOutcome {
                    detalle,
                    desde_cache: true,
                    obsoleto: false,
                    guardada_en: Some(entrada.guardada_en),
                });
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
                        return Ok(RecordOutcome {
                            detalle,
                            desde_cache: true,
                            obsoleto: true,
                            guardada_en: Some(entrada.guardada_en),
                        });
                    }
                }
                return Err(e);
            }
        };

        let detalle = parsear_detalle(&cuerpo, ocid)?;
        self.cache_put(&clave, &cuerpo)?;
        Ok(RecordOutcome {
            detalle,
            desde_cache: false,
            obsoleto: false,
            guardada_en: None,
        })
    }

    /// Descarga con reintentos solo ante 429, 5xx o fallo de red/timeout.
    ///
    /// Intentos = `retry_delays.len() + 1`, durmiendo `retry_delays[i]`
    /// entre intentos. Otros 4xx y los cuerpos que superan `max_bytes` son
    /// inmediatos (sin reintento ni respaldo de caché: son autoritativos).
    /// El tamaño se acota ANTES de parsear/cachear y EN STREAMING: primero
    /// `content-length` si viene (vía rápida), y luego se acumula por
    /// chunks abortando en cuanto el total supera `max_bytes` — nunca se
    /// buffera un cuerpo sin tope. Los errores de política de redirect son
    /// inmediatos; el texto de error de red jamás incluye la URL pedida.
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
            let mut respuesta = match self.http.get(url).query(consulta).send().await {
                Ok(r) => r,
                Err(e) if e.is_redirect() => {
                    return Err(FallaDescarga::Inmediata(ErrorSercop::Network(
                        e.without_url().to_string(),
                    )));
                }
                Err(e) => {
                    ultimo = Some(ErrorSercop::Network(e.without_url().to_string()));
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
            // Lectura por chunks con tope acumulativo: se aborta apenas el
            // total supera max_bytes, sin bufferear el resto del cuerpo.
            let mut acumulado: Vec<u8> = Vec::new();
            let mut fallo_lectura = false;
            loop {
                match respuesta.chunk().await {
                    Ok(Some(chunk)) => {
                        if acumulado.len() + chunk.len() > self.max_bytes {
                            return Err(FallaDescarga::Inmediata(ErrorSercop::TooLarge));
                        }
                        acumulado.extend_from_slice(&chunk);
                    }
                    Ok(None) => break,
                    Err(e) => {
                        ultimo = Some(ErrorSercop::Network(e.without_url().to_string()));
                        fallo_lectura = true;
                        break;
                    }
                }
            }
            if fallo_lectura {
                continue;
            }
            return match String::from_utf8(acumulado) {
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

/// Número finito desde JSON (número o string numérico). Rechaza
/// resultados no finitos (`"inf"`, `"NaN"`, `"1e400"` ⇒ infinito).
fn numero(valor: Option<&Value>) -> Option<f64> {
    let crudo = match valor {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        _ => None,
    };
    crudo.filter(|n| n.is_finite())
}

/// Como [`numero`] pero además exige `>= 0.0` (montos, cantidades, precios).
fn numero_no_negativo(valor: Option<&Value>) -> Option<f64> {
    numero(valor).filter(|n| *n >= 0.0)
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

fn numero_en_no_negativo(valor: &Value, ruta: &[&str]) -> Option<f64> {
    numero_no_negativo(en(valor, ruta))
}

/// Extrae el RUC de un id tipo `EC-RUC-1760001120001` (o con sufijo
/// `-2455`): dígitos iniciales tras quitar el prefijo, mínimo 10.
///
/// Heurística: asume RUC ecuatoriano de 13 dígitos; acepta ids sin prefijo
/// (dígitos iniciales); trunca a 13 dígitos. NO valida el dígito
/// verificador del RUC.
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
        tipo_proceso: texto(item.get("internal_type"))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        estado: texto(item.get("status")).or_else(|| texto(item.get("estado"))),
        monto_usd: numero_no_negativo(item.get("amount"))
            .or_else(|| numero_no_negativo(item.get("monto_usd")))
            .or_else(|| numero_no_negativo(item.get("budget"))),
        fecha_fin: texto(item.get("fecha_fin"))
            .or_else(|| texto(item.get("endDate")))
            .or_else(|| texto_en(item, &["tenderPeriod", "endDate"])),
        cpc_codes,
        proveedor: texto_recortado(item.get("suppliers")),
        fecha: texto_recortado(item.get("date")),
        provincia: texto_recortado(item.get("region")),
        canton: texto_recortado(item.get("locality")),
        productos: {
            let mut productos: Vec<String> = Vec::new();
            if let Some(arr) = item.get("items").and_then(|v| v.as_array()) {
                for it in arr {
                    if productos.len() >= 5 {
                        break;
                    }
                    if let Some(d) = texto_recortado(it.get("description")) {
                        productos.push(d);
                    }
                }
            }
            if productos.is_empty() {
                if let Some(d) = texto_recortado(item.get("description")) {
                    productos.push(d);
                }
            }
            productos
        },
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
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(pagina_fallback);
    let total = raiz.get("total").and_then(|v| v.as_u64());
    let paginas = raiz
        .get("pages")
        .and_then(|v| v.as_u64())
        .and_then(|n| u32::try_from(n).ok());
    Ok(ProcesoPagina {
        procesos: items.iter().filter_map(resumen_desde).collect(),
        pagina,
        total,
        paginas,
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
    let cantidad = numero_no_negativo(item.get("quantity"))
        .or_else(|| numero_no_negativo(item.get("cantidad")));
    // Precio unitario: `unit.value.amount` → `unit.valueBreakdown[0].amount`
    // → `valueBreakdown` "Precio unitario" del ítem → total del ítem
    // (`value.amount`) dividido por la cantidad → campo `precio_unitario`.
    // (Antes `value.amount` se tomaba crudo como unitario: con cantidad
    // >1 inflaba el precio y rompía la comparación pliego↔contrato.)
    let precio_unitario = numero_en_no_negativo(item, &["unit", "value", "amount"])
        .or_else(|| {
            item.get("unit")
                .and_then(|u| u.get("valueBreakdown"))
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.first())
                .and_then(|e| numero_en_no_negativo(e, &["value", "amount"]))
        })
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
                .and_then(|e| numero_en_no_negativo(e, &["value", "amount"]))
        })
        .or_else(
            || match (numero_en_no_negativo(item, &["value", "amount"]), cantidad) {
                (Some(total), Some(c)) if c > 0.0 => Some(total / c),
                _ => None,
            },
        )
        .or_else(|| numero_no_negativo(item.get("precio_unitario")));
    ItemProceso {
        id: texto_recortado(item.get("id")),
        codigo_cpc,
        descripcion: texto(item.get("description")).or_else(|| texto(item.get("descripcion"))),
        cantidad,
        unidad: texto_en(item, &["unit", "name"])
            .or_else(|| texto(item.get("unidad_medida")))
            .or_else(|| texto(item.get("unidad"))),
        precio_unitario,
    }
}

/// Ítems de un dueño cualquiera con arreglo `items[]` (tender, cada
/// award o cada contrato comparten el mismo parser por ítem).
fn items_de(owner: &Value) -> Vec<ItemProceso> {
    owner
        .get("items")
        .and_then(|v| v.as_array())
        .map(|its| its.iter().map(item_desde).collect())
        .unwrap_or_default()
}

/// Ítems adjudicados: TODOS los `awards[].items[]` (vacío si no hay
/// adjudicaciones), sin importar la preferencia de `items_desde`.
fn items_adjudicados_desde(release: &Value) -> Vec<ItemProceso> {
    let mut items = Vec::new();
    if let Some(awards) = release.get("awards").and_then(|v| v.as_array()) {
        for award in awards {
            items.extend(items_de(award));
        }
    }
    items
}

fn items_desde(release: &Value) -> Vec<ItemProceso> {
    // Preferencia: los ítems del tender (precios referenciales de la
    // licitación; en la captura viva SIE el tender trae `unit.value`
    // 44944 frente al total adjudicado 42000). Solo si el tender no trae
    // ítems se cae a los ítems de las adjudicaciones (forma del catálogo
    // electrónico en la fixture).
    if let Some(tender) = release.get("tender") {
        let del_tender = items_de(tender);
        if !del_tender.is_empty() {
            return del_tender;
        }
    }
    items_adjudicados_desde(release)
}

/// Roles OCDS de una entrada de `parties[]` (strings no vacíos).
fn roles_de(parte: &Value) -> Vec<String> {
    match parte.get("roles").and_then(|v| v.as_array()) {
        Some(arr) => arr
            .iter()
            .filter_map(|r| texto_recortado(Some(r)))
            .collect(),
        None => Vec::new(),
    }
}

/// Parte de la entidad contratante en `parties[]`: la que tenga rol
/// `buyer` o `procuringEntity`. Respaldo: `tender.procuringEntity`
/// (suele traer solo id/name, pero así se rescata su `address` si viniera).
fn parte_entidad<'a>(release: &'a Value) -> Option<&'a Value> {
    if let Some(parties) = release.get("parties").and_then(|v| v.as_array()) {
        if let Some(p) = parties.iter().find(|p| {
            roles_de(p)
                .iter()
                .any(|r| r == "buyer" || r == "procuringEntity")
        }) {
            return Some(p);
        }
    }
    release.get("tender").and_then(|t| t.get("procuringEntity"))
}

fn direccion_de(parte: &Value) -> (Option<String>, Option<String>, Option<String>) {
    (
        texto_en(parte, &["address", "streetAddress"]),
        texto_en(parte, &["address", "region"]),
        texto_en(parte, &["address", "locality"]),
    )
}

/// Presupuesto referencial desde `planning`: se prueban las rutas OCDS
/// habituales de monto anidado. La captura viva SIE trae solo
/// `planning.budget.id` (sin monto) ⇒ `None`.
fn presupuesto_desde(release: &Value) -> Option<f64> {
    const RUTAS: &[&[&str]] = &[
        &["planning", "budget", "amount", "amount"],
        &["planning", "estimatedValue", "amount"],
        &["planning", "budget", "amount"],
        &["planning", "budget", "value", "amount"],
        &["planning", "amount", "amount"],
    ];
    RUTAS
        .iter()
        .find_map(|ruta| numero_en_no_negativo(release, ruta))
}

/// Proveedor adjudicado, su RUC, el monto adjudicado total (suma de los
/// montos presentes) y la primera fecha de adjudicación, desde `awards[]`.
fn adjudicacion_desde(
    release: &Value,
) -> (Option<String>, Option<String>, Option<f64>, Option<String>) {
    let mut nombres: Vec<String> = Vec::new();
    let mut proveedor_ruc: Option<String> = None;
    let mut monto_total: Option<f64> = None;
    let mut fecha: Option<String> = None;
    if let Some(awards) = release.get("awards").and_then(|v| v.as_array()) {
        for award in awards {
            if let Some(suppliers) = award.get("suppliers").and_then(|v| v.as_array()) {
                for s in suppliers {
                    if let Some(nombre) = texto_recortado(s.get("name")) {
                        if !nombres.contains(&nombre) {
                            nombres.push(nombre);
                        }
                    }
                    if proveedor_ruc.is_none() {
                        proveedor_ruc =
                            texto_recortado(s.get("id")).and_then(|id| ruc_desde_id(&id));
                    }
                }
            }
            if let Some(monto) = numero_en_no_negativo(award, &["value", "amount"]) {
                monto_total = Some(monto_total.unwrap_or(0.0) + monto);
            }
            if fecha.is_none() {
                fecha = texto_recortado(award.get("date"));
            }
        }
    }
    // Respaldo de la fecha de adjudicación cuando `awards[].date` no viene
    // (habitual en Catálogo Electrónico): período de adjudicación del
    // proceso y, en último término, la firma del contrato.
    if fecha.is_none() {
        fecha = release
            .get("tender")
            .and_then(|t| texto_en(t, &["awardPeriod", "endDate"]))
            .or_else(|| {
                release
                    .get("tender")
                    .and_then(|t| texto_en(t, &["awardPeriod", "startDate"]))
            });
    }
    if fecha.is_none() {
        fecha = release
            .get("contracts")
            .and_then(|v| v.as_array())
            .and_then(|contratos| {
                contratos.iter().find_map(|c| {
                    texto_recortado(c.get("dateSigned"))
                        .or_else(|| texto_en(c, &["period", "startDate"]))
                })
            });
    }
    let proveedor = if nombres.is_empty() {
        None
    } else {
        Some(nombres.join(", "))
    };
    (proveedor, proveedor_ruc, monto_total, fecha)
}

/// Participantes: partes con rol `tenderer` o `supplier` (la entidad
/// compradora sola queda fuera), deduplicadas por `id` (respaldo:
/// `identifier.id`, luego nombre), con tope de 50.
fn participantes_desde(release: &Value) -> Vec<ParticipanteProceso> {
    let mut salida: Vec<ParticipanteProceso> = Vec::new();
    let mut vistos: std::collections::HashSet<String> = std::collections::HashSet::new();
    if let Some(parties) = release.get("parties").and_then(|v| v.as_array()) {
        for parte in parties {
            if salida.len() >= 50 {
                break;
            }
            let roles = roles_de(parte);
            if !roles.iter().any(|r| r == "tenderer" || r == "supplier") {
                continue;
            }
            let nombre = texto_recortado(parte.get("name"))
                .or_else(|| texto_en(parte, &["identifier", "legalName"]));
            let Some(nombre) = nombre else { continue };
            let clave = texto_recortado(parte.get("id"))
                .or_else(|| texto_en(parte, &["identifier", "id"]))
                .unwrap_or_else(|| nombre.clone());
            if !vistos.insert(clave) {
                continue;
            }
            let ruc = texto_en(parte, &["identifier", "id"])
                .or_else(|| texto_recortado(parte.get("id")))
                .and_then(|id| ruc_desde_id(&id));
            let (_dir, provincia, canton) = direccion_de(parte);
            salida.push(ParticipanteProceso {
                nombre,
                ruc,
                roles,
                provincia,
                canton,
            });
        }
    }
    salida
}

/// Facturas de un contrato (`invoices[]`): monto desde
/// `amount.amount` (con respaldo en `amount` plano). Se conservan las
/// entradas con monto o con id; las que no traen ninguna de las dos cosas
/// se descartan (no aportan a la comparación ni se pueden citar).
fn facturas_desde(contrato: &Value) -> Vec<FacturaProceso> {
    let mut salida = Vec::new();
    if let Some(invoices) = contrato.get("invoices").and_then(|v| v.as_array()) {
        for f in invoices {
            let monto = numero_en_no_negativo(f, &["amount", "amount"])
                .or_else(|| numero_no_negativo(f.get("amount")));
            let id = texto_recortado(f.get("id"));
            if monto.is_none() && id.is_none() {
                continue;
            }
            salida.push(FacturaProceso {
                id,
                monto,
                fecha: texto_recortado(f.get("date")),
                estado: texto_recortado(f.get("status")),
            });
        }
    }
    salida
}

/// Contratos desde `contracts[]` (montos/periodos tolerantes).
fn contratos_desde(release: &Value) -> Vec<ContratoProceso> {
    let mut salida = Vec::new();
    if let Some(contracts) = release.get("contracts").and_then(|v| v.as_array()) {
        for c in contracts {
            salida.push(ContratoProceso {
                id: texto_recortado(c.get("id")),
                monto: numero_en_no_negativo(c, &["value", "amount"]),
                estado: texto_recortado(c.get("status")),
                fecha_firma: texto_recortado(c.get("dateSigned")),
                inicio: texto_en(c, &["period", "startDate"]),
                fin: texto_en(c, &["period", "endDate"]),
                duracion_dias: numero_en_no_negativo(c, &["period", "durationInDays"])
                    .map(|n| n as i64),
                items: items_de(c),
                facturas: facturas_desde(c),
            });
        }
    }
    salida
}

/// Periodo de la puja/subasta desde `auctions`: en la muestra viva de
/// SIE viene como OBJETO `{period{startDate,endDate},...}`; otras formas
/// lo traen como array, en cuyo caso se toma el primer elemento con
/// `period` (y si ninguno lo trae, el primero). Sin `auctions` ⇒ ambos None.
fn subasta_desde(release: &Value) -> (Option<String>, Option<String>) {
    let auctions = match release.get("auctions") {
        Some(v @ Value::Object(_)) => Some(v),
        Some(Value::Array(arr)) => arr
            .iter()
            .find(|a| a.get("period").is_some())
            .or_else(|| arr.first()),
        _ => None,
    };
    let Some(auctions) = auctions else {
        return (None, None);
    };
    (
        texto_en(auctions, &["period", "startDate"]),
        texto_en(auctions, &["period", "endDate"]),
    )
}

fn texto_recortado(valor: Option<&Value>) -> Option<String> {
    texto(valor)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Último segmento de ruta de `url` (sin query/fragmento); `None` si vacío.
fn ultimo_segmento_url(url: &str) -> Option<String> {
    let limpia = url.split(['?', '#']).next().unwrap_or(url);
    let seg = limpia.rsplit('/').next().unwrap_or("").trim();
    if seg.is_empty() {
        None
    } else {
        Some(seg.to_string())
    }
}

fn documento_desde(entrada: &Value) -> Option<DocumentoProceso> {
    let url = texto_recortado(entrada.get("url"))?;
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return None;
    }
    let titulo = texto_recortado(entrada.get("title"))
        .or_else(|| texto_recortado(entrada.get("id")))
        .or_else(|| ultimo_segmento_url(&url))
        .unwrap_or_else(|| "Documento".to_string());
    Some(DocumentoProceso {
        titulo,
        url,
        formato: texto_recortado(entrada.get("format")),
        fecha: texto_recortado(entrada.get("datePublished"))
            .or_else(|| texto_recortado(entrada.get("date"))),
    })
}

fn documentos_desde(release: &Value) -> Vec<DocumentoProceso> {
    let mut fuentes: Vec<&Value> = Vec::new();
    fuentes.push(release);
    if let Some(tender) = release.get("tender") {
        fuentes.push(tender);
    }
    if let Some(awards) = release.get("awards").and_then(|v| v.as_array()) {
        fuentes.extend(awards.iter());
    }
    if let Some(contracts) = release.get("contracts").and_then(|v| v.as_array()) {
        fuentes.extend(contracts.iter());
    }
    let mut documentos: Vec<DocumentoProceso> = Vec::new();
    let mut vistos: std::collections::HashSet<String> = std::collections::HashSet::new();
    for fuente in fuentes {
        if let Some(arr) = fuente.get("documents").and_then(|v| v.as_array()) {
            for entrada in arr {
                if documentos.len() >= 50 {
                    return documentos;
                }
                if let Some(doc) = documento_desde(entrada) {
                    if vistos.insert(doc.url.clone()) {
                        documentos.push(doc);
                    }
                }
            }
        }
    }
    documentos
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
        .and_then(|t| numero_en_no_negativo(t, &["value", "amount"]))
        .or_else(|| {
            release
                .get("awards")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|aw| numero_en_no_negativo(aw, &["value", "amount"]))
        })
        .or_else(|| numero_en_no_negativo(release, &["value", "amount"]));

    let fecha_ofertas_hasta = tender.and_then(|t| texto_en(t, &["tenderPeriod", "endDate"]));
    let fecha_preguntas_hasta = tender.and_then(|t| texto_en(t, &["enquiryPeriod", "endDate"]));
    let fecha_respuestas_hasta =
        tender.and_then(|t| texto_en(t, &["enquiryPeriod", "maxExtentDate"]));
    let fecha_adjudicacion_estimada = tender.and_then(|t| texto_en(t, &["awardPeriod", "endDate"]));
    let (subasta_inicio, subasta_fin) = subasta_desde(release);
    let numero_oferentes = tender
        .and_then(|t| numero_no_negativo(t.get("numberOfTenderers")))
        .filter(|n| *n <= u64::MAX as f64)
        .map(|n| n as u64);
    let (proveedor_adjudicado, proveedor_ruc, monto_adjudicado, fecha_adjudicacion) =
        adjudicacion_desde(release);
    let (direccion_entidad, provincia_entidad, canton_entidad) = parte_entidad(release)
        .map(direccion_de)
        .unwrap_or((None, None, None));

    Ok(ProcesoDetalle {
        ocid: texto(release.get("ocid")).unwrap_or_else(|| ocid_pedido.to_string()),
        codigo_proceso: tender.and_then(|t| texto_en(t, &["id"])),
        titulo: tender
            .and_then(|t| texto_en(t, &["title"]))
            .or_else(|| texto(release.get("title"))),
        entidad: tender
            .and_then(|t| texto_en(t, &["procuringEntity", "name"]))
            .or_else(|| texto_en(release, &["buyer", "name"])),
        entidad_ruc,
        metodo: tender.and_then(|t| texto_en(t, &["procurementMethod"])),
        tipo_proceso: tender.and_then(|t| texto_recortado(t.get("procurementMethodDetails"))),
        estado: tender
            .and_then(|t| texto_en(t, &["status"]))
            .or_else(|| texto(release.get("status"))),
        monto_usd,
        // Compat: fecha_fin sigue siendo el cierre de ofertas con respaldo
        // en preguntas (cuenta regresiva); las fechas separadas van en
        // fecha_ofertas_hasta / fecha_preguntas_hasta.
        fecha_fin: fecha_ofertas_hasta
            .clone()
            .or_else(|| fecha_preguntas_hasta.clone()),
        fecha_publicacion: texto(release.get("date")),
        fecha_preguntas_hasta,
        fecha_ofertas_hasta,
        fecha_respuestas_hasta,
        fecha_adjudicacion_estimada,
        subasta_inicio,
        subasta_fin,
        categoria_principal: tender.and_then(|t| texto_recortado(t.get("mainProcurementCategory"))),
        numero_oferentes,
        proveedor_adjudicado,
        proveedor_ruc,
        monto_adjudicado,
        fecha_adjudicacion,
        presupuesto_referencial: presupuesto_desde(release),
        direccion_entidad,
        provincia_entidad,
        canton_entidad,
        participantes: participantes_desde(release),
        contratos: contratos_desde(release),
        items: items_desde(release),
        items_adjudicados: items_adjudicados_desde(release),
        documentos: documentos_desde(release),
    })
}

// ---------------------------------------------------------------------------
// Tests (wiremock contra las fixtures capturadas)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use wiremock::matchers::{method, path, query_param};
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
            tipo: None,
            metodo: None,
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
        SercopClient::en_test(server.uri(), cache, ttl, delays, max_bytes).unwrap()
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
            tipo: None,
            metodo: None,
        };
        assert_eq!(clave_busqueda(&p), "search:2026:1:9:sunitinib:0::0::0::0:");
        assert_eq!(
            clave_busqueda(&params_base()),
            "search:2026:1:0::0::0::0::0:"
        );
        assert_eq!(clave_record(OCID), format!("record:{OCID}"));
    }

    #[test]
    fn variantes_busqueda_tildes_casos_y_dedupe() {
        // Sin tilde escrita: original + versión del diccionario.
        assert_eq!(
            variantes_busqueda("VEHICULOS"),
            vec!["VEHICULOS".to_string(), "VEHÍCULOS".to_string()]
        );
        assert_eq!(
            variantes_busqueda("vehiculos"),
            vec!["vehiculos".to_string(), "vehículos".to_string()]
        );
        // Con tilde escrita: original + versión sin tildes.
        assert_eq!(
            variantes_busqueda("vehículos"),
            vec!["vehículos".to_string(), "vehiculos".to_string()]
        );
        // Con la tilde MAL puesta: el diccionario repara y sin-tildes
        // conserva la vía sin tilde (así se encuentra en ambos sentidos).
        let mal = variantes_busqueda("VEHICULÓS");
        assert!(mal.contains(&"VEHICULOS".to_string()), "{mal:?}");
        assert!(mal.contains(&"VEHÍCULOS".to_string()), "{mal:?}");
        // Multi-palabra: solo cambian los tokens del diccionario.
        assert_eq!(
            variantes_busqueda("adquisicion de vehiculos"),
            vec![
                "adquisicion de vehiculos".to_string(),
                "adquisición de vehículos".to_string()
            ]
        );
        // Capitalización conservada por token.
        assert_eq!(
            variantes_busqueda("Adquisicion de Vehiculos"),
            vec![
                "Adquisicion de Vehiculos".to_string(),
                "Adquisición de Vehículos".to_string()
            ]
        );
        // Sin diferencia posible: una sola variante. Vacío: ninguna.
        assert_eq!(variantes_busqueda("sunitinib").len(), 1);
        assert!(variantes_busqueda("   ").is_empty());
        assert!(variantes_busqueda("").is_empty());
        // sin_tildes directo.
        assert_eq!(sin_tildes("ÁÉÍÓÚÜ Ñandú"), "AEIOUU Nandu");
    }

    /// Cuerpo mínimo de búsqueda con los OCIDs dados (total/páginas fijos).
    fn cuerpo_busqueda(ocids: &[&str], total: u64, paginas: u32) -> String {
        let filas: Vec<String> = ocids
            .iter()
            .map(|ocid| {
                format!(
                    "{{\"ocid\":\"{ocid}\",\"title\":\"T {ocid}\",\"buyer\":\"B\",\"method\":\"sie\"}}"
                )
            })
            .collect();
        format!(
            "{{\"total\":{total},\"page\":1,\"pages\":{paginas},\"data\":[{}]}}",
            filas.join(",")
        )
    }

    #[tokio::test]
    async fn search_fusiona_variantes_dedupe_y_usa_cache() {
        let server = MockServer::start().await;
        let cuerpo_a = cuerpo_busqueda(&["ocid-a", "ocid-b", "ocid-c"], 3, 1);
        let cuerpo_b = cuerpo_busqueda(&["ocid-b", "ocid-d", "ocid-e"], 3, 1);
        Mock::given(method("GET"))
            .and(path("/search_ocds"))
            .and(query_param("search", "VEHICULOS"))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(cuerpo_a.clone(), "application/json"),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/search_ocds"))
            .and(query_param("search", "VEHÍCULOS"))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(cuerpo_b.clone(), "application/json"),
            )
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
        let mut p = params_base();
        p.search = Some("VEHICULOS".to_string());

        let out = cliente.search(&p).await.unwrap();
        let ocids: Vec<&str> = out
            .pagina
            .procesos
            .iter()
            .map(|x| x.ocid.as_str())
            .collect();
        // Orden de variante (original primero), `ocid-b` una sola vez.
        assert_eq!(
            ocids,
            vec!["ocid-a", "ocid-b", "ocid-c", "ocid-d", "ocid-e"]
        );
        // Total fusionado: 3 + 3 − 1 duplicado = 5 (aproximación de página).
        assert_eq!(out.pagina.total, Some(5));
        assert_eq!(out.pagina.pagina, 1);
        assert_eq!(hits(&server).await, 2, "una petición por variante");

        // Segunda búsqueda idéntica: caché por variante, sin red nueva.
        let out2 = cliente.search(&p).await.unwrap();
        assert!(out2.desde_cache);
        assert_eq!(out2.pagina.procesos.len(), 5);
        assert_eq!(hits(&server).await, 2);
    }

    #[tokio::test]
    async fn search_fusiona_aunque_una_variante_falle() {
        let server = MockServer::start().await;
        let cuerpo_a = cuerpo_busqueda(&["ocid-a", "ocid-b"], 2, 1);
        Mock::given(method("GET"))
            .and(path("/search_ocds"))
            .and(query_param("search", "VEHICULOS"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(cuerpo_a, "application/json"))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/search_ocds"))
            .and(query_param("search", "VEHÍCULOS"))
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
        let mut p = params_base();
        p.search = Some("VEHICULOS".to_string());
        let out = cliente
            .search(&p)
            .await
            .expect("con una variante sana la búsqueda fusionada responde");
        assert_eq!(out.pagina.procesos.len(), 2);
        assert_eq!(out.pagina.total, Some(2));
    }

    #[test]
    fn clave_busqueda_es_inyectiva_con_dos_puntos() {
        let mut a = params_base();
        a.search = Some("a:1".to_string());
        a.buyer = Some("b".to_string());
        let mut b = params_base();
        b.search = Some("a".to_string());
        b.buyer = Some("1:b".to_string());
        assert_ne!(clave_busqueda(&a), clave_busqueda(&b));
    }

    #[test]
    fn redirect_permitido_tabla() {
        let host = "datosabiertos.compraspublicas.gob.ec";
        let https_mismo =
            reqwest::Url::parse("https://datosabiertos.compraspublicas.gob.ec/api/record").unwrap();
        let https_otro = reqwest::Url::parse("https://otro.example.com/x").unwrap();
        let http_mismo =
            reqwest::Url::parse("http://datosabiertos.compraspublicas.gob.ec/x").unwrap();
        // Mismo host https, dentro del límite de saltos: permitido.
        assert!(redirect_permitido(&https_mismo, host, true, 0));
        assert!(redirect_permitido(&https_mismo, host, true, 2));
        // Otro host: rechazado siempre.
        assert!(!redirect_permitido(&https_otro, host, true, 0));
        assert!(!redirect_permitido(&https_otro, host, false, 0));
        // Downgrade a http con solo_https: rechazado; sin solo_https: ok.
        assert!(!redirect_permitido(&http_mismo, host, true, 0));
        assert!(redirect_permitido(&http_mismo, host, false, 0));
        // Límite de saltos alcanzado: rechazado aunque sea mismo host https.
        assert!(!redirect_permitido(&https_mismo, host, true, 3));
    }

    #[test]
    fn numeros_no_finitos_o_negativos_quedan_none() {
        for malo in ["inf", "NaN", "1e400", "-5"] {
            let v = serde_json::json!({"ocid": "o", "amount": malo});
            assert_eq!(
                resumen_desde(&v).unwrap().monto_usd,
                None,
                "amount={malo} debe quedar None"
            );
        }
        // Válidos se conservan: string numérico y número JSON.
        let v = serde_json::json!({"ocid": "o", "amount": "12.5"});
        assert_eq!(resumen_desde(&v).unwrap().monto_usd, Some(12.5));
        let v = serde_json::json!({"ocid": "o", "amount": 7});
        assert_eq!(resumen_desde(&v).unwrap().monto_usd, Some(7.0));
        // Detalle: monto negativo (número JSON), cantidad y precio inválidos.
        let cuerpo = r#"{"releases":[{"ocid":"o","tender":{"value":{"amount":-5}},"awards":[{"items":[{"quantity":"NaN","unit":{"value":{"amount":"1e400"}}}]}]}]}"#;
        let d = parsear_detalle(cuerpo, "o").unwrap();
        assert_eq!(d.monto_usd, None);
        assert_eq!(d.items[0].cantidad, None);
        assert_eq!(d.items[0].precio_unitario, None);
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
        assert_eq!(out.guardada_en, None);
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
        // internal_type oficial en español (robusto ante encoding de la fixture).
        assert!(p.tipo_proceso.is_some());
        assert!(p.tipo_proceso.as_deref().unwrap().contains("Cat"));
        assert_eq!(p.estado, None);
        assert_eq!(p.fecha_fin, None);
        assert_eq!(p.monto_usd, Some(103723.2));
        assert!(p.cpc_codes.is_empty());
        // Campos de ítem de la captura real (suppliers/date/region/locality).
        assert!(
            p.proveedor.as_deref().unwrap_or("").contains("PFIZER"),
            "proveedor: {:?}",
            p.proveedor
        );
        assert!(
            p.fecha.as_deref().unwrap_or("").starts_with("2026-02-04"),
            "fecha: {:?}",
            p.fecha
        );
        assert_eq!(p.provincia.as_deref(), Some("PICHINCHA"));
        assert_eq!(p.canton.as_deref(), Some("QUITO"));
        // La fila trae `description` con los productos: queda como texto
        // de producto para coincidencia por palabra clave en cliente.
        assert!(
            p.productos.iter().any(|d| d.contains("Sunitinib")),
            "productos: {:?}",
            p.productos
        );
        // Totales oficiales del payload (total/pages).
        assert_eq!(out.pagina.total, Some(138210));
        assert_eq!(out.pagina.paginas, Some(13821));

        let cpc = p.a_proceso_cpc();
        assert_eq!(cpc.ocid, OCID);
        assert_eq!(cpc.metodo, "direct");
        // Método desconocido (None) ⇒ "" y NO se trata como Ínfima/Direct.
        let sin_metodo = ProcesoResumen {
            ocid: "ocid-x".to_string(),
            titulo: None,
            entidad: None,
            metodo: None,
            tipo_proceso: None,
            estado: None,
            monto_usd: None,
            fecha_fin: None,
            cpc_codes: vec![],
            proveedor: None,
            fecha: None,
            provincia: None,
            canton: None,
            productos: vec![],
        };
        let cpc2 = sin_metodo.a_proceso_cpc();
        assert_eq!(cpc2.metodo, "");
        assert!(!cpc2.metodo_es_directo_infima());
        assert_eq!(hits(&server).await, 1);
    }

    #[tokio::test]
    async fn search_con_tipo_envia_param_type() {
        let server = MockServer::start().await;
        // Solo casa si llega ?type=Subasta Inversa Electrónica exacto.
        Mock::given(method("GET"))
            .and(path("/search_ocds"))
            .and(query_param("type", "Subasta Inversa Electrónica"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(SEARCH_FIXTURE.to_string(), "application/json"),
            )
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
        let mut p = params_base();
        p.tipo = Some("Subasta Inversa Electrónica".to_string());
        let out = cliente.search(&p).await.unwrap();
        assert_eq!(out.pagina.procesos.len(), 2);
        assert_eq!(hits(&server).await, 1);
    }

    #[tokio::test]
    async fn search_con_metodo_envia_param_method() {
        let server = MockServer::start().await;
        // Solo casa si llega ?method=direct exacto (segmento ínfimas).
        Mock::given(method("GET"))
            .and(path("/search_ocds"))
            .and(query_param("method", "direct"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(SEARCH_FIXTURE.to_string(), "application/json"),
            )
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
        let mut p = params_base();
        p.metodo = Some(" direct ".to_string());
        let out = cliente.search(&p).await.unwrap();
        assert_eq!(out.pagina.procesos.len(), 2);
        assert_eq!(hits(&server).await, 1);
    }

    #[test]
    fn parsear_detalle_documentos_dedupe_y_fallbacks() {
        let valor = serde_json::json!({
            "releases": [{
                "ocid": "ocds-5wno2w-X-1",
                "tender": {
                    "id": "X-1",
                    "procurementMethod": "open",
                    "procurementMethodDetails": " Licitación ",
                    "documents": [
                        {"id": "d1", "title": "Pliego", "url": "https://www.compraspublicas.gob.ec/pliego.pdf", "format": "application/pdf", "datePublished": "2026-01-02"},
                        {"id": "d1b", "title": "Duplicado", "url": "https://www.compraspublicas.gob.ec/pliego.pdf"},
                        {"id": "d2", "url": "ftp://ejemplo.com/malo.pdf"},
                        {"id": "doc-b", "url": "https://www.compraspublicas.gob.ec/segundo.pdf", "format": "PDF", "date": "2026-02-03"}
                    ]
                },
                "awards": [{
                    "id": "a1",
                    "documents": [
                        {"title": "  ", "url": "https://www.compraspublicas.gob.ec/archivos/tercero.pdf?x=1"}
                    ]
                }]
            }]
        });
        let d = parsear_detalle(&valor.to_string(), "ocds-5wno2w-X-1").unwrap();
        assert_eq!(d.tipo_proceso.as_deref(), Some("Licitación"));
        assert_eq!(d.documentos.len(), 3);
        assert_eq!(d.documentos[0].titulo, "Pliego");
        assert_eq!(
            d.documentos[0].url,
            "https://www.compraspublicas.gob.ec/pliego.pdf"
        );
        assert_eq!(d.documentos[0].formato.as_deref(), Some("application/pdf"));
        assert_eq!(d.documentos[0].fecha.as_deref(), Some("2026-01-02"));
        // Sin title → id.
        assert_eq!(d.documentos[1].titulo, "doc-b");
        assert_eq!(d.documentos[1].fecha.as_deref(), Some("2026-02-03"));
        // Title vacío → último segmento de la URL (sin query).
        assert_eq!(d.documentos[2].titulo, "tercero.pdf");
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
        assert!(segunda.guardada_en.is_some());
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
        assert!(out.guardada_en.is_some());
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

        let out = cliente.record(OCID).await.unwrap();
        assert!(!out.desde_cache);
        assert!(!out.obsoleto);
        assert_eq!(out.guardada_en, None);
        let d = &out.detalle;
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
        assert_eq!(d.codigo_proceso.as_deref(), Some("CE-20260002969199-2455"));
        assert_eq!(d.metodo.as_deref(), Some("direct"));
        assert!(d.tipo_proceso.as_deref().unwrap().contains("Cat"));
        assert!(d.documentos.is_empty());
        assert_eq!(d.estado.as_deref(), Some("complete"));
        assert_eq!(d.monto_usd, Some(103723.2));
        assert_eq!(d.fecha_fin, None);
        // Campos extendidos presentes en la fixture capturada: la release
        // trae `date`, la adjudicación trae proveedor/monto y `parties`
        // trae dirección de la entidad y al proveedor supplier. Sin
        // periodos/categoría/oferentes/planning en esta captura.
        assert!(
            d.fecha_publicacion
                .as_deref()
                .unwrap_or("")
                .starts_with("2026-02-04"),
            "fecha_publicacion: {:?}",
            d.fecha_publicacion
        );
        assert_eq!(d.fecha_preguntas_hasta, None);
        assert_eq!(d.fecha_ofertas_hasta, None);
        // El registro de catálogo no trae periodos de cronograma ni subasta.
        assert_eq!(d.fecha_respuestas_hasta, None);
        assert_eq!(d.fecha_adjudicacion_estimada, None);
        assert_eq!(d.subasta_inicio, None);
        assert_eq!(d.subasta_fin, None);
        assert_eq!(d.categoria_principal, None);
        assert_eq!(d.numero_oferentes, None);
        assert_eq!(d.presupuesto_referencial, None);
        assert_eq!(
            d.proveedor_adjudicado.as_deref(),
            Some("PFIZER PFE CIA.LTDA.")
        );
        assert_eq!(d.proveedor_ruc.as_deref(), Some("1792569397001"));
        assert_eq!(d.monto_adjudicado, Some(103723.2));
        assert_eq!(d.fecha_adjudicacion, None);
        assert!(
            d.direccion_entidad
                .as_deref()
                .unwrap_or("")
                .contains("QUITUMBE"),
            "direccion_entidad: {:?}",
            d.direccion_entidad
        );
        assert_eq!(d.provincia_entidad.as_deref(), Some("PICHINCHA"));
        assert_eq!(d.canton_entidad.as_deref(), Some("QUITO"));
        assert_eq!(d.participantes.len(), 1);
        let part = &d.participantes[0];
        assert_eq!(part.nombre, "PFIZER PFE CIA.LTDA.");
        assert_eq!(part.roles, vec!["supplier".to_string()]);
        assert_eq!(part.ruc.as_deref(), Some("1792569397001"));
        assert_eq!(part.provincia.as_deref(), Some("PICHINCHA"));
        assert_eq!(part.canton.as_deref(), Some("QUITO"));
        assert_eq!(d.contratos.len(), 1);
        assert_eq!(d.contratos[0].estado.as_deref(), Some("active"));
        assert_eq!(d.contratos[0].monto, None);
        assert_eq!(d.contratos[0].fecha_firma, None);
        assert_eq!(d.items.len(), 1);
        let it = &d.items[0];
        assert_eq!(it.codigo_cpc.as_deref(), Some("3525011366"));
        assert_eq!(it.descripcion.as_deref(), Some("Sunitinib"));
        assert_eq!(it.cantidad, Some(1120.0));
        assert_eq!(it.precio_unitario, Some(92.61));
        // Sin tender.items: items == items_adjudicados (fuente awards).
        assert_eq!(d.items_adjudicados.len(), 1);
        assert_eq!(d.items_adjudicados, d.items);
        assert_eq!(d.items_adjudicados[0].id.as_deref(), Some("7190-PE-C"));
        // El contrato de la fixture no trae items ni facturas.
        assert!(d.contratos[0].items.is_empty());
        assert!(d.contratos[0].facturas.is_empty());
        assert_eq!(hits(&server).await, 1);

        // Segunda llamada: caché fresca, sin nuevo hit, con guardada_en.
        let out2 = cliente.record(OCID).await.unwrap();
        assert!(out2.desde_cache);
        assert!(!out2.obsoleto);
        assert!(out2.guardada_en.is_some());
        assert_eq!(out2.detalle.ocid, OCID);
        assert_eq!(hits(&server).await, 1);
    }

    #[test]
    fn parsear_detalle_completo_tender_preferente_y_adjudicacion() {
        // Record sintético estilo SIE en vivo: tender con ítems propios
        // (deben ganar a los de awards), dos adjudicaciones con proveedor
        // repetido (sin duplicar nombre; montos se suman), parties con la
        // entidad (excluida), un oferente y un tenderer+supplier duplicado.
        let valor = serde_json::json!({
            "releases": [{
                "ocid": "ocds-5wno2w-SIE-X-1",
                "date": "2026-01-05T10:00:00-05:00",
                "buyer": {"id": "EC-RUC-1260002190001-21126", "name": "GOBIERNO X"},
                "planning": {"budget": {"amount": {"amount": 50000}}},
                "tender": {
                    "id": "SIE-GADCM-2025-005-21126",
                    "status": "active",
                    "procurementMethod": "open",
                    "procurementMethodDetails": "Subasta Inversa Electrónica",
                    "mainProcurementCategory": "services",
                    "numberOfTenderers": 3,
                    "procuringEntity": {"id": "EC-RUC-1260002190001-21126", "name": "GOBIERNO X"},
                    "tenderPeriod": {"startDate": "2026-01-05T10:00:00-05:00", "endDate": "2026-01-20T10:00:00-05:00"},
                    "enquiryPeriod": {"startDate": "2026-01-05T10:00:00-05:00", "endDate": "2026-01-07T10:00:00-05:00"},
                    "items": [{
                        "id": "1",
                        "description": "Ítem del tender",
                        "quantity": 2,
                        "classification": {"id": "853400421", "scheme": "CPC"},
                        "unit": {"value": {"amount": 44944}}
                    }]
                },
                "awards": [
                    {
                        "date": "2026-01-29T10:28:11-05:00",
                        "value": {"amount": 42000},
                        "suppliers": [{"id": "EC-RUC-1204111304001-373450", "name": "PROVEEDOR UNO"}],
                        "items": [{"id": "1", "description": "Ítem de adjudicación", "quantity": 9, "classification": {"id": "999"}, "unit": {"value": {"amount": 90}}}]
                    },
                    {
                        "value": {"amount": 8000},
                        "suppliers": [
                            {"id": "EC-RUC-1204111304001-373450", "name": "PROVEEDOR UNO"},
                            {"id": "EC-RUC-1312074485001-332792", "name": "PROVEEDOR DOS"}
                        ]
                    }
                ],
                "parties": [
                    {
                        "id": "EC-RUC-1260002190001-21126", "name": "GOBIERNO X",
                        "roles": ["buyer", "procuringEntity"],
                        "address": {"region": "LOS RIOS", "locality": "MOCACHE", "streetAddress": "CALLE 28 MAYO"},
                        "identifier": {"id": "EC-RUC-1260002190001-21126"}
                    },
                    {
                        "id": "EC-RUC-1204111304001-373450", "name": "PROVEEDOR UNO",
                        "roles": ["tenderer", "supplier"],
                        "address": {"region": "GUAYAS", "locality": "GUAYAQUIL"},
                        "identifier": {"id": "EC-RUC-1204111304001-373450"}
                    },
                    {
                        "id": "EC-RUC-1204111304001-373450", "name": "PROVEEDOR UNO DUPLICADO",
                        "roles": ["tenderer"],
                        "identifier": {"id": "EC-RUC-1204111304001-373450"}
                    },
                    {
                        "id": "EC-RUC-1312074485001-332792", "name": "OFERENTE DOS",
                        "roles": ["tenderer"],
                        "identifier": {"id": "EC-RUC-1312074485001-332792"}
                    }
                ],
                "contracts": [{
                    "id": "2297830-SIE-X", "status": "terminated",
                    "value": {"amount": 42000},
                    "dateSigned": "2026-02-23T00:00:00-05:00",
                    "period": {"startDate": "2026-02-23T00:00:00-05:00", "endDate": "2027-02-18T00:00:00-05:00", "durationInDays": 360},
                    "items": [{"id": "1", "description": "Ítem del tender", "quantity": 2, "classification": {"id": "853400421"}, "unit": {"value": {"amount": 90}}}],
                    "invoices": [
                        {"id": "F1", "amount": {"amount": 180, "currency": "USD"}, "date": "2026-03-01T00:00:00-05:00", "status": "paid"},
                        {"date": "2026-03-02T00:00:00-05:00"},
                        {"amount": {"amount": 50}}
                    ]
                }]
            }]
        });
        let d = parsear_detalle(&valor.to_string(), "ocds-5wno2w-SIE-X-1").unwrap();

        // Ítems del tender (referenciales), no los de awards.
        assert_eq!(d.items.len(), 1);
        assert_eq!(d.items[0].descripcion.as_deref(), Some("Ítem del tender"));
        assert_eq!(d.items[0].codigo_cpc.as_deref(), Some("853400421"));
        assert_eq!(d.items[0].cantidad, Some(2.0));
        assert_eq!(d.items[0].precio_unitario, Some(44944.0));

        // Fechas separadas y compat de fecha_fin (= cierre de ofertas).
        assert_eq!(
            d.fecha_publicacion.as_deref(),
            Some("2026-01-05T10:00:00-05:00")
        );
        assert_eq!(
            d.fecha_preguntas_hasta.as_deref(),
            Some("2026-01-07T10:00:00-05:00")
        );
        assert_eq!(
            d.fecha_ofertas_hasta.as_deref(),
            Some("2026-01-20T10:00:00-05:00")
        );
        assert_eq!(d.fecha_fin, d.fecha_ofertas_hasta);

        assert_eq!(d.categoria_principal.as_deref(), Some("services"));
        assert_eq!(d.numero_oferentes, Some(3));
        assert_eq!(d.presupuesto_referencial, Some(50000.0));

        // Adjudicación: nombres sin duplicar, RUC del primero, suma de montos.
        assert_eq!(
            d.proveedor_adjudicado.as_deref(),
            Some("PROVEEDOR UNO, PROVEEDOR DOS")
        );
        assert_eq!(d.proveedor_ruc.as_deref(), Some("1204111304001"));
        assert_eq!(d.monto_adjudicado, Some(50000.0));
        assert_eq!(
            d.fecha_adjudicacion.as_deref(),
            Some("2026-01-29T10:28:11-05:00")
        );

        // Dirección de la entidad desde la party buyer.
        assert_eq!(d.direccion_entidad.as_deref(), Some("CALLE 28 MAYO"));
        assert_eq!(d.provincia_entidad.as_deref(), Some("LOS RIOS"));
        assert_eq!(d.canton_entidad.as_deref(), Some("MOCACHE"));

        // Participantes: sin la entidad, sin el duplicado por id.
        assert_eq!(d.participantes.len(), 2);
        assert_eq!(d.participantes[0].nombre, "PROVEEDOR UNO");
        assert_eq!(
            d.participantes[0].roles,
            vec!["tenderer".to_string(), "supplier".to_string()]
        );
        assert_eq!(d.participantes[0].ruc.as_deref(), Some("1204111304001"));
        assert_eq!(d.participantes[0].provincia.as_deref(), Some("GUAYAS"));
        assert_eq!(d.participantes[1].nombre, "OFERENTE DOS");
        assert_eq!(d.participantes[1].roles, vec!["tenderer".to_string()]);

        // Contrato mapeado completo.
        assert_eq!(d.contratos.len(), 1);
        let c = &d.contratos[0];
        assert_eq!(c.id.as_deref(), Some("2297830-SIE-X"));
        assert_eq!(c.monto, Some(42000.0));
        assert_eq!(c.estado.as_deref(), Some("terminated"));
        assert_eq!(c.fecha_firma.as_deref(), Some("2026-02-23T00:00:00-05:00"));
        assert_eq!(c.inicio.as_deref(), Some("2026-02-23T00:00:00-05:00"));
        assert_eq!(c.fin.as_deref(), Some("2027-02-18T00:00:00-05:00"));
        assert_eq!(c.duracion_dias, Some(360));

        // Comparación de precios: ids en los tres lados y facturas.
        assert_eq!(d.items[0].id.as_deref(), Some("1"));
        assert_eq!(d.items_adjudicados.len(), 1);
        assert_eq!(d.items_adjudicados[0].id.as_deref(), Some("1"));
        assert_eq!(
            d.items_adjudicados[0].descripcion.as_deref(),
            Some("Ítem de adjudicación")
        );
        assert_eq!(d.items_adjudicados[0].precio_unitario, Some(90.0));
        assert_eq!(c.items.len(), 1);
        assert_eq!(c.items[0].id.as_deref(), Some("1"));
        assert_eq!(c.items[0].cantidad, Some(2.0));
        assert_eq!(c.items[0].precio_unitario, Some(90.0));
        // Facturas: F1 completa y la de solo monto; la sin monto ni id se salta.
        assert_eq!(c.facturas.len(), 2);
        assert_eq!(c.facturas[0].id.as_deref(), Some("F1"));
        assert_eq!(c.facturas[0].monto, Some(180.0));
        assert_eq!(
            c.facturas[0].fecha.as_deref(),
            Some("2026-03-01T00:00:00-05:00")
        );
        assert_eq!(c.facturas[0].estado.as_deref(), Some("paid"));
        assert_eq!(c.facturas[1].id, None);
        assert_eq!(c.facturas[1].monto, Some(50.0));
    }

    #[test]
    fn fecha_adjudicacion_con_respaldo_sin_award_date() {
        // Catálogo Electrónico: el award no trae `date`; manda el período de
        // adjudicación del proceso.
        let valor = serde_json::json!({"releases": [{
            "ocid": "ocds-5wno2w-CE-X-1",
            "tender": {
                "awardPeriod": {"startDate": "2026-05-01T00:00:00-05:00", "endDate": "2026-05-10T00:00:00-05:00"}
            },
            "awards": [{"suppliers": [{"name": "PROVEEDOR CE"}], "value": {"amount": 100}}]
        }]});
        let d = parsear_detalle(&valor.to_string(), "ocds-5wno2w-CE-X-1").unwrap();
        assert_eq!(
            d.fecha_adjudicacion.as_deref(),
            Some("2026-05-10T00:00:00-05:00")
        );
        // Sin awardPeriod: último respaldo, la firma del contrato.
        let valor2 = serde_json::json!({"releases": [{
            "ocid": "ocds-5wno2w-CE-X-2",
            "awards": [{"suppliers": [{"name": "PROVEEDOR CE"}]}],
            "contracts": [{"dateSigned": "2026-06-01T00:00:00-05:00"}]
        }]});
        let d2 = parsear_detalle(&valor2.to_string(), "ocds-5wno2w-CE-X-2").unwrap();
        assert_eq!(
            d2.fecha_adjudicacion.as_deref(),
            Some("2026-06-01T00:00:00-05:00")
        );
    }

    #[test]
    fn item_precio_desde_total_entre_cantidad() {
        // Solo trae el total del ítem: el unitario es total/cantidad.
        let uno = item_desde(&serde_json::json!({
            "id": "1", "quantity": 1, "value": {"amount": 170000}
        }));
        assert_eq!(uno.precio_unitario, Some(170000.0));
        let cuatro = item_desde(&serde_json::json!({
            "id": "2", "quantity": 4, "value": {"amount": 1000}
        }));
        assert_eq!(cuatro.precio_unitario, Some(250.0));
        // Sin cantidad no hay derivación (no se toma el total crudo).
        let sin_cant = item_desde(&serde_json::json!({
            "id": "3", "value": {"amount": 1000}
        }));
        assert_eq!(sin_cant.precio_unitario, None);
        // unit.valueBreakdown[0] manda sobre el total dividido.
        let vb = item_desde(&serde_json::json!({
            "id": "4", "quantity": 2,
            "unit": {"valueBreakdown": [{"value": {"amount": 33.5}}]},
            "value": {"amount": 1000}
        }));
        assert_eq!(vb.precio_unitario, Some(33.5));
        // Unidad OCDS (`unit.name`) y variantes locales.
        let con_unidad = item_desde(&serde_json::json!({
            "id": "5", "quantity": 3, "unit": {"name": "UNIDAD"}
        }));
        assert_eq!(con_unidad.unidad.as_deref(), Some("UNIDAD"));
        let unidad_local = item_desde(&serde_json::json!({
            "id": "6", "quantity": 2, "unidad_medida": "CAJA"
        }));
        assert_eq!(unidad_local.unidad.as_deref(), Some("CAJA"));
    }

    #[test]
    fn parsear_detalle_cronograma_con_auctions_objeto_y_array() {
        // Forma objeto (muestra viva SIE-HGLPS-2026-020-2038476): el
        // cronograma completo sale de los periodos del tender y de
        // `auctions.period`.
        let valor_objeto = serde_json::json!({
            "releases": [{
                "ocid": "ocds-5wno2w-SIE-HGLPS-2026-020-2038476",
                "date": "2026-12-01T08:00:00-05:00",
                "tender": {
                    "id": "SIE-HGLPS-2026-020-2038476",
                    "enquiryPeriod": {
                        "startDate": "2026-12-01T08:00:00-05:00",
                        "endDate": "2026-12-03T10:00:00-05:00",
                        "maxExtentDate": "2026-12-05T10:00:00-05:00"
                    },
                    "tenderPeriod": {
                        "startDate": "2026-12-01T08:00:00-05:00",
                        "endDate": "2026-12-08T10:00:00-05:00"
                    },
                    "awardPeriod": {
                        "startDate": "2026-12-09T08:00:00-05:00",
                        "endDate": "2026-12-15T17:00:00-05:00"
                    }
                },
                "auctions": {
                    "period": {
                        "startDate": "2026-12-10T09:00:00-05:00",
                        "endDate": "2026-12-10T09:30:00-05:00"
                    },
                    "status": "successful"
                }
            }]
        });
        let d = parsear_detalle(&valor_objeto.to_string(), "ocds-5wno2w-X").unwrap();
        assert_eq!(
            d.fecha_publicacion.as_deref(),
            Some("2026-12-01T08:00:00-05:00")
        );
        assert_eq!(
            d.fecha_preguntas_hasta.as_deref(),
            Some("2026-12-03T10:00:00-05:00")
        );
        assert_eq!(
            d.fecha_respuestas_hasta.as_deref(),
            Some("2026-12-05T10:00:00-05:00")
        );
        assert_eq!(
            d.fecha_ofertas_hasta.as_deref(),
            Some("2026-12-08T10:00:00-05:00")
        );
        assert_eq!(d.fecha_fin, d.fecha_ofertas_hasta);
        assert_eq!(
            d.fecha_adjudicacion_estimada.as_deref(),
            Some("2026-12-15T17:00:00-05:00")
        );
        assert_eq!(
            d.subasta_inicio.as_deref(),
            Some("2026-12-10T09:00:00-05:00")
        );
        assert_eq!(d.subasta_fin.as_deref(), Some("2026-12-10T09:30:00-05:00"));

        // Forma array (captura viva local): se toma el primer elemento
        // CON `period`; sin maxExtentDate ni awardPeriod ⇒ None.
        let valor_array = serde_json::json!({
            "releases": [{
                "ocid": "ocds-5wno2w-SIE-Y-2",
                "date": "2026-01-05T10:00:00-05:00",
                "tender": {
                    "id": "SIE-Y-2",
                    "enquiryPeriod": {"endDate": "2026-01-07T10:00:00-05:00"},
                    "tenderPeriod": {"endDate": "2026-01-20T10:00:00-05:00"}
                },
                "auctions": [
                    {"id": "sin-periodo"},
                    {"period": {
                        "startDate": "2026-01-21T13:15:00-05:00",
                        "endDate": "2026-01-21T13:30:00-05:00"
                    }}
                ]
            }]
        });
        let d2 = parsear_detalle(&valor_array.to_string(), "ocds-5wno2w-Y").unwrap();
        assert_eq!(
            d2.fecha_preguntas_hasta.as_deref(),
            Some("2026-01-07T10:00:00-05:00")
        );
        assert_eq!(d2.fecha_respuestas_hasta, None);
        assert_eq!(
            d2.fecha_ofertas_hasta.as_deref(),
            Some("2026-01-20T10:00:00-05:00")
        );
        assert_eq!(d2.fecha_adjudicacion_estimada, None);
        assert_eq!(
            d2.subasta_inicio.as_deref(),
            Some("2026-01-21T13:15:00-05:00")
        );
        assert_eq!(d2.subasta_fin.as_deref(), Some("2026-01-21T13:30:00-05:00"));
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

        let out = cliente.record(OCID).await.unwrap();
        assert!(out.desde_cache);
        assert!(out.obsoleto);
        assert!(out.guardada_en.is_some());
        assert_eq!(out.detalle.ocid, OCID);
        assert_eq!(out.detalle.items.len(), 1);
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

    #[tokio::test]
    async fn search_cuerpo_chunked_excesivo_too_large_y_no_cachea() {
        use std::io::{Read as _, Write as _};
        // Servidor TCP mínimo que responde chunked SIN Content-Length:
        // 10 chunks de 100 bytes (total 1000 > max_bytes 50).
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let puerto = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut socket, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf);
                let mut respuesta = String::from(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
                );
                for _ in 0..10 {
                    let chunk = "x".repeat(100);
                    respuesta.push_str(&format!("{:x}\r\n{chunk}\r\n", chunk.len()));
                }
                respuesta.push_str("0\r\n\r\n");
                let _ = socket.write_all(respuesta.as_bytes());
                let _ = socket.flush();
            }
        });
        let (_dir, cache) = tienda_temp();
        let cliente = SercopClient::en_test(
            format!("http://127.0.0.1:{puerto}"),
            cache.clone(),
            Duration::from_secs(300),
            delays_cortos(),
            50,
        )
        .unwrap();

        let err = cliente.search(&params_base()).await.unwrap_err();
        assert!(matches!(err, ErrorSercop::TooLarge), "fue: {err:?}");
        let guardada = cache
            .lock()
            .unwrap()
            .cache_get(&clave_busqueda(&params_base()))
            .unwrap();
        assert!(guardada.is_none());
    }

    #[tokio::test]
    async fn search_sigue_redirect_mismo_host() {
        let server = MockServer::start().await;
        montar_ok(&server, "/destino-ok", SEARCH_FIXTURE).await;
        Mock::given(method("GET"))
            .and(path("/search_ocds"))
            .respond_with(
                ResponseTemplate::new(302)
                    .insert_header("location", format!("{}/destino-ok", server.uri())),
            )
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

        let out = cliente.search(&params_base()).await.unwrap();
        assert_eq!(out.pagina.procesos.len(), 2);
        assert_eq!(hits(&server).await, 2);
    }

    #[tokio::test]
    async fn error_de_red_no_filtra_la_url_ni_el_termino() {
        let (_dir, cache) = tienda_temp();
        // Puerto 1 cerrado: fallo de conexión al primer (y único) intento.
        let cliente = SercopClient::en_test(
            "http://127.0.0.1:1".to_string(),
            cache,
            Duration::from_secs(300),
            vec![],
            MAX_BYTES_PROD,
        )
        .unwrap();
        let p = SearchParams {
            year: 2026,
            page: Some(1),
            search: Some("termino-distintivo-xyz".to_string()),
            buyer: None,
            supplier: None,
            tipo: None,
            metodo: None,
        };

        let err = cliente.search(&p).await.unwrap_err();
        assert!(matches!(err, ErrorSercop::Network(_)), "fue: {err:?}");
        assert!(!err.to_string().contains("termino-distintivo-xyz"));
        assert!(!format!("{err:?}").contains("termino-distintivo-xyz"));
    }
}
