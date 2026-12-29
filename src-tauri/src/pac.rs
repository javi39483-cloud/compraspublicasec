//! Módulo de PAC (Plan Anual de Contratación) ejecutado por ente.
//! Cruza procesos adjudicados/contratados del SERCOP con el formato PAC:
//! partida, CPC, tipo de compra, régimen, fondo BID, tipo de presupuesto,
//! tipo de producto, catálogo electrónico, procedimiento, descripción,
//! cantidad, unidad de medida, costo unitario, valor total y período.
//! Incluye un apartado aparte para Ínfima Cuantía y filtrado por rango de
//! fechas y ente. El cálculo del % de cumplimiento se hace sobre lo
//! ejecutado (monto de contratos/adjudicaciones) frente a lo que el ente
//! indique como planificado (si se provee).

use serde::{Deserialize, Serialize};

/// Una fila del PAC ejecutado: un proceso/contrato con sus datos desglosados
/// al formato de planificación.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PacItemEjecutado {
    /// Número correlativo dentro del reporte.
    pub nro: u32,
    /// Partida presupuestaria (no siempre viene del SERCOP; se infiere del
    /// CPC/descripción cuando es posible).
    pub partida_presupuestaria: Option<String>,
    /// Código CPC del ítem (de `items[].codigo_cpc` o derivado del título).
    pub cpc: Option<String>,
    /// Tipo de compra (método OCP crudo, p. ej. `direct`, `sie`).
    pub tipo_compra: Option<String>,
    /// Tipo de régimen (texto libre, p. ej. "Régimen Especial").
    pub tipo_regimen: Option<String>,
    /// Fondo BID (no expuesto por el SERCOP; queda `None` a menos que el
    /// ente lo asocie manualmente en su PAC).
    pub fondo_bid: Option<String>,
    /// Tipo de presupuesto (inferido del método/tipo de proceso).
    pub tipo_presupuesto: Option<String>,
    /// Tipo de producto (categoría principal OCDS o descripción del ítem).
    pub tipo_producto: Option<String>,
    /// Objeto de la contratación del proceso (título oficial): permite
    /// saber QUÉ se ejecutó, no solo el ítem.
    #[serde(default)]
    pub objeto_proceso: Option<String>,
    /// Código del proceso/necesidad del ítem (OCID o NIC): permite dividir
    /// un mismo objeto entre sus procesos.
    #[serde(default)]
    pub codigo_proceso: Option<String>,
    /// Si es catálogo electrónico (tipo de proceso de catálogo).
    pub catalogo_electronico: bool,
    /// Procedimiento (tipo de proceso oficial, p. ej. "Subasta Inversa Electrónica").
    pub procedimiento: Option<String>,
    /// Descripción del ítem o del proceso.
    pub descripcion: Option<String>,
    /// Cantidad (de los ítems del contrato/adjudicación).
    pub cantidad: Option<f64>,
    /// Unidad de medida (no expuesta por el SERCOP; se infiere cuando es posible).
    pub unidad_medida: Option<String>,
    /// Costo unitario (precio del ítem o monto/cantidad).
    pub costo_unitario: Option<f64>,
    /// Valor total del ítem (cantidad × costo unitario, o monto cuando es
    /// una fila sintética de un contrato sin ítems).
    pub valor_total: Option<f64>,
    /// Período (fecha de adjudicación o de contrato, normalizada).
    pub periodo: Option<String>,
}

/// Ejecución del PAC de un ente: procesos regulares, órdenes del Catálogo
/// Electrónico e Ínfima Cuantía en tres apartados disjuntos (sin duplicados).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PacEjecutadoEntidad {
    pub ente: String,
    pub ruc: Option<String>,
    /// Ítems de procesos regulares (SIE, licitación, etc.; sin CE ni Ínfima).
    pub items: Vec<PacItemEjecutado>,
    /// Órdenes del Catálogo Electrónico (apartado propio).
    #[serde(default)]
    pub items_catalogo: Vec<PacItemEjecutado>,
    /// Ítems de procesos Ínfima Cuantía (apartado aparte).
    pub items_infima_cuantia: Vec<PacItemEjecutado>,
    /// Suma de `items` (sin Catálogo Electrónico ni Ínfima Cuantía).
    pub total_ejecutado: f64,
    /// Suma de `items_catalogo`.
    #[serde(default)]
    pub total_catalogo: f64,
    /// Suma de `items_infima_cuantia`.
    pub total_infima_cuantia: f64,
    pub total_items: u32,
    /// Cantidad de `items_catalogo`.
    #[serde(default)]
    pub total_items_catalogo: u32,
    pub total_items_infima: u32,
}

/// Métricas de la consulta: qué se barrió, qué se leyó y qué falló. Sirve
/// para entender el resultado (o su ausencia) sin adivinar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PacMetricas {
    /// Años del SERCOP consultados.
    pub anios_consultados: Vec<u32>,
    /// Páginas de búsqueda barridas.
    pub paginas_barridas: u32,
    /// Procesos devueltos por la búsqueda (tras deduplicar).
    pub procesos_encontrados: u32,
    /// Procesos cuyo detalle se obtuvo correctamente.
    pub procesos_consultados: u32,
    /// Procesos cuyo detalle no se pudo obtener (red, caché o 429).
    pub procesos_con_error: u32,
    /// Contratos leídos en los detalles.
    pub contratos_leidos: u32,
    /// Ítems generados en el apartado regular.
    pub items_regulares: u32,
    /// Ítems generados en el apartado Catálogo Electrónico.
    #[serde(default)]
    pub items_catalogo: u32,
    /// Ítems generados en el apartado Ínfima Cuantía.
    pub items_infima: u32,
    /// Monto acumulado regular (USD).
    pub monto_regular: f64,
    /// Monto acumulado Catálogo Electrónico (USD).
    #[serde(default)]
    pub monto_catalogo: f64,
    /// Monto acumulado Ínfima Cuantía (USD).
    pub monto_infima: f64,
    /// Duración total de la consulta en milisegundos.
    pub duracion_ms: u64,
    /// Avisos legibles para explicar resultados vacíos o parciales.
    pub advertencias: Vec<String>,
}

/// Evento de progreso emitido mientras se construye el PAC (canal Tauri):
/// permite mostrar resultados parciales y una barra de avance.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum EventoPac {
    /// Avance del barrido de páginas de búsqueda.
    Pagina {
        anio: u32,
        pagina: u32,
        paginas_totales: Option<u32>,
    },
    /// Terminó el barrido de búsqueda: años, páginas y procesos hallados.
    Busqueda {
        anios: Vec<u32>,
        paginas: u32,
        procesos_encontrados: u32,
    },
    /// Avance de la consulta de detalles con lo encontrado hasta ahora.
    Progreso {
        procesos_encontrados: u32,
        procesos_consultados: u32,
        procesos_con_error: u32,
        monto_regular: f64,
        #[serde(default)]
        monto_catalogo: f64,
        monto_infima: f64,
        entidades: Vec<PacEjecutadoEntidad>,
    },
    /// Avance del complemento del Catálogo Electrónico por año.
    Catalogo {
        anio: u32,
        ordenes: u32,
    },
}

/// Certificación presupuestaria encontrada en un proceso del PAC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertificacionPac {
    /// Código del proceso donde consta.
    pub proceso: String,
    /// Título del documento.
    pub titulo: String,
    /// URL oficial del documento.
    pub url: String,
}

/// Respuesta completa del PAC ejecutado por uno o más entes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PacEjecutadoRespuesta {
    pub entidades: Vec<PacEjecutadoEntidad>,
    /// Suma de `total_ejecutado` de todas las entidades (sin CE ni Ínfima).
    pub total_general: f64,
    /// Suma de `total_catalogo` de todas las entidades.
    #[serde(default)]
    pub total_catalogo: f64,
    /// Suma de `total_infima_cuantia` de todas las entidades.
    pub total_infima_cuantia: f64,
    pub fecha_desde: Option<String>,
    pub fecha_hasta: Option<String>,
    /// Métricas de la consulta.
    pub metricas: PacMetricas,
    /// Avance del PAC: ejecutado frente al monto planificado (si se indicó).
    #[serde(default)]
    pub cumplimiento: Option<CumplimientoPac>,
    /// Certificaciones presupuestarias halladas en los procesos.
    #[serde(default)]
    pub certificaciones: Vec<CertificacionPac>,
    /// Órdenes del Catálogo Electrónico (para detalle y cotejo en la interfaz).
    #[serde(default)]
    pub catalogo: Vec<crate::catalogo::OrdenCompraCe>,
}

/// Argumentos del comando `buscar_pac_ejecutado_por_ente`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BusquedaPacEjecutado {
    /// Nombre o RUC del ente (se busca como comprador en el SERCOP).
    pub ente: String,
    /// RUC del ente para afinar la búsqueda (opcional).
    pub ruc: Option<String>,
    /// Fecha desde (YYYY-MM-DD). Si no se indica, se usa todo lo disponible.
    pub fecha_desde: Option<String>,
    /// Fecha hasta (YYYY-MM-DD).
    pub fecha_hasta: Option<String>,
    /// Tipo de procedimiento para filtrar (opcional).
    pub tipo_procedimiento: Option<String>,
    /// Año del SERCOP a consultar (si se indica, manda sobre las fechas).
    #[serde(default)]
    pub anio: Option<u32>,
    /// Monto planificado del PAC del ente (opcional): permite calcular el
    /// porcentaje de avance ejecutado.
    #[serde(default)]
    pub monto_planificado: Option<f64>,
    /// Tope de detalles NIC que se consultan para verificar la orden de
    /// compra (por defecto [`MAX_CONSULTAS_OC`]).
    #[serde(default)]
    pub max_ordenes_compra: Option<u32>,
    /// Tope de documentos de orden de compra que se descargan para extraer
    /// su valor (por defecto [`MAX_CONSULTAS_VALOR`]).
    #[serde(default)]
    pub max_valores_oc: Option<u32>,
}

/// Niveles de cumplimiento del PAC.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CumplimientoPac {
    pub ente: String,
    pub planificado: Option<f64>,
    pub ejecutado: f64,
    pub porcentaje_cumplimiento: Option<f64>,
    pub items_planificados: u32,
    pub items_ejecutados: u32,
}

impl PacItemEjecutado {
    /// Determina si es catálogo electrónico por el tipo de proceso (el
    /// método `direct` NO implica catálogo: también es el método de la
    /// Ínfima Cuantía).
    pub fn es_catalogo(metodo: Option<String>, tipo: Option<String>) -> bool {
        let _ = metodo;
        let t = tipo.as_deref().unwrap_or("").to_lowercase();
        t.contains("catálogo") || t.contains("catalogo")
    }

    /// Normaliza una fecha ISO a YYYY-MM-DD para el período.
    pub fn normalizar_fecha(fecha: Option<&str>) -> Option<String> {
        let f = fecha?;
        // Formatos esperados: YYYY-MM-DD o YYYY-MM-DDTHH:MM:SS.
        // `get` evita pánicos si el corte cae en medio de un carácter.
        f.get(..10).map(|s| s.to_string())
    }
}

/// Filtra procesos por rango de fechas usando la fecha de adjudicación
/// (o fecha de publicación como respaldo).
pub fn dentro_de_rango_fecha(
    fecha_adjudicacion: Option<&str>,
    fecha_publicacion: Option<&str>,
    desde: Option<&str>,
    hasta: Option<&str>,
) -> bool {
    let Some(fecha) = fecha_adjudicacion.or(fecha_publicacion) else {
        return true; // sin fecha no hay nada que filtrar
    };
    let Some(f) = fecha.get(..10) else {
        return true;
    };
    if let Some(d) = desde {
        if f < d {
            return false;
        }
    }
    if let Some(h) = hasta {
        if f > h {
            return false;
        }
    }
    true
}

use crate::sercop::{ProcesoResumen, SearchParams, SercopClient};

/// ¿El tipo del proceso coincide con el pedido? Tolera plurales, guiones y
/// orden de palabras ("Procedimientos Especiales" vs "Procedimiento
/// Especial"): basta que cada palabra significativa del pedido esté
/// contenida en el tipo real. Un tipo desconocido (vacío) NO se descarta:
/// perder el proceso sería peor que mostrarlo sin clasificar.
fn tipo_coincide(pedido: &str, actual: &str) -> bool {
    let norm = |s: &str| crate::sercop::sin_tildes(s).to_lowercase();
    let pedido = norm(pedido);
    let actual = norm(actual);
    if actual.is_empty() {
        return true;
    }
    if actual.contains(&pedido) || pedido.contains(&actual) {
        return true;
    }
    // Raíz aproximada para tolerar plurales: «especiales»→«especial»,
    // «procedimientos»→«procedimiento».
    fn raiz(palabra: &str) -> &str {
        if palabra.len() > 5 && palabra.ends_with("es") {
            &palabra[..palabra.len() - 2]
        } else if palabra.len() > 4 && palabra.ends_with('s') {
            &palabra[..palabra.len() - 1]
        } else {
            palabra
        }
    }
    let palabras: Vec<&str> = pedido
        .split(|c: char| !c.is_alphanumeric())
        .filter(|p| p.len() > 3)
        .collect();
    !palabras.is_empty() && palabras.iter().all(|p| actual.contains(raiz(p)))
}

/// Prefijo común (en caracteres) entre dos textos.
fn prefijo_comun(a: &str, b: &str) -> usize {
    a.chars()
        .zip(b.chars())
        .take_while(|(x, y)| x == y)
        .count()
}

/// ¿El título parece un código de proceso más que el objeto? El SERCOP a
/// veces publica el código en `tender.title` (`SIE-GADGPA-2026-001-2038476`,
/// `CE-20260003143378`, `OCDS-…`): eso no es el objeto de contratación.
fn titulo_es_codigo(titulo: &str, codigo: Option<&str>) -> bool {
    let t = titulo.trim();
    if t.is_empty() {
        return true;
    }
    if let Some(c) = codigo.filter(|c| !c.trim().is_empty()) {
        let (t_lc, c_lc) = (t.to_lowercase(), c.trim().to_lowercase());
        if t_lc == c_lc || c_lc.contains(&t_lc) {
            return true;
        }
    }
    !t.contains(' ')
        && (t.chars().filter(|c| c.is_ascii_digit()).count() >= 4 || t.contains('-'))
}

/// Objeto de contratación del proceso: el primer título que NO sea el
/// código del proceso (p. ej. «Adquisición de …»); vacío si todos lo son.
fn objeto_de_proceso(titulos: &[Option<&str>], codigo: Option<&str>) -> Option<String> {
    titulos
        .iter()
        .flatten()
        .map(|t| t.trim())
        .find(|t| !titulo_es_codigo(t, codigo))
        .map(str::to_string)
}

/// Código de proceso exhibible: quita el prefijo `ocds-5wno2w-` y el sufijo
/// interno de solicompra (`-282237`), p. ej.
/// `ocds-5wno2w-LICO-EMURPLAG-2026-00002-282237` → `LICO-EMURPLAG-2026-00002`.
/// El consecutivo del proceso (`00002`, valor < 1000) NO se recorta. Las
/// órdenes CE conservan solo `CE-<dígitos>` y las NIC quedan intactas.
fn codigo_visible_pac(codigo: &str) -> String {
    let mut limpio = codigo.trim();
    if limpio.len() >= 12 && limpio[..12].eq_ignore_ascii_case("ocds-5wno2w-") {
        limpio = limpio[12..].trim();
    }
    let partes: Vec<&str> = limpio.split('-').collect();
    // CE-<≥10 dígitos>[-<sufijo>] → CE-<dígitos>
    if partes.len() >= 2
        && partes[0].eq_ignore_ascii_case("CE")
        && partes[1].len() >= 10
        && partes[1].chars().all(|c| c.is_ascii_digit())
    {
        return format!("CE-{}", partes[1]);
    }
    // NIC queda intacto.
    if limpio.len() >= 4 && limpio[..4].eq_ignore_ascii_case("NIC-") {
        return limpio.to_string();
    }
    // Sufijo interno: último segmento numérico ≥ 1000 tras un año de 4 dígitos.
    if partes.len() >= 4 {
        let ultimo = partes[partes.len() - 1];
        if !ultimo.is_empty()
            && ultimo.chars().all(|c| c.is_ascii_digit())
            && ultimo.parse::<u64>().unwrap_or(0) >= 1000
            && partes[..partes.len() - 1]
                .iter()
                .any(|p| p.len() == 4 && p.chars().all(|c| c.is_ascii_digit()))
        {
            return partes[..partes.len() - 1].join("-");
        }
    }
    limpio.to_string()
}

/// Descripción del ítem del PAC: `<código visible> · <objeto de contratación>`.
/// Si falta el objeto queda solo el código y si falta el código, el objeto.
fn descripcion_pac(codigo: Option<&str>, objeto: Option<&str>) -> String {
    let codigo = codigo
        .map(codigo_visible_pac)
        .filter(|c| !c.is_empty());
    let objeto = objeto
        .map(str::trim)
        .filter(|o| !o.is_empty() && !titulo_es_codigo(o, None));
    match (codigo, objeto) {
        (Some(c), Some(o)) => format!("{c} · {o}"),
        (Some(c), None) => c,
        (None, Some(o)) => o.to_string(),
        (None, None) => String::new(),
    }
}

/// Apartado del PAC al que pertenece un ítem (disjuntos, sin duplicados).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SeccionPac {
    Regular,
    Catalogo,
    Infima,
}

/// ¿La entidad del proceso corresponde al ente pedido? La variante de
/// nombre corto puede traer OTROS entes («EMPRESA PUBLICA MUNICIPAL» lo
/// comparten muchos): se exige el mismo RUC, o que la mayoría de las
/// palabras significativas del ente estén en la entidad, o —nombre
/// concatenado sin espacios— contención / prefijo común largo.
fn entidad_corresponde(
    entidad: &str,
    ente: &str,
    ruc_objetivo: Option<&str>,
    ruc_proceso: Option<&str>,
) -> bool {
    if let (Some(a), Some(b)) = (ruc_objetivo, ruc_proceso) {
        let (a, b) = (a.trim(), b.trim());
        if !a.is_empty() && a == b {
            return true;
        }
    }
    let norm = |s: &str| crate::sercop::sin_tildes(s).to_uppercase();
    let entidad_n = norm(entidad);
    let ente_n = norm(ente);
    if entidad_n.trim().is_empty() || ente_n.trim().is_empty() {
        return true; // sin datos no se descarta
    }
    let palabras: Vec<&str> = ente_n
        .split(|c: char| !c.is_alphanumeric())
        .filter(|p| p.len() >= 4 && !matches!(*p, "DEL" | "LOS" | "LAS" | "PARA" | "POR"))
        .collect();
    if palabras.len() >= 2 {
        let presentes = palabras.iter().filter(|p| entidad_n.contains(**p)).count();
        return (presentes as f64) / (palabras.len() as f64) >= 0.6;
    }
    let a: String = ente_n.chars().filter(|c| c.is_alphanumeric()).collect();
    let b: String = entidad_n.chars().filter(|c| c.is_alphanumeric()).collect();
    if b.contains(&a) || a.contains(&b) {
        return true;
    }
    let menor = a.len().min(b.len()).max(1);
    (prefijo_comun(&a, &b) as f64) / (menor as f64) >= 0.6
}

/// Año del código de una necesidad NIC: `NIC-<RUC>-2026-00072` → 2026
/// (el RUC no lleva guiones, así que el tercer segmento es el año).
fn anio_en_codigo_nic(codigo: &str) -> Option<u32> {
    codigo
        .split('-')
        .skip(2)
        .find_map(|s| s.trim().parse::<u32>().ok())
        .filter(|a| (2000..=2100).contains(a))
}

/// Variantes de búsqueda de necesidades NIC para el PAC: por código
/// `NIC-<RUC>-` cuando hay RUC y por razón social del ente (el listado
/// filtra exacto por empresa en `sSearch_7`), cada una en los estados
/// abiertos y Finalizada (el listado sin estado solo devuelve «En Curso»).
fn variantes_consulta_nic(
    ruc: Option<&str>,
    ente: &str,
) -> Vec<crate::soce::BusquedaNecesidadSoce> {
    // El nombre del ente se busca con las MISMAS variantes que el barrido
    // OCDS (con/sin espacios y con/sin tildes): el portal filtra exacto y
    // cada grafía puede esconder necesidades distintas.
    let terminos = terminos_ente(ente);
    let mut salida = Vec::new();
    for estado in [None, Some("Finalizada".to_string())] {
        if let Some(ruc) = ruc.map(str::trim).filter(|r| !r.is_empty()) {
            salida.push(crate::soce::BusquedaNecesidadSoce {
                texto: Some(format!("NIC-{ruc}-")),
                entidad: None,
                provincia: None,
                canton: None,
                estado: estado.clone(),
            });
        }
        for termino in &terminos {
            salida.push(crate::soce::BusquedaNecesidadSoce {
                texto: None,
                entidad: Some(termino.clone()),
                provincia: None,
                canton: None,
                estado: estado.clone(),
            });
        }
    }
    salida
}

/// Consultas concurrentes de detalle: acota el paralelismo para no disparar
/// el límite 429 del SERCOP pero evitar la espera secuencial.
const CONCURRENCIA_DETALLE: usize = 8;

/// Tope de detalles NIC que se consultan para verificar la orden de compra
/// de necesidades repetidas (cada consulta es una descarga del portal).
const MAX_CONSULTAS_OC: usize = 60;

/// Tope de documentos de orden de compra que se descargan para extraer su
/// valor (cada uno es una descarga del portal).
const MAX_CONSULTAS_VALOR: usize = 30;

/// Clave de duplicado de una necesidad NIC: tipo + descripción normalizada
/// (una necesidad vuelta a publicar repite el objeto).
fn clave_nic(n: &crate::soce::NecesidadSoce) -> String {
    let norm = |s: Option<&str>| {
        crate::sercop::sin_tildes(s.unwrap_or(""))
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!(
        "{}|{}",
        norm(n.tipo_necesidad.as_deref()),
        norm(n.descripcion.as_deref())
    )
}

/// Secuencia final del código NIC (`NIC-<RUC>-2026-00072` → 72): la
/// republicación posterior tiene número mayor.
fn secuencia_nic(codigo: &str) -> u32 {
    codigo
        .rsplit('-')
        .next()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0)
}

/// De un grupo de necesidades NIC repetidas (misma clave), conserva la que
/// tiene orden de compra: su detalle público lista el archivo «ORDEN DE
/// COMPRA LEGALIZADA» (verificado en vivo). Si ninguna la tiene pero se
/// verificaron todas, devuelve la más reciente con `Some(false)`; si no se
/// pudo verificar (sin URL o tope), `None` (no se afirma nada).
async fn elegir_nic_no_repetida(
    grupo: &[crate::soce::NecesidadSoce],
    consultas: &mut usize,
    max_oc: usize,
) -> (
    crate::soce::NecesidadSoce,
    Option<bool>,
    Vec<crate::soce::DocumentoSorce>,
) {
    let mut verificados = 0usize;
    for n in grupo {
        let Some(url) = n.url_detalle.as_deref() else {
            continue;
        };
        if *consultas >= max_oc {
            break;
        }
        *consultas += 1;
        verificados += 1;
        if let Ok(docs) = crate::soce::documentos_necesidad(url).await {
            let mut oc: Vec<crate::soce::DocumentoSorce> = docs
                .into_iter()
                .filter(|d| es_documento_orden_compra(&d.nombre, d.categoria.as_deref()))
                .collect();
            if !oc.is_empty() {
                // La OC legalizada (firmada, con valores) antes que el formato.
                oc.sort_by_key(|d| {
                    !format!("{} {}", d.nombre, d.categoria.clone().unwrap_or_default())
                        .to_lowercase()
                        .contains("legalizada")
                });
                return (n.clone(), Some(true), oc);
            }
        }
    }
    (
        grupo[0].clone(),
        if verificados == grupo.len() {
            Some(false)
        } else {
            None
        },
        Vec::new(),
    )
}

/// ¿El documento corresponde a la orden de compra? La descripción de la
/// fila varía («ORDEN DE COMPRA LEGALIZADA», etc.), pero el título del
/// grupo es estable: «ARCHIVO QUE CORRESPONDE A LA ORDEN DE COMPRA
/// EMITIDA». Se mira el nombre (título) y la categoría (descripción).
fn es_documento_orden_compra(nombre: &str, categoria: Option<&str>) -> bool {
    let unido = format!("{} {}", nombre, categoria.unwrap_or(""));
    crate::sercop::sin_tildes(&unido)
        .to_lowercase()
        .contains("orden de compra")
}

/// Monto USD de un token numérico con separadores (`. ,`): el último
/// separador decide el decimal; un punto con 3 dígitos detrás es de miles.
fn parsear_monto(token: &str) -> Option<f64> {
    let s: String = token
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect();
    if !s.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let tiene_punto = s.contains('.');
    let tiene_coma = s.contains(',');
    let normalizado = if tiene_punto && tiene_coma {
        if s.rfind('.') > s.rfind(',') {
            s.replace(',', "")
        } else {
            s.replace('.', "").replace(',', ".")
        }
    } else if tiene_coma {
        let decimales = s.rsplit(',').next().map(str::len).unwrap_or(0);
        if decimales <= 2 {
            s.replace(',', ".")
        } else {
            s.replace(',', "")
        }
    } else if tiene_punto {
        let decimales = s.rsplit('.').next().map(str::len).unwrap_or(0);
        if decimales == 3 {
            s.replace('.', "")
        } else {
            s
        }
    } else {
        s
    };
    normalizado.parse::<f64>().ok()
}

/// Mayor monto detectado en un texto (para el «TOTAL» de una orden de
/// compra: el total es el número más grande de la oración).
fn monto_en_texto(texto: &str) -> Option<f64> {
    let mut mejor: Option<f64> = None;
    for token in texto.split_whitespace() {
        if let Some(v) = parsear_monto(token) {
            if v > 0.0 && mejor.map(|m| v > m).unwrap_or(true) {
                mejor = Some(v);
            }
        }
    }
    mejor
}

/// Valor total de una orden de compra a partir del texto de su documento
/// (best-effort: la línea que menciona «total» y, si no, el mayor monto).
fn valor_de_orden_compra(texto: &str) -> Option<f64> {
    let con_total: Vec<&str> = texto
        .lines()
        .filter(|l| crate::sercop::sin_tildes(l).to_lowercase().contains("total"))
        .collect();
    let fuente = if con_total.is_empty() {
        texto
    } else {
        &con_total.join("\n")
    };
    monto_en_texto(fuente)
}

/// Obtiene el detalle de un proceso con lifetimes explícitos (evita el
/// error «FnOnce is not general enough» al combinarlo con `buffer_unordered`).
async fn consultar_detalle<'a>(
    client: &'a SercopClient,
    proceso: &'a ProcesoResumen,
) -> (
    &'a ProcesoResumen,
    Result<crate::sercop::RecordOutcome, crate::sercop::ErrorSercop>,
) {
    (proceso, client.record(&proceso.ocid).await)
}

/// Barre las páginas de búsqueda del SERCOP para un ente y un año.
/// `por_buyer`: filtra por comprador; si es `false`, búsqueda libre por
/// texto (respaldo cuando el nombre del ente no coincide como comprador).
/// Devuelve los procesos y cuántas páginas se barrieron.
async fn barrer_paginas(
    client: &SercopClient,
    ente: &str,
    anio: u32,
    max_paginas: u32,
    por_buyer: bool,
    mut on_pagina: impl FnMut(u32, Option<u32>),
) -> Result<(Vec<ProcesoResumen>, u32), String> {
    let mut salida: Vec<ProcesoResumen> = Vec::new();
    let mut pagina: u32 = 1;
    let mut paginas_totales: Option<u32> = None;
    let mut paginas_barridas: u32 = 0;
    while pagina <= max_paginas {
        let params = SearchParams {
            year: anio,
            page: Some(pagina),
            search: if por_buyer {
                None
            } else {
                Some(ente.to_string())
            },
            buyer: if por_buyer {
                Some(ente.to_string())
            } else {
                None
            },
            supplier: None,
            tipo: None,
            metodo: None,
        };
        let outcome = client
            .search(&params)
            .await
            .map_err(|e| format!("Error buscando procesos del SERCOP: {}", e))?;
        paginas_barridas += 1;
        if paginas_totales.is_none() {
            paginas_totales = outcome.pagina.paginas;
        }
        // Progreso real del barrido: página actual y total informado.
        on_pagina(pagina, paginas_totales);
        if outcome.pagina.procesos.is_empty() {
            break;
        }
        salida.extend(outcome.pagina.procesos);
        // Sin total informado NO se asume 1 página: se sigue hasta que una
        // página venga vacía (arriba) o se alcance el tope de páginas.
        let total = paginas_totales.unwrap_or(max_paginas);
        if pagina >= total {
            break;
        }
        pagina += 1;
    }
    Ok((salida, paginas_barridas))
}

/// Acumula un ítem en su apartado de la entidad (la crea si no existe),
/// compone su descripción como `<código visible> · <objeto>` y actualiza los
/// totales: única fuente de verdad de los montos.
fn acumular_item(
    mapa: &mut std::collections::HashMap<String, PacEjecutadoEntidad>,
    ente: &str,
    ruc: Option<String>,
    mut item: PacItemEjecutado,
    monto: f64,
    seccion: SeccionPac,
) {
    let codigo_visible = item
        .codigo_proceso
        .as_deref()
        .map(codigo_visible_pac)
        .filter(|c| !c.is_empty());
    let objeto = item
        .objeto_proceso
        .clone()
        .filter(|o| !titulo_es_codigo(o, None))
        .or_else(|| {
            item.descripcion
                .clone()
                .filter(|d| !titulo_es_codigo(d, codigo_visible.as_deref()))
        });
    // No duplicar el código si la descripción ya fue compuesta (p. ej. NIC).
    let ya_compuesta = codigo_visible.as_deref().is_some_and(|c| {
        item.descripcion
            .as_deref()
            .is_some_and(|d| d.to_lowercase().starts_with(&c.to_lowercase()))
    });
    if !ya_compuesta {
        item.descripcion = Some(descripcion_pac(codigo_visible.as_deref(), objeto.as_deref()));
    }
    if let Some(c) = codigo_visible {
        item.codigo_proceso = Some(c);
    }

    let seccion = match seccion {
        SeccionPac::Infima => SeccionPac::Infima,
        SeccionPac::Catalogo => SeccionPac::Catalogo,
        SeccionPac::Regular => {
            let es_ce = item.catalogo_electronico
                || item
                    .codigo_proceso
                    .as_deref()
                    .is_some_and(|c| c.to_uppercase().starts_with("CE-"));
            if es_ce {
                SeccionPac::Catalogo
            } else {
                SeccionPac::Regular
            }
        }
    };

    let e = mapa
        .entry(ente.to_string())
        .or_insert_with(|| PacEjecutadoEntidad {
            ente: ente.to_string(),
            ruc,
            items: Vec::new(),
            items_catalogo: Vec::new(),
            items_infima_cuantia: Vec::new(),
            total_ejecutado: 0.0,
            total_catalogo: 0.0,
            total_infima_cuantia: 0.0,
            total_items: 0,
            total_items_catalogo: 0,
            total_items_infima: 0,
        });
    match seccion {
        SeccionPac::Infima => {
            e.items_infima_cuantia.push(item);
            e.total_infima_cuantia += monto;
        }
        SeccionPac::Catalogo => {
            e.items_catalogo.push(item);
            e.total_catalogo += monto;
        }
        SeccionPac::Regular => {
            e.items.push(item);
            e.total_ejecutado += monto;
        }
    }
}

/// Instantánea ordenada de las entidades (progreso parcial y resultado):
/// asigna correlativos por apartado, ordena ítems por valor y entidades por
/// total (regular + catálogo + ínfima).
fn instantanea_entidades(
    mapa: &std::collections::HashMap<String, PacEjecutadoEntidad>,
) -> Vec<PacEjecutadoEntidad> {
    let por_valor = |a: &PacItemEjecutado, b: &PacItemEjecutado| {
        b.valor_total
            .unwrap_or(0.0)
            .partial_cmp(&a.valor_total.unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.codigo_proceso.as_deref().unwrap_or("").cmp(b.codigo_proceso.as_deref().unwrap_or("")))
            .then_with(|| a.descripcion.as_deref().unwrap_or("").cmp(b.descripcion.as_deref().unwrap_or("")))
    };
    let mut entidades: Vec<PacEjecutadoEntidad> = mapa
        .values()
        .cloned()
        .map(|mut e| {
            e.items.sort_by(por_valor);
            e.items_catalogo.sort_by(por_valor);
            e.items_infima_cuantia.sort_by(por_valor);
            let mut nro = 1u32;
            for item in &mut e.items {
                item.nro = nro;
                nro += 1;
            }
            let mut nro_catalogo = 1u32;
            for item in &mut e.items_catalogo {
                item.nro = nro_catalogo;
                nro_catalogo += 1;
            }
            let mut nro_infima = 1u32;
            for item in &mut e.items_infima_cuantia {
                item.nro = nro_infima;
                nro_infima += 1;
            }
            e.total_items = e.items.len() as u32;
            e.total_items_catalogo = e.items_catalogo.len() as u32;
            e.total_items_infima = e.items_infima_cuantia.len() as u32;
            e
        })
        .collect();
    entidades.sort_by(|a, b| {
        let ta = a.total_ejecutado + a.total_catalogo + a.total_infima_cuantia;
        let tb = b.total_ejecutado + b.total_catalogo + b.total_infima_cuantia;
        tb.partial_cmp(&ta).unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.ente.cmp(&b.ente))
            .then_with(|| a.ruc.as_deref().unwrap_or("").cmp(b.ruc.as_deref().unwrap_or("")))
    });
    entidades
}

/// Variantes del nombre del ente para abarcar registros del SERCOP:
/// con/sin espacios entre palabras y con/sin tildes (más la forma del
/// diccionario). Deduplicadas conservando orden.
fn terminos_ente(nombre: &str) -> Vec<String> {
    let limpio = nombre.trim();
    if limpio.is_empty() {
        return Vec::new();
    }
    let sin_espacios: String = limpio.split_whitespace().collect();
    let mut salida: Vec<String> = Vec::new();
    for base in [limpio.to_string(), sin_espacios] {
        for variante in [
            base.clone(),
            crate::sercop::con_tildes_diccionario(&base),
            crate::sercop::sin_tildes(&base),
        ] {
            let v = variante.trim().to_string();
            if !v.is_empty() && !salida.contains(&v) {
                salida.push(v);
            }
        }
    }
    salida
}

/// Barre un conjunto de términos del ente (como comprador y como texto) en un
/// año, acumulando procesos y métricas. Un barrido fallido (p. ej. 429) queda
/// como advertencia y no interrumpe los demás.
#[allow(clippy::too_many_arguments)]
async fn barrer_ente(
    client: &SercopClient,
    terminos: &[String],
    ente_consulta: &str,
    ruc_consulta: Option<&str>,
    anio: u32,
    max_paginas: u32,
    on_pagina: &mut (dyn FnMut(u32, Option<u32>) + Send),
    metricas: &mut PacMetricas,
    salida: &mut Vec<ProcesoResumen>,
) {
    for termino in terminos {
        let mut encontrados_termino = 0usize;
        for por_buyer in [true, false] {
            // Si el modo comprador ya trajo resultados, no repetir en b?squeda libre.
            if !por_buyer && encontrados_termino > 0 {
                break;
            }
            match barrer_paginas(client, termino, anio, max_paginas, por_buyer, &mut *on_pagina).await
            {
                Ok((encontrados, paginas)) => {
                    metricas.paginas_barridas += paginas;
                    // B?squeda libre puede traer otras entidades: filtrar.
                    let filtrados: Vec<ProcesoResumen> = if por_buyer {
                        encontrados
                    } else {
                        encontrados
                            .into_iter()
                            .filter(|p| {
                                let nombre = p.entidad.as_deref().unwrap_or("");
                                entidad_corresponde(nombre, ente_consulta, ruc_consulta, None)
                            })
                            .collect()
                    };
                    encontrados_termino += filtrados.len();
                    salida.extend(filtrados);
                }
                Err(_) => {
                    // Reintento ?nico ante 429/red transitorio.
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    match barrer_paginas(client, termino, anio, max_paginas, por_buyer, &mut *on_pagina).await
                    {
                        Ok((encontrados, paginas)) => {
                            metricas.paginas_barridas += paginas;
                            let filtrados: Vec<ProcesoResumen> = if por_buyer {
                                encontrados
                            } else {
                                encontrados
                                    .into_iter()
                                    .filter(|p| {
                                        let nombre = p.entidad.as_deref().unwrap_or("");
                                        entidad_corresponde(nombre, ente_consulta, ruc_consulta, None)
                                    })
                                    .collect()
                            };
                            encontrados_termino += filtrados.len();
                            salida.extend(filtrados);
                        }
                        Err(e) => metricas.advertencias.push(e),
                    }
                }
            }
        }
        // No cortar aqui: un termino (p. ej. RUC) puede traer solo parte; se
        // siguen probando variantes y se deduplica por ocid al final.
    }
}

/// Busca procesos ejecutados (adjudicados/contratados) por ente y rango de
/// fechas, construyendo el formato PAC ejecutado. Barrerá páginas de
/// `search_ocds` con `buyer=<ente>` (o búsqueda libre si no hay resultados)
/// y obtendrá el `record` de cada proceso EN PARALELO (acotado) para
/// extraer contratos, ítems y montos.
///
/// `max_paginas` limita el barrido por año para no agotar el presupuesto 429
/// del SERCOP. `on_evento` recibe el avance (búsqueda y resultados
/// parciales) para que la interfaz pueda mostrar progreso.
pub async fn buscar_pac_ejecutado_por_ente(
    client: &SercopClient,
    consulta: &BusquedaPacEjecutado,
    max_paginas: u32,
    mut on_evento: impl FnMut(EventoPac) + Send,
) -> Result<PacEjecutadoRespuesta, String> {
    use chrono::Datelike as _;

    let inicio = std::time::Instant::now();
    let mut metricas = PacMetricas {
        anios_consultados: Vec::new(),
        paginas_barridas: 0,
        procesos_encontrados: 0,
        procesos_consultados: 0,
        procesos_con_error: 0,
        contratos_leidos: 0,
        items_regulares: 0,
        items_catalogo: 0,
        items_infima: 0,
        monto_regular: 0.0,
        monto_catalogo: 0.0,
        monto_infima: 0.0,
        duracion_ms: 0,
        advertencias: Vec::new(),
    };

    let mut todas_paginas: Vec<ProcesoResumen> = Vec::new();

    // Años a barrer: el año elegido si se indicó; si no, los del rango de
    // fechas pedido (o el año actual sin rango).
    let anio_actual = chrono::Utc::now().year().max(0) as u32;
    let anio_de = |fecha: &Option<String>| {
        fecha
            .as_deref()
            .and_then(|f| f.get(..4))
            .and_then(|a| a.parse::<u32>().ok())
    };
    let (anio_desde, anio_hasta) = match consulta.anio.filter(|a| (2000..=2100).contains(a)) {
        Some(anio) => (anio, anio),
        None => {
            let desde = anio_de(&consulta.fecha_desde)
                .or_else(|| anio_de(&consulta.fecha_hasta))
                .unwrap_or(anio_actual);
            let hasta = anio_de(&consulta.fecha_hasta).unwrap_or(desde).max(desde);
            (desde, hasta)
        }
    };
    // Rango efectivo para filtrar: con año elegido, TODO ese año
    // (1 de enero a 31 de diciembre).
    let (fecha_desde_efectiva, fecha_hasta_efectiva): (Option<String>, Option<String>) =
        match consulta.anio.filter(|a| (2000..=2100).contains(a)) {
            Some(anio) => (
                Some(format!("{anio}-01-01")),
                Some(format!("{anio}-12-31")),
            ),
            None => (
                consulta
                    .fecha_desde
                    .clone()
                    .filter(|f| !f.trim().is_empty()),
                consulta
                    .fecha_hasta
                    .clone()
                    .filter(|f| !f.trim().is_empty()),
            ),
        };
    let ente_consulta = consulta.ente.trim().to_string();

    // Términos del ente: con/sin espacios y con/sin tildes (el SERCOP es
    // inconsistente al respecto). El nombre corto queda solo como último
    // recurso para no mezclar procesos de otros entes.
    let mut terminos: Vec<String> = Vec::new();
    if let Some(r) = consulta.ruc.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
        terminos.push(r.to_string());
    }
    // Nombre: solo variantes clave (original + sin espacios) para no disparar
    // N variantes x 2 modos x anios; la dedup por ocid cubre solapamientos.
    let limpio = ente_consulta.trim();
    if !limpio.is_empty() {
        terminos.push(limpio.to_string());
        let sin_espacios: String = limpio.split_whitespace().collect();
        if !sin_espacios.eq_ignore_ascii_case(limpio) && !terminos.contains(&sin_espacios) {
            terminos.push(sin_espacios);
        }
    }
    let termino_corto: Option<String> = {
        let palabras: Vec<&str> = ente_consulta.split_whitespace().collect();
        if palabras.len() > 4 {
            Some(palabras[..4].join(" "))
        } else {
            None
        }
    };

    // 1) Barrido de búsqueda por entidad, año por año, con las mismas
    // variantes que el resto de la app: cada término como comprador y como
    // texto libre. Se fusionan y deduplican por ocid antes de pedir
    // detalles (solo la información del proceso que aporta al PAC:
    // contratos, ítems, montos).
    for anio in anio_desde..=anio_hasta {
        metricas.anios_consultados.push(anio);
        let mut on_pagina = |pagina: u32, paginas_totales: Option<u32>| {
            on_evento(EventoPac::Pagina {
                anio,
                pagina,
                paginas_totales,
            });
        };
        barrer_ente(
            client,
            &terminos,
            &ente_consulta,
            consulta.ruc.as_deref(),
            anio,
            max_paginas,
            &mut on_pagina,
            &mut metricas,
            &mut todas_paginas,
        )
        .await;
    }
    // Nombre corto como complemento (algunos registros SERCOP solo coinciden
    // por nombre corto). Se fusiona y se filtra por entidad_corresponde.
    let mut cortos: Vec<ProcesoResumen> = Vec::new();
    if let Some(corto) = termino_corto {
        for anio in anio_desde..=anio_hasta {
            let mut on_pagina = |pagina: u32, paginas_totales: Option<u32>| {
                on_evento(EventoPac::Pagina {
                    anio,
                    pagina,
                    paginas_totales,
                });
            };
            barrer_ente(
                client,
                &[corto.clone()],
                &ente_consulta,
                consulta.ruc.as_deref(),
                anio,
                max_paginas,
                &mut on_pagina,
                &mut metricas,
                &mut cortos,
            )
            .await;
        }
    }

    // Deduplicar por ocid (un proceso puede aparecer en varios años o en
    // ambas variantes de búsqueda) y fusionar la variante corta.
    let mut vistos = std::collections::HashSet::new();
    todas_paginas.retain(|p| vistos.insert(p.ocid.clone()));
    let mut nuevos_cortos = 0usize;
    let mut cortos_ocids: std::collections::HashSet<String> = std::collections::HashSet::new();
    for p in cortos {
        if vistos.insert(p.ocid.clone()) {
            cortos_ocids.insert(p.ocid.clone());
            todas_paginas.push(p);
            nuevos_cortos += 1;
        }
    }
    if nuevos_cortos > 0 {
        metricas.advertencias.push(format!(
            "Se agregaron {nuevos_cortos} proceso(s) por el nombre corto del ente: revisa que pertenezcan a la entidad."
        ));
    }
    metricas.procesos_encontrados = todas_paginas.len() as u32;
    on_evento(EventoPac::Busqueda {
        anios: metricas.anios_consultados.clone(),
        paginas: metricas.paginas_barridas,
        procesos_encontrados: metricas.procesos_encontrados,
    });

    // 2) Filtros locales antes de pedir cada detalle. Con año elegido NO se
    // re-filtra por fecha: el barrido del API ya es por año y la fecha del
    // release puede caer en otro año (se perderían procesos válidos).
    let a_consultar: Vec<&ProcesoResumen> = todas_paginas
        .iter()
        .filter(|proceso| {
            consulta.anio.is_some()
                || dentro_de_rango_fecha(
                    proceso.fecha.as_deref(),
                    None,
                    fecha_desde_efectiva.as_deref(),
                    fecha_hasta_efectiva.as_deref(),
                )
        })
        .collect();

    // 3) Detalle de cada proceso EN PARALELO (acotado): construir el PAC.
    let mut entidades_map: std::collections::HashMap<String, PacEjecutadoEntidad> =
        std::collections::HashMap::new();

    // Certificaciones presupuestarias halladas en los procesos.
    let mut certificaciones: Vec<CertificacionPac> = Vec::new();

    // Segunda pasada: reintenta los detalles que fallaron por límites
    // transitorios del SERCOP (429/red).
    let mut pendientes: Vec<&ProcesoResumen> = a_consultar.clone();
    for pasada in 0..2 {
        if pendientes.is_empty() {
            break;
        }
        let mut fallidos: Vec<&ProcesoResumen> = Vec::new();
        for lote in pendientes.chunks(CONCURRENCIA_DETALLE) {
        let futuros = lote.iter().map(|proceso| consultar_detalle(client, proceso));
        for (proceso, resultado) in futures_util::future::join_all(futuros).await {
        let record = match resultado {
            Ok(o) => {
                metricas.procesos_consultados += 1;
                o
            }
            Err(_) => {
                if pasada == 0 {
                    fallidos.push(proceso);
                } else {
                    metricas.procesos_con_error += 1;
                }
                continue;
            }
        };

        let detalle = record.detalle;
        metricas.contratos_leidos += detalle.contratos.len() as u32;

        // Filtro por tipo con el DETALLE: el resumen de búsqueda a veces no
        // trae el tipo (p. ej. Licitación) y se perdería el proceso.
        if let Some(tp) = consulta.tipo_procedimiento.as_deref() {
            let actual = detalle
                .tipo_proceso
                .as_deref()
                .or(proceso.tipo_proceso.as_deref())
                .unwrap_or("");
            if !tipo_coincide(tp, actual) {
                continue;
            }
        }

        // Certificación presupuestaria: se guarda la que el proceso publique.
        for d in &detalle.documentos {
            let titulo = crate::sercop::sin_tildes(&d.titulo).to_lowercase();
            if titulo.contains("certific") && titulo.contains("presupuest") {
                if !certificaciones.iter().any(|c| c.url == d.url) {
                    certificaciones.push(CertificacionPac {
                        proceso: codigo_visible_pac(
                            detalle
                                .codigo_proceso
                                .as_deref()
                                .unwrap_or(proceso.ocid.as_str()),
                        ),
                        titulo: d.titulo.clone(),
                        url: d.url.clone(),
                    });
                }
            }
        }

        // Nota: el RUC de la consulta NO se usa para descartar procesos: el
        // SERCOP registra el mismo ente con RUC distinto o vacío en algunos
        // procesos y se perderían. Se muestra el que traiga el detalle.
        let ente = proceso
            .entidad
            .clone()
            .or_else(|| detalle.entidad.clone())
            .unwrap_or_else(|| "Sin ente".to_string());
        let ente_ruc = detalle.entidad_ruc.clone();
        // Los procesos de la variante de nombre corto se aceptan solo si la
        // entidad (RUC o nombre) corresponde al ente pedido: el nombre corto
        // también trae otros entes con el mismo comienzo.
        // Nota: no se filtra por nombre aqu? porque el barrido por comprador
        // ya delimita la entidad y el nombre en SERCOP puede variar. Los
        // resultados de b?squeda libre se filtran en barrer_ente.

        // Clasificación por el tipo de proceso (texto oficial): un mismo
        // método `direct` no puede ser catálogo e Ínfima Cuantía a la vez.
        let tipo_lc = proceso.tipo_proceso.as_deref().unwrap_or("").to_lowercase();
        let es_infima = tipo_lc.contains("infima") || tipo_lc.contains("ínfima");
        let es_catalogo = PacItemEjecutado::es_catalogo(
            proceso.metodo.clone(),
            proceso.tipo_proceso.clone(),
        );
        let seccion = if es_infima {
            SeccionPac::Infima
        } else if es_catalogo {
            SeccionPac::Catalogo
        } else {
            SeccionPac::Regular
        };

        // Ítems de los contratos del proceso.
        for contrato in &detalle.contratos {
            let monto_contrato = contrato.monto.or(detalle.monto_adjudicado);

            for item in &contrato.items {
                let cantidad = item.cantidad;
                let precio_unitario = item.precio_unitario;
                // Valor del ítem = cantidad × precio unitario. El monto del
                // contrato NO se replica en cada ítem (sumaría N veces).
                let valor_total = cantidad.zip(precio_unitario).map(|(c, p)| c * p);

                let item_pac = PacItemEjecutado {
                    nro: 0, // Se asignará al final.
                    partida_presupuestaria: None,
                    cpc: item.codigo_cpc.clone(),
                    tipo_compra: proceso.metodo.clone(),
                    tipo_regimen: None,
                    fondo_bid: None,
                    tipo_presupuesto: None,
                    tipo_producto: detalle
                        .categoria_principal
                        .clone()
                        .or_else(|| item.descripcion.clone()),
                    catalogo_electronico: PacItemEjecutado::es_catalogo(
                        proceso.metodo.clone(),
                        proceso.tipo_proceso.clone(),
                    ),
                    objeto_proceso: objeto_de_proceso(
                        &[detalle.titulo.as_deref(), proceso.titulo.as_deref(), item.descripcion.as_deref()],
                        detalle.codigo_proceso.as_deref().or(Some(proceso.ocid.as_str())),
                    ),
                    codigo_proceso: detalle
                        .codigo_proceso
                        .clone()
                        .or_else(|| Some(proceso.ocid.clone())),
                    procedimiento: proceso.tipo_proceso.clone(),
                    descripcion: item.descripcion.clone(),
                    cantidad,
                    unidad_medida: None,
                    costo_unitario: precio_unitario,
                    valor_total,
                    periodo: PacItemEjecutado::normalizar_fecha(
                        contrato
                            .fecha_firma
                            .as_deref()
                            .or(detalle.fecha_adjudicacion.as_deref())
                            .or(detalle.fecha_publicacion.as_deref()),
                    ),
                };

                acumular_item(
                    &mut entidades_map,
                    &ente,
                    ente_ruc.clone(),
                    item_pac,
                    valor_total.unwrap_or(0.0),
                    seccion,
                );
            }

            // Si el contrato no tiene ítems pero tiene monto, crear un ítem sintético.
            if contrato.items.is_empty() && monto_contrato.is_some() {
                let monto = monto_contrato.unwrap();
                let item_pac = PacItemEjecutado {
                    nro: 0,
                    partida_presupuestaria: None,
                    cpc: None,
                    tipo_compra: proceso.metodo.clone(),
                    tipo_regimen: None,
                    fondo_bid: None,
                    tipo_presupuesto: None,
                    tipo_producto: detalle.categoria_principal.clone(),
                    catalogo_electronico: PacItemEjecutado::es_catalogo(
                        proceso.metodo.clone(),
                        proceso.tipo_proceso.clone(),
                    ),
                    objeto_proceso: objeto_de_proceso(
                        &[detalle.titulo.as_deref(), proceso.titulo.as_deref()],
                        detalle.codigo_proceso.as_deref().or(Some(proceso.ocid.as_str())),
                    ),
                    codigo_proceso: detalle
                        .codigo_proceso
                        .clone()
                        .or_else(|| Some(proceso.ocid.clone())),
                    procedimiento: proceso.tipo_proceso.clone(),
                    descripcion: detalle.titulo.clone(),
                    cantidad: Some(1.0),
                    unidad_medida: None,
                    costo_unitario: Some(monto),
                    valor_total: Some(monto),
                    periodo: PacItemEjecutado::normalizar_fecha(
                        contrato
                            .fecha_firma
                            .as_deref()
                            .or(detalle.fecha_adjudicacion.as_deref())
                            .or(detalle.fecha_publicacion.as_deref()),
                    ),
                };
                acumular_item(
                    &mut entidades_map,
                    &ente,
                    ente_ruc.clone(),
                    item_pac,
                    monto,
                    seccion,
                );
            }
        }

        // Proceso adjudicado sin contratos: usar los ítems adjudicados o el
        // monto adjudicado, para no perder lo ejecutado.
        if detalle.contratos.is_empty() {
            if !detalle.items_adjudicados.is_empty() {
                for item in &detalle.items_adjudicados {
                    let cantidad = item.cantidad;
                    let precio_unitario = item.precio_unitario;
                    let valor_total = cantidad.zip(precio_unitario).map(|(c, p)| c * p);
                    let item_pac = PacItemEjecutado {
                        nro: 0,
                        partida_presupuestaria: None,
                        cpc: item.codigo_cpc.clone(),
                        tipo_compra: proceso.metodo.clone(),
                        tipo_regimen: None,
                        fondo_bid: None,
                        tipo_presupuesto: None,
                        tipo_producto: detalle
                            .categoria_principal
                            .clone()
                            .or_else(|| item.descripcion.clone()),
                        catalogo_electronico: PacItemEjecutado::es_catalogo(
                            proceso.metodo.clone(),
                            proceso.tipo_proceso.clone(),
                        ),
                        objeto_proceso: objeto_de_proceso(
                        &[detalle.titulo.as_deref(), proceso.titulo.as_deref(), item.descripcion.as_deref()],
                        detalle.codigo_proceso.as_deref().or(Some(proceso.ocid.as_str())),
                    ),
                    codigo_proceso: detalle
                        .codigo_proceso
                        .clone()
                        .or_else(|| Some(proceso.ocid.clone())),
                        procedimiento: proceso.tipo_proceso.clone(),
                        descripcion: item.descripcion.clone(),
                        cantidad,
                        unidad_medida: None,
                        costo_unitario: precio_unitario,
                        valor_total,
                        periodo: PacItemEjecutado::normalizar_fecha(
                            detalle.fecha_adjudicacion.as_deref(),
                        ),
                    };
                    acumular_item(
                        &mut entidades_map,
                        &ente,
                        ente_ruc.clone(),
                        item_pac,
                        valor_total.unwrap_or(0.0),
                        seccion,
                    );
                }
            } else if let Some(monto) = detalle.monto_adjudicado {
                let item_pac = PacItemEjecutado {
                    nro: 0,
                    partida_presupuestaria: None,
                    cpc: None,
                    tipo_compra: proceso.metodo.clone(),
                    tipo_regimen: None,
                    fondo_bid: None,
                    tipo_presupuesto: None,
                    tipo_producto: detalle.categoria_principal.clone(),
                    catalogo_electronico: PacItemEjecutado::es_catalogo(
                        proceso.metodo.clone(),
                        proceso.tipo_proceso.clone(),
                    ),
                    objeto_proceso: objeto_de_proceso(
                        &[detalle.titulo.as_deref(), proceso.titulo.as_deref()],
                        detalle.codigo_proceso.as_deref().or(Some(proceso.ocid.as_str())),
                    ),
                    codigo_proceso: detalle
                        .codigo_proceso
                        .clone()
                        .or_else(|| Some(proceso.ocid.clone())),
                    procedimiento: proceso.tipo_proceso.clone(),
                    descripcion: detalle.titulo.clone(),
                    cantidad: Some(1.0),
                    unidad_medida: None,
                    costo_unitario: Some(monto),
                    valor_total: Some(monto),
                    periodo: PacItemEjecutado::normalizar_fecha(
                        detalle.fecha_adjudicacion.as_deref(),
                    ),
                };
                acumular_item(
                    &mut entidades_map,
                    &ente,
                    ente_ruc.clone(),
                    item_pac,
                    monto,
                    seccion,
                );
            }
        }
        }
        // Avance visible: instantánea de lo encontrado hasta ahora.
        on_evento(EventoPac::Progreso {
            procesos_encontrados: metricas.procesos_encontrados,
            procesos_consultados: metricas.procesos_consultados,
            procesos_con_error: metricas.procesos_con_error,
            monto_regular: entidades_map.values().map(|e| e.total_ejecutado).sum(),
            monto_catalogo: entidades_map.values().map(|e| e.total_catalogo).sum(),
            monto_infima: entidades_map.values().map(|e| e.total_infima_cuantia).sum(),
            entidades: instantanea_entidades(&entidades_map),
        });
        }
        pendientes = fallidos;
    }

    // 3.1) Necesidades de Ínfima Cuantía del ente, atribuibles por RUC: el
    // código NIC lo contiene (NIC-<RUC>-año-…). Se incluyen en el apartado
    // de Ínfima Cuantía en CUALQUIER estado (en curso o finalizadas).
    // El listado IC de facturas NO se usa: el portal no lo filtra por
    // entidad (probado en vivo) y no sería atribuible.
    let ruc_ente: Option<String> = consulta
        .ruc
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .map(str::to_string)
        .or_else(|| entidades_map.values().find_map(|e| e.ruc.clone()));
    // Variantes NIC: por RUC (código NIC-<RUC>-) y por razón social del ente
    // (cubre NIC con otro RUC o entes cuyo detalle no trae RUC), cada una en
    // estado abierto y Finalizada: el listado SIN estado solo devuelve
    // «En Curso» (probado en vivo 2026-12).
    let mut vistos_nic: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut error_nic = false;
    let mut exitos_nic = 0usize;
    let mut necesidades: Vec<crate::soce::NecesidadSoce> = Vec::new();
    for consulta_nic in variantes_consulta_nic(ruc_ente.as_deref(), &ente_consulta) {
        let res_nic = match crate::soce::buscar_necesidades(&consulta_nic).await {
            Ok(filas) => Ok(filas),
            Err(_) => {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                crate::soce::buscar_necesidades(&consulta_nic).await
            }
        };
        match res_nic {
            Ok(filas) => {
                exitos_nic += 1;
                for n in filas {
                    if !vistos_nic.insert(n.codigo.clone()) {
                        continue;
                    }
                    let tipo =
                        crate::sercop::sin_tildes(n.tipo_necesidad.as_deref().unwrap_or(""))
                            .to_lowercase();
                    if !tipo.contains("infima") {
                        continue;
                    }
                    // Rango de años de la corrida: el año va en el código NIC.
                    if let Some(a) = anio_en_codigo_nic(&n.codigo) {
                        if a < anio_desde || a > anio_hasta {
                            continue;
                        }
                    }
                    necesidades.push(n);
                }
            }
            Err(_) => error_nic = true,
        }
    }
    // Orden estable para que la agrupaci?n/dedup no var?e entre corridas.
    necesidades.sort_by(|a, b| {
        a.codigo
            .cmp(&b.codigo)
            .then_with(|| a.descripcion.as_deref().unwrap_or("").cmp(b.descripcion.as_deref().unwrap_or("")))
    });
    // Una necesidad vuelta a publicar queda repetida: se conserva solo la
    // que tiene orden de compra (verificado en el detalle), con tope de
    // consultas. Sin verificación no se afirma nada.
    let mut grupos: Vec<(String, Vec<crate::soce::NecesidadSoce>)> = Vec::new();
    for n in necesidades {
        let clave = clave_nic(&n);
        match grupos.iter_mut().find(|(c, _)| *c == clave) {
            Some((_, grupo)) => grupo.push(n),
            None => grupos.push((clave, vec![n])),
        }
    }
    let mut consultas_oc = 0usize;
    let mut consultas_valor = 0usize;
    let max_oc = consulta
        .max_ordenes_compra
        .map(|v| v as usize)
        .unwrap_or(MAX_CONSULTAS_OC);
    let max_valor = consulta
        .max_valores_oc
        .map(|v| v as usize)
        .unwrap_or(MAX_CONSULTAS_VALOR);
    for (_, mut grupo) in grupos {
        grupo.sort_by_key(|n| std::cmp::Reverse(secuencia_nic(&n.codigo)));
        // Se verifica la OC de TODA necesidad (no solo de las repetidas):
        // su valor es el único monto real de la ínfima. Con tope de
        // consultas por corrida.
        let (n, con_oc, oc_docs) =
            elegir_nic_no_repetida(&grupo, &mut consultas_oc, max_oc).await;
        // Valor de la OC: se descarga su documento y se busca el total
        // (best-effort, con tope: un PDF escaneado no aporta texto).
        let mut valor_oc: Option<f64> = None;
        if con_oc == Some(true) {
            for d in oc_docs.iter().take(2) {
                if consultas_valor >= max_valor {
                    break;
                }
                consultas_valor += 1;
                if let Ok(bytes) = crate::soce::descargar_bytes(&d.url).await {
                    if let Some(ext) = crate::explorador::extension_detectada(&bytes) {
                        if let Ok(t) = crate::analisis::extraer_texto_bytes_seguro(&bytes, ext)
                        {
                            valor_oc = valor_de_orden_compra(&t);
                        }
                    }
                }
            }
        }
        let sufijo = match con_oc {
            Some(true) => match valor_oc {
                Some(v) => format!(" · Con orden de compra (${v:.2})"),
                None => " · Con orden de compra".to_string(),
            },
            Some(false) if grupo.len() > 1 => " · Sin orden de compra (repetida)".to_string(),
            Some(false) => " · Sin orden de compra".to_string(),
            None => String::new(),
        };
        let item = PacItemEjecutado {
            nro: 0,
            partida_presupuestaria: None,
            cpc: None,
            tipo_compra: Some("direct".to_string()),
            tipo_regimen: None,
            fondo_bid: None,
            tipo_presupuesto: None,
            tipo_producto: n.tipo_necesidad.clone(),
            catalogo_electronico: false,
            objeto_proceso: n.descripcion.clone(),
            codigo_proceso: Some(n.codigo.clone()),
            procedimiento: Some("Ínfima Cuantía (SOCE NIC)".to_string()),
            descripcion: Some(format!(
                "{} · {}{}{}",
                n.codigo,
                n.descripcion.clone().unwrap_or_default(),
                n.estado
                    .as_deref()
                    .map(|e| format!(" · {e}"))
                    .unwrap_or_default(),
                sufijo
            )),
            cantidad: None,
            unidad_medida: None,
            costo_unitario: None,
            valor_total: valor_oc,
            periodo: n.fecha_publicacion.clone(),
        };
        acumular_item(
            &mut entidades_map,
            &ente_consulta,
            ruc_ente.clone(),
            item,
            valor_oc.unwrap_or(0.0),
            SeccionPac::Infima,
        );
    }
    if error_nic && exitos_nic == 0 {
        metricas.advertencias.push(
            "No se pudieron cargar las necesidades de Ínfima Cuantía del SOCE (NIC); el PAC puede estar incompleto."
                .to_string(),
        );
    }

    // 3.2) Catálogo Electrónico del portal: se completan las órdenes que el
    // API del SERCOP no lista (con su objeto resumido), deduplicando por
    // código CE. Mejor esfuerzo: un fallo del portal añade advertencia.
    let mut catalogo_ordenes: Vec<crate::catalogo::OrdenCompraCe> = Vec::new();
    for anio in anio_desde..=anio_hasta.min(anio_desde.saturating_add(7)) {
        let codigos_api: Vec<String> = entidades_map
            .values()
            .flat_map(|e| e.items_catalogo.iter())
            .filter_map(|i| i.codigo_proceso.clone())
            .collect();
        match crate::catalogo::ordenes_complementarias(
            &ente_consulta,
            ruc_ente.as_deref(),
            anio as i32,
            &codigos_api,
        )
        .await
        {
            Ok(complemento) => {
                on_evento(EventoPac::Catalogo {
                    anio,
                    ordenes: complemento.ordenes.len() as u32,
                });
                for o in &complemento.ordenes {
                    let item = PacItemEjecutado {
                        nro: 0,
                        partida_presupuestaria: None,
                        cpc: None,
                        tipo_compra: Some("direct".to_string()),
                        tipo_regimen: None,
                        fondo_bid: None,
                        tipo_presupuesto: None,
                        tipo_producto: Some(o.tipo_catalogo.clone()),
                        catalogo_electronico: true,
                        objeto_proceso: o.objeto.clone(),
                        codigo_proceso: Some(o.codigo.clone()),
                        procedimiento: Some(format!("Catálogo Electrónico · {}", o.tipo_catalogo)),
                        descripcion: Some(descripcion_pac(Some(&o.codigo), o.objeto.as_deref())),
                        cantidad: Some(1.0),
                        unidad_medida: None,
                        costo_unitario: o.monto,
                        valor_total: o.monto,
                        periodo: PacItemEjecutado::normalizar_fecha(Some(&o.fecha_emision)),
                    };
                    acumular_item(
                        &mut entidades_map,
                        &ente_consulta,
                        ruc_ente.clone(),
                        item,
                        o.monto.unwrap_or(0.0),
                        SeccionPac::Catalogo,
                    );
                }
                catalogo_ordenes.extend(complemento.ordenes);
            }
            Err(e) => metricas
                .advertencias
                .push(format!("Catálogo Electrónico {anio}: {}", e.mensaje)),
        }
    }

    // 4) Asignar números correlativos y construir vectores finales.
    let entidades = instantanea_entidades(&entidades_map);

    // Totales derivados SOLO de las entidades: una única fuente de verdad
    // (sin sumar dos veces lo ya acumulado por ítem).
    let total_general: f64 = entidades.iter().map(|e| e.total_ejecutado).sum();
    let total_catalogo: f64 = entidades.iter().map(|e| e.total_catalogo).sum();
    let total_infima: f64 = entidades.iter().map(|e| e.total_infima_cuantia).sum();

    // 5) Métricas finales y advertencias legibles.
    metricas.items_regulares = entidades.iter().map(|e| e.total_items).sum();
    metricas.items_catalogo = entidades.iter().map(|e| e.total_items_catalogo).sum();
    metricas.items_infima = entidades.iter().map(|e| e.total_items_infima).sum();
    metricas.monto_regular = total_general;
    metricas.monto_catalogo = total_catalogo;
    metricas.monto_infima = total_infima;
    if metricas.procesos_encontrados == 0 {
        metricas.advertencias.push(
            "La búsqueda no devolvió procesos para ese ente. Prueba con el RUC o con el nombre exacto registrado en el SERCOP.".to_string(),
        );
    }
    if metricas.procesos_con_error > 0 {
        metricas.advertencias.push(format!(
            "{} proceso(s) no se pudieron consultar (red o límite del SERCOP); el PAC puede estar incompleto.",
            metricas.procesos_con_error
        ));
    }
    if metricas.items_regulares + metricas.items_catalogo + metricas.items_infima == 0
        && metricas.procesos_consultados > 0
    {
        metricas.advertencias.push(
            "Se consultaron procesos pero ninguno trajo ítems o montos legibles; revisa el rango de fechas o el RUC.".to_string(),
        );
    }
    if metricas.procesos_encontrados > 0 && a_consultar.is_empty() {
        metricas.advertencias.push(
            "Todos los procesos quedaron fuera por los filtros locales (fechas, tipo o RUC).".to_string(),
        );
    }
    metricas.duracion_ms = inicio.elapsed().as_millis() as u64;

    // 6) Avance del PAC: ejecutado (regular + catálogo + ínfima) vs. planificado.
    let cumplimiento = consulta.monto_planificado.filter(|m| *m > 0.0).map(|planificado| {
        let ejecutado = total_general + total_catalogo + total_infima;
        CumplimientoPac {
            ente: consulta.ente.trim().to_string(),
            planificado: Some(planificado),
            ejecutado,
            porcentaje_cumplimiento: Some(ejecutado / planificado * 100.0),
            items_planificados: 0,
            items_ejecutados: metricas.items_regulares
                + metricas.items_catalogo
                + metricas.items_infima,
        }
    });

    Ok(PacEjecutadoRespuesta {
        entidades,
        total_general,
        total_catalogo,
        total_infima_cuantia: total_infima,
        fecha_desde: fecha_desde_efectiva.clone(),
        fecha_hasta: fecha_hasta_efectiva.clone(),
        metricas,
        cumplimiento,
        certificaciones,
        catalogo: catalogo_ordenes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objeto_del_proceso_descarta_codigos() {
        assert_eq!(
            objeto_de_proceso(
                &[Some("SIE-GADGPA-2026-001-2038476")],
                Some("SIE-GADGPA-2026-001-2038476")
            ),
            None
        );
        assert_eq!(objeto_de_proceso(&[Some("CE-20260003143378")], None), None);
        assert_eq!(
            objeto_de_proceso(
                &[Some("Adquisición de equipos de cómputo")],
                Some("SIE-1")
            ),
            Some("Adquisición de equipos de cómputo".to_string())
        );
        // Si el primer título es el código, se usa el siguiente.
        assert_eq!(
            objeto_de_proceso(&[Some("SIE-1"), Some("Adquisición de equipos")], Some("SIE-1")),
            Some("Adquisición de equipos".to_string())
        );
    }

    #[test]
    fn busqueda_pac_sin_topos_de_oc_deserializa_con_defectos() {
        let json = r#"{"ente":"X","ruc":null,"fecha_desde":null,"fecha_hasta":null,"tipo_procedimiento":null}"#;
        let consulta: BusquedaPacEjecutado = serde_json::from_str(json).unwrap();
        assert_eq!(consulta.max_ordenes_compra, None);
        assert_eq!(consulta.max_valores_oc, None);
        // Los topes llegan del frontend cuando se indican.
        let json2 = r#"{"ente":"X","ruc":null,"fecha_desde":null,"fecha_hasta":null,"tipo_procedimiento":null,"max_ordenes_compra":100,"max_valores_oc":50}"#;
        let consulta2: BusquedaPacEjecutado = serde_json::from_str(json2).unwrap();
        assert_eq!(consulta2.max_ordenes_compra, Some(100));
        assert_eq!(consulta2.max_valores_oc, Some(50));
    }

    #[test]
    fn entidad_corresponde_por_ruc_nombre_y_concatenado() {
        let objetivo = "EMPRESA PUBLICA MUNICIPAL DE SERVICIOS DE RASTRO Y PLAZAS DE GANADO EMURPLAG EP";
        let propia = "EMPRESA PUBLICA MUNICIPAL DE SERVICIOS DE RASTRO Y PLAZAS DE GANADO EMURPLAG EP";
        let ajena = "EMPRESA PUBLICA MUNICIPAL DE PARQUES, AREAS VERDES Y ESPACIOS PUBLICOS DE GUAYAQUIL";
        assert!(entidad_corresponde(propia, objetivo, None, None));
        assert!(!entidad_corresponde(ajena, objetivo, None, None));
        // El RUC manda aunque el nombre esté registrado distinto.
        assert!(entidad_corresponde(
            "OTRA GRAFIA",
            objetivo,
            Some("0160048390001"),
            Some("0160048390001")
        ));
        assert!(!entidad_corresponde(
            ajena,
            objetivo,
            Some("0160048390001"),
            Some("0998610397001")
        ));
        // Nombre concatenado sin espacios (como lo escribe el usuario).
        let concatenado = "EMPRESAPUBLICAMUNICIPALDESERVICIOSDERASTROYPLAZASDEGANADO";
        assert!(entidad_corresponde(propia, concatenado, None, None));
        assert!(!entidad_corresponde(ajena, concatenado, None, None));
    }

    #[test]
    fn montos_de_orden_de_compra_parsean_formatos() {
        // Separadores de miles/decimales en ambas convenciones.
        assert_eq!(parsear_monto("$1.234,56"), Some(1234.56));
        assert_eq!(parsear_monto("1,234.56"), Some(1234.56));
        assert_eq!(parsear_monto("500.00"), Some(500.0));
        assert_eq!(parsear_monto("1.234"), Some(1234.0));
        assert_eq!(parsear_monto("12,50"), Some(12.5));
        assert_eq!(parsear_monto("abc"), None);
        // El total del documento manda sobre otros números.
        let oc = "ORDEN DE COMPRA No. 001-2026\n\
                  Cantidad: 864 kg a 1,50 = 1.296,00\n\
                  VALOR TOTAL: $ 1.296,00";
        assert_eq!(valor_de_orden_compra(oc), Some(1296.0));
        assert_eq!(valor_de_orden_compra("documento sin montos"), None);
    }

    #[test]
    fn documento_de_orden_de_compra_por_titulo_o_descripcion() {
        // Título estable del grupo con la descripción de hoy.
        assert!(es_documento_orden_compra(
            "ARCHIVO QUE CORRESPONDE A LA ORDEN DE COMPRA EMITIDA",
            Some("ORDEN DE COMPRA LEGALIZADA")
        ));
        // La descripción de la fila puede cambiar: manda el título.
        assert!(es_documento_orden_compra(
            "ARCHIVO QUE CORRESPONDE A LA ORDEN DE COMPRA EMITIDA",
            Some("OC EMITIDA 2026")
        ));
        // Variantes de la descripción sin el título.
        assert!(es_documento_orden_compra(
            "Documento",
            Some("orden de compra emitida")
        ));
        assert!(!es_documento_orden_compra(
            "CONTRATO SUSCRITO",
            Some("contrato firmado")
        ));
    }

    #[test]
    fn clave_y_secuencia_nic_para_duplicados() {
        let base = crate::soce::NecesidadSoce {
            codigo: "NIC-0160048390001-2026-00072".to_string(),
            tipo_necesidad: Some("Ínfimas Cuantías".to_string()),
            fecha_publicacion: None,
            provincia: None,
            canton: None,
            descripcion: Some("Compra  de INSUMOS".to_string()),
            estado: None,
            fecha_limite_proformas: None,
            entidad: None,
            direccion_entrega: None,
            contacto: None,
            url_detalle: None,
        };
        let repetida = crate::soce::NecesidadSoce {
            codigo: "NIC-0160048390001-2026-00045".to_string(),
            descripcion: Some("compra de insumos".to_string()),
            ..base.clone()
        };
        // Misma clave pese a mayúsculas/espacios/tildes; distinta si cambia el objeto.
        assert_eq!(clave_nic(&base), clave_nic(&repetida));
        let otra = crate::soce::NecesidadSoce {
            descripcion: Some("Compra de otros bienes".to_string()),
            ..base.clone()
        };
        assert_ne!(clave_nic(&base), clave_nic(&otra));
        // La secuencia final ordena la republicación más reciente primero.
        assert_eq!(secuencia_nic(&base.codigo), 72);
        assert_eq!(secuencia_nic(&repetida.codigo), 45);
        assert_eq!(secuencia_nic("sin-secuencia"), 0);
    }

    #[test]
    fn anio_en_codigo_nic_del_tercer_segmento() {
        assert_eq!(anio_en_codigo_nic("NIC-0160048390001-2026-00072"), Some(2026));
        assert_eq!(anio_en_codigo_nic("NIC-0160048390001-2025-00001"), Some(2025));
        assert_eq!(anio_en_codigo_nic("NIC-0160048390001"), None);
        assert_eq!(anio_en_codigo_nic("sin-anio-valido-9"), None);
    }

    #[test]
    fn tipo_coincide_tolera_plurales_y_no_descarta_desconocidos() {
        assert!(tipo_coincide("Licitación", "Licitación de Obra"));
        assert!(tipo_coincide(
            "Procedimientos Especiales",
            "Procedimiento Especial"
        ));
        assert!(tipo_coincide("Régimen Especial", "Regimen Especial"));
        assert!(tipo_coincide("Subasta Inversa Electrónica", "Subasta Inversa Electrónica"));
        // Tipo desconocido: se conserva el proceso.
        assert!(tipo_coincide("Licitación", ""));
        // Tipo distinto: se filtra.
        assert!(!tipo_coincide("Licitación", "Subasta Inversa Electrónica"));
    }

    #[test]
    fn variantes_nic_por_ruc_y_por_ente_en_ambos_estados() {
        let con_ruc = variantes_consulta_nic(Some("0160048390001"), "EMPRESA PÚBLICA X");
        // Código por RUC en ambos estados.
        for estado in [None, Some("Finalizada")] {
            assert!(con_ruc
                .iter()
                .any(|c| c.texto.as_deref() == Some("NIC-0160048390001-")
                    && c.estado.as_deref() == estado));
        }
        // Entidad con las variantes de espacios y tildes, en ambos estados.
        for estado in [None, Some("Finalizada")] {
            for nombre in ["EMPRESA PÚBLICA X", "EMPRESAPÚBLICAX", "EMPRESA PUBLICA X"] {
                assert!(
                    con_ruc.iter().any(|c| c.entidad.as_deref() == Some(nombre)
                        && c.estado.as_deref() == estado),
                    "falta {nombre} en {estado:?}"
                );
            }
        }
        // Sin RUC: igual se busca por razón social (el listado filtra por empresa).
        let sin_ruc = variantes_consulta_nic(None, "EMPRESA X");
        assert!(sin_ruc.iter().all(|c| c.texto.is_none()));
        assert!(sin_ruc.iter().any(|c| c.entidad.as_deref() == Some("EMPRESAX")));
        // Sin RUC ni ente: nada que buscar (no toca la red).
        assert!(variantes_consulta_nic(None, "  ").is_empty());
    }

    #[test]
    fn codigo_visible_quita_prefijo_y_sufijo_interno_sin_recortar_el_consecutivo() {
        assert_eq!(
            codigo_visible_pac("ocds-5wno2w-LICO-EMURPLAG-2026-00002-282237"),
            "LICO-EMURPLAG-2026-00002"
        );
        // El consecutivo del proceso (`00002`, 5 dígitos) NO es sufijo interno.
        assert_eq!(
            codigo_visible_pac("ocds-5wno2w-LICO-EMURPLAG-2026-00002"),
            "LICO-EMURPLAG-2026-00002"
        );
        assert_eq!(
            codigo_visible_pac("SIE-GADCM-2025-005-21126"),
            "SIE-GADCM-2025-005"
        );
        assert_eq!(
            codigo_visible_pac("SIE-HPDA-2025-026-2728"),
            "SIE-HPDA-2025-026"
        );
        // CE: solo `CE-<dígitos>`, sin sufijo de solicompra.
        assert_eq!(
            codigo_visible_pac("ocds-5wno2w-CE-20260003014667-282237"),
            "CE-20260003014667"
        );
        assert_eq!(codigo_visible_pac("CE-20260002969199-2455"), "CE-20260002969199");
        // NIC intacto.
        assert_eq!(
            codigo_visible_pac("NIC-1792094429001-2026-000001"),
            "NIC-1792094429001-2026-000001"
        );
        // Código puramente numérico no se recorta.
        assert_eq!(codigo_visible_pac("479937"), "479937");
    }

    #[test]
    fn descripcion_del_item_compone_codigo_visible_y_objeto() {
        assert_eq!(
            descripcion_pac(
                Some("ocds-5wno2w-LICO-EMURPLAG-2026-00002-282237"),
                Some("Adquisición de equipos de cómputo")
            ),
            "LICO-EMURPLAG-2026-00002 · Adquisición de equipos de cómputo"
        );
        assert_eq!(
            descripcion_pac(Some("ce-20260003014667-282237"), Some("Impresora láser")),
            "CE-20260003014667 · Impresora láser"
        );
        assert_eq!(
            descripcion_pac(Some("LICO-EMURPLAG-2026-00002"), None),
            "LICO-EMURPLAG-2026-00002"
        );
        assert_eq!(descripcion_pac(None, Some("Solo objeto")), "Solo objeto");
        assert_eq!(descripcion_pac(None, None), "");
    }

    #[test]
    fn tres_secciones_del_pac_son_disjuntas_y_numeradas() {
        let mut mapa = std::collections::HashMap::new();
        let item = |codigo: &str, valor: f64| PacItemEjecutado {
            nro: 0,
            partida_presupuestaria: None,
            cpc: None,
            tipo_compra: None,
            tipo_regimen: None,
            fondo_bid: None,
            tipo_presupuesto: None,
            tipo_producto: None,
            catalogo_electronico: false,
            objeto_proceso: None,
            codigo_proceso: Some(codigo.to_string()),
            procedimiento: None,
            descripcion: Some(descripcion_pac(Some(codigo), Some("Objeto"))),
            cantidad: None,
            unidad_medida: None,
            costo_unitario: None,
            valor_total: Some(valor),
            periodo: None,
        };
        acumular_item(
            &mut mapa,
            "ENTE X",
            None,
            item("LICO-X-2026-001-282237", 100.0),
            100.0,
            SeccionPac::Regular,
        );
        acumular_item(
            &mut mapa,
            "ENTE X",
            None,
            item("CE-20260003014667", 50.0),
            50.0,
            SeccionPac::Regular,
        );
        acumular_item(
            &mut mapa,
            "ENTE X",
            None,
            item("NIC-123-2026-001", 25.0),
            25.0,
            SeccionPac::Infima,
        );
        let entidades = instantanea_entidades(&mapa);
        let e = &entidades[0];
        assert_eq!(e.total_items, 1);
        assert_eq!(e.total_items_catalogo, 1);
        assert_eq!(e.total_items_infima, 1);
        assert_eq!(e.total_ejecutado, 100.0);
        assert_eq!(e.total_catalogo, 50.0);
        assert_eq!(e.total_infima_cuantia, 25.0);
        assert_eq!(e.items[0].nro, 1);
        assert_eq!(e.items_catalogo[0].nro, 1);
        assert_eq!(e.items_infima_cuantia[0].nro, 1);
        assert_eq!(
            e.items[0].descripcion.as_deref(),
            Some("LICO-X-2026-001 · Objeto")
        );
    }

    #[test]
    fn evento_catalogo_y_campo_catalogo_se_serializan() {
        let ev = EventoPac::Catalogo {
            anio: 2026,
            ordenes: 7,
        };
        let json = serde_json::to_value(&ev).unwrap();
        assert_eq!(json["tipo"], "catalogo");
        assert_eq!(json["anio"], 2026);
        assert_eq!(json["ordenes"], 7);
    }

    #[test]
    fn terminos_ente_cubre_espacios_y_tildes() {
        let t = terminos_ente("EMPRESA PÚBLICA MUNICIPAL");
        assert!(t.contains(&"EMPRESA PÚBLICA MUNICIPAL".to_string()), "{t:?}");
        assert!(t.contains(&"EMPRESAPÚBLICAMUNICIPAL".to_string()), "{t:?}");
        assert!(t.contains(&"EMPRESA PUBLICA MUNICIPAL".to_string()), "{t:?}");
        assert!(t.contains(&"EMPRESAPUBLICAMUNICIPAL".to_string()), "{t:?}");
        assert!(terminos_ente("   ").is_empty());
    }
}
