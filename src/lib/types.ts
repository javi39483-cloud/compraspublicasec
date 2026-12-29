/**
 * Tipos espejo del JSON que serializa el backend Rust (serde).
 *
 * Los nombres de campo se copian EXACTAMENTE como los serializa Rust:
 * snake_case (`monto_usd`, `fecha_fin`, `cpc_codes`, `desde_cache`,
 * `guardada_en`, `entidad_ruc`, ...). No se camelCasean: son el contrato
 * wire con Tauri, no estilo JS.
 */

/** Parámetros de búsqueda `{ year, page?, search?, buyer?, supplier?, tipo?, metodo? }`. */
export interface SearchParams {
  year: number;
  page?: number | null;
  search?: string | null;
  buyer?: string | null;
  supplier?: string | null;
  tipo?: string | null;
  /** Código OCP de método (`method`), p. ej. `"direct"` para ínfimas. */
  metodo?: string | null;
}

/** Resumen de un proceso tal como lo devuelve la búsqueda SERCOP. */
export interface ProcesoResumen {
  ocid: string;
  titulo: string | null;
  entidad: string | null;
  metodo: string | null;
  tipo_proceso: string | null;
  estado: string | null;
  monto_usd: number | null;
  fecha_fin: string | null;
  cpc_codes: string[];
  /** Proveedor adjudicatario (`suppliers`), si la búsqueda lo trae. */
  proveedor: string | null;
  /** Fecha del proceso (`date`), si la búsqueda la trae. */
  fecha: string | null;
  /** Provincia (`region`), si la búsqueda la trae. */
  provincia: string | null;
  /** Cantón (`locality`), si la búsqueda la trae. */
  canton: string | null;
  /** Textos de producto de la fila (`description`/ítems de la búsqueda), para coincidencia por palabra clave en cliente. */
  productos: string[];
}

/** Una página de resultados de búsqueda. */
export interface ProcesoPagina {
  procesos: ProcesoResumen[];
  pagina: number;
  /** Total oficial de resultados, si el payload lo trae. */
  total: number | null;
  /** Total oficial de páginas, si el payload lo trae. */
  paginas: number | null;
}

/** Favorito local (snapshot) de la vista Ínfimas. */
export interface Favorite {
  ocid: string;
  titulo: string | null;
  entidad: string | null;
  monto_usd: number | null;
  fecha: string | null;
  tipo_proceso: string | null;
  creado_en: string;
}

/** Resultado de una búsqueda, con procedencia del dato. */
export interface SearchOutcome {
  pagina: ProcesoPagina;
  desde_cache: boolean;
  obsoleto: boolean;
  guardada_en: string | null;
}

/** Ítem (línea) de un proceso en el detalle. */
export interface ItemProceso {
  /** `items[].id` OCDS si lo trae (clave de cruce pliego↔contrato). */
  id: string | null;
  codigo_cpc: string | null;
  descripcion: string | null;
  cantidad: number | null;
  /** Unidad OCDS (`unit.name`), si el ítem la trae. */
  unidad?: string | null;
  precio_unitario: number | null;
}

/** Documento de un proceso (`documents[]` OCDS, si el record lo trae). */
export interface DocumentoProceso {
  titulo: string;
  url: string;
  formato: string | null;
  fecha: string | null;
}

/** Documento anexado en el SOCE (pestaña pública «Documentos Anexos»), espejo de `DocumentoSorce` Rust. */
export interface DocumentoSorce {
  nombre: string;
  categoria: string | null;
  fecha: string | null;
  subido_por: string | null;
  razon_social: string | null;
  url: string;
}

/** Archivo relacionado a una pregunta del SOCE, espejo de `ArchivoPregunta` Rust. */
export interface ArchivoPregunta {
  nombre: string;
  url: string | null;
}

/** Pregunta/respuesta pública del SOCE, espejo de `PreguntaRespuesta` Rust. */
export interface PreguntaRespuesta {
  pregunta: string;
  respuesta: string | null;
  fecha_pregunta: string | null;
  fecha_respuesta: string | null;
  archivos: ArchivoPregunta[];
}

/** Necesidad de contratación (NIC) del listado público NCO del SOCE, espejo de `NecesidadSoce` Rust. */
export interface NecesidadSoce {
  codigo: string;
  tipo_necesidad: string | null;
  fecha_publicacion: string | null;
  provincia: string | null;
  canton: string | null;
  descripcion: string | null;
  estado: string | null;
  fecha_limite_proformas: string | null;
  entidad: string | null;
  direccion_entrega: string | null;
  contacto: string | null;
  /** URL pública del detalle de la necesidad (`NCORegistroDetalle.cpe`), si el listado la trae. */
  url_detalle: string | null;
}

/** Ínfima cuantía registrada en el buscador público IC del SOCE, espejo de `InfimaSoce` Rust (claves cortas de la respuesta mapeadas). */
export interface InfimaSoce {
  numero_factura: string | null;
  fecha_factura: string | null;
  cpc: string | null;
  descripcion_cpc: string | null;
  razon_social: string | null;
  objeto_compra: string | null;
  cantidad: number | null;
  costo_unitario: number | null;
  valor: number | null;
  justificativo: string | null;
  tipo_compra: string | null;
  responsable: string | null;
}

/** Producto de la pestaña 3 del SOCE, espejo de `ProductoSoce` Rust. */
export interface ProductoSoce {
  lote: string | null;
  cpc: string | null;
  descripcion: string | null;
  cantidad: number | null;
  unidad: string | null;
  precio_unitario: number | null;
  subtotal: number | null;
}

/** Ficha mínima de la pestaña 1 del SOCE, espejo de `FichaSoce` Rust. */
export interface FichaSoce {
  estado: string | null;
  presupuesto_referencial: number | null;
}

/** Criterios de búsqueda NIC (argumento del comando `buscar_necesidades_soce`). */
export interface BusquedaNecesidadSoce {
  texto: string | null;
  entidad: string | null;
  provincia: string | null;
  canton: string | null;
  estado: string | null;
}

/** Criterios de búsqueda IC (argumento del comando `buscar_infimas_soce`). */
export interface BusquedaInfimaSoce {
  factura: string | null;
  cpc: string | null;
  objeto: string | null;
  /** Valor del select de tipo de compra (`""`/null = TODOS). */
  tipo_compra: string | null;
}

/** Criterios de búsqueda PAC ejecutado por ente. */
export interface BusquedaPacEjecutado {
  /** Nombre o RUC del ente (se busca como comprador en el SERCOP). */
  ente: string;
  /** RUC del ente para afinar la búsqueda (opcional). */
  ruc: string | null;
  /** Fecha desde (YYYY-MM-DD). Si no se indica, todo lo disponible. */
  fecha_desde: string | null;
  /** Fecha hasta (YYYY-MM-DD). */
  fecha_hasta: string | null;
  /** Tipo de procedimiento para filtrar (opcional). */
  tipo_procedimiento: string | null;
  /** Año del SERCOP a consultar (si se indica, manda sobre las fechas). */
  anio?: number | null;
  /** Monto planificado del PAC del ente (opcional) para medir el avance. */
  monto_planificado?: number | null;
  /** Tope de detalles NIC para verificar la orden de compra (defecto 60). */
  max_ordenes_compra?: number | null;
  /** Tope de documentos de OC descargados para extraer su valor (defecto 30). */
  max_valores_oc?: number | null;
}

/** CAPTCHA del Catálogo Electrónico pendiente de resolver por la persona. */
export interface CaptchaCe {
  token: string;
  imagen_png_base64: string;
}

/** Criterios de la consulta de órdenes de catálogo (un período). */
export interface BusquedaOrdenesCe {
  entidad?: string | null;
  ruc?: string | null;
  estado?: string | null;
  tipo?: string | null;
  codigo?: string | null;
  desde: string;
  hasta: string;
}

/** Una orden de compra del Catálogo Electrónico. */
/** Entidad del catálogo electrónico (autocompletado). */
export interface EntidadCe {
  id_entidad: string;
  rs_entidad: string;
  ruc_entidad: string | null;
}

export interface OrdenCompraCe {
  codigo: string;
  entidad: string;
  ruc_entidad: string | null;
  tipo_catalogo: string;
  estado: string;
  proveedor: string;
  ruc_proveedor: string | null;
  monto: number | null;
  fecha_emision: string;
  /** Id interno de la orden en el portal (para su detalle público). */
  oc_id?: string | null;
  /** Tipo de catálogo interno (para su detalle público). */
  t_catalogo?: string | null;
  /** Objeto de contratación (descripción del producto, del detalle). */
  objeto?: string | null;
}

/** Órdenes de catálogo complementarias al API de compras públicas. */
export interface ComplementoCatalogoCe {
  /** Órdenes que no aparecen en el API (con su objeto de contratación). */
  ordenes: OrdenCompraCe[];
  /** Órdenes que ya aparecían en el API y se omitieron. */
  omitidas: number;
}

/** Un ítem del detalle público de una orden de compra. */
export interface ItemOrdenCe {
  cpc: string | null;
  descripcion: string;
  cantidad: number | null;
  valor_unitario: number | null;
  descuento: number | null;
  subtotal: number | null;
  impuesto: string | null;
  valor_total: number | null;
}

/** Detalle público de una orden de compra del catálogo (sin CAPTCHA). */
export interface DetalleOrdenCe {
  oc_id: string;
  t_catalogo: string;
  codigo: string | null;
  estado: string | null;
  fecha_emision: string | null;
  entidad: string | null;
  ruc_entidad: string | null;
  proveedor: string | null;
  ruc_proveedor: string | null;
  nombre_comercial: string | null;
  items: ItemOrdenCe[];
  subtotal: number | null;
  iva: number | null;
  total: number | null;
  numero_items: number | null;
}

/** Una fila del PAC ejecutado: un proceso/contrato desglosado. */
export interface PacItemEjecutado {
  nro: number;
  partida_presupuestaria: string | null;
  cpc: string | null;
  tipo_compra: string | null;
  tipo_regimen: string | null;
  fondo_bid: string | null;
  tipo_presupuesto: string | null;
  tipo_producto: string | null;
  /** Objeto de la contratación del proceso (título oficial). */
  objeto_proceso?: string | null;
  /** Código del proceso/necesidad del ítem (OCID o NIC). */
  codigo_proceso?: string | null;
  catalogo_electronico: boolean;
  procedimiento: string | null;
  descripcion: string | null;
  cantidad: number | null;
  unidad_medida: string | null;
  costo_unitario: number | null;
  valor_total: number | null;
  periodo: string | null;
}

/** Ejecución del PAC de un ente en el rango de fechas. */
export interface PacEjecutadoEntidad {
  ente: string;
  ruc: string | null;
  items: PacItemEjecutado[];
  /** Ítems de Catálogo Electrónico (apartado propio). */
  items_catalogo?: PacItemEjecutado[];
  items_infima_cuantia: PacItemEjecutado[];
  total_ejecutado: number;
  /** Suma de `items_catalogo`. */
  total_catalogo?: number;
  total_infima_cuantia: number;
  total_items: number;
  /** Cantidad de `items_catalogo`. */
  total_items_catalogo?: number;
  total_items_infima: number;
}

/** Métricas de la consulta PAC: qué se barrió, qué se leyó y qué falló. */
export interface PacMetricas {
  anios_consultados: number[];
  paginas_barridas: number;
  procesos_encontrados: number;
  procesos_consultados: number;
  procesos_con_error: number;
  contratos_leidos: number;
  items_regulares: number;
  /** Ítems del apartado Catálogo Electrónico. */
  items_catalogo?: number;
  items_infima: number;
  monto_regular: number;
  /** Monto del apartado Catálogo Electrónico (USD). */
  monto_catalogo?: number;
  monto_infima: number;
  duracion_ms: number;
  advertencias: string[];
}

/** Certificación presupuestaria encontrada en un proceso del PAC. */
export interface CertificacionPac {
  /** Código del proceso donde consta. */
  proceso: string;
  /** Título del documento. */
  titulo: string;
  /** URL oficial del documento. */
  url: string;
}

/** Respuesta completa del PAC ejecutado. */
export interface PacEjecutadoRespuesta {
  entidades: PacEjecutadoEntidad[];
  total_general: number;
  /** Suma del apartado Catálogo Electrónico. */
  total_catalogo?: number;
  total_infima_cuantia: number;
  fecha_desde: string | null;
  fecha_hasta: string | null;
  /** Métricas de la consulta (ausente en respuestas antiguas). */
  metricas?: PacMetricas;
  /** Avance del PAC: ejecutado frente al monto planificado (si se indicó). */
  cumplimiento?: CumplimientoPac | null;
  /** Certificaciones presupuestarias halladas en los procesos. */
  certificaciones?: CertificacionPac[];
  /** Órdenes del Catálogo Electrónico consultadas para este PAC. */
  catalogo?: OrdenCompraCe[];
}

/** Una entrada interna de un archivo comprimido (RAR/ZIP/USHAY). */
export interface EntradaArchivo {
  nombre: string;
  tamano: number;
}

/** Entrada extraída y preparada para previsualizar en la interfaz. */
export interface EntradaExtraida {
  nombre: string;
  /** Texto extraído (DOCX/XLSX/TXT/XML…). */
  texto: string | null;
  /** PDF en base64 para renderizarlo con pdf.js. */
  pdf_base64: string | null;
  /** Imagen como data URL. */
  imagen_data_url: string | null;
}

/** Un criterio revisado en el perfil de integridad del oferente. */
export interface ItemIntegridad {
  criterio: string;
  ok: boolean;
  detalle: string;
}

/** Certificado de integridad de un oferente (revisión determinista). */
export interface CertificadoIntegridad {
  aprobado: boolean;
  veredicto: string;
  items: ItemIntegridad[];
}

/** Datos públicos del SRI de un proveedor (consulta por RUC). */
export interface DatosSri {
  ruc: string;
  name: string;
  status: string;
  statusReason: string | null;
  type: string;
  regime: string;
  category: string | null;
  activity: string;
  keepsAccounts: boolean;
  withholdingAgent: boolean;
  specialTaxpayer: boolean;
  ghostTaxpayer: boolean;
  nonexistentTransactions: boolean;
  legalRepresentatives: { id: string; name: string }[];
  dates: {
    started: string | null;
    ceased: string | null;
    restarted: string | null;
    updated: string | null;
  };
  branches: {
    total: number;
    open: number;
    headOffice: { name: string; location: string } | null;
    openByProvince: Record<string, number>;
    list: {
      number: string;
      name: string;
      type: string;
      status: string;
      headOffice: boolean;
      address: string;
    }[];
  };
  url: string;
  fetchedAt: string;
}

/** Resultado de firmar un contenido con un certificado `.p12`. */
export interface ResultadoFirma {
  firmante: string;
  emisor: string;
  serial: string;
  valido_desde: string;
  valido_hasta: string;
  vigente: boolean;
  algoritmo: string;
  firma_base64: string;
  certificado_base64: string;
  huella_sha256: string;
}

/** Documento interno extraído de un `.ushay` a disco (para cotejarlo). */
export interface DocumentoUshay {
  /** Ruta absoluta del archivo extraído (texto plano). */
  ruta: string;
  /** Nombre interno dentro del ZIP (`proceso.xml`, `12-Anexo-TDR.docx`…). */
  nombre: string;
}

/** Evento de progreso del PAC emitido por el backend mientras consulta. */
export type EventoPac =
  | {
      tipo: "pagina";
      anio: number;
      pagina: number;
      paginas_totales: number | null;
    }
  | {
      tipo: "busqueda";
      anios: number[];
      paginas: number;
      procesos_encontrados: number;
    }
  | {
      tipo: "progreso";
      procesos_encontrados: number;
      procesos_consultados: number;
      procesos_con_error: number;
      monto_regular: number;
      monto_infima: number;
      entidades: PacEjecutadoEntidad[];
    }
  | {
      tipo: "catalogo";
      anio: number;
      ordenes: number;
    };

/** Niveles de cumplimiento del PAC. */
export interface CumplimientoPac {
  ente: string;
  planificado: number | null;
  ejecutado: number;
  porcentaje_cumplimiento: number | null;
  items_planificados: number;
  items_ejecutados: number;
}

/** Participante de un proceso (oferente o proveedor adjudicado). */
export interface ParticipanteProceso {
  nombre: string;
  ruc: string | null;
  /** Roles OCDS crudos (p. ej. `["tenderer", "supplier"]`). */
  roles: string[];
  provincia: string | null;
  canton: string | null;
}

/** Factura de un contrato (`contracts[].invoices[]` OCDS). */
export interface FacturaProceso {
  id: string | null;
  monto: number | null;
  fecha: string | null;
  /** Estado OCDS crudo (`status`). */
  estado: string | null;
}

/** Contrato de un proceso (`contracts[]` OCDS). */
export interface ContratoProceso {
  id: string | null;
  monto: number | null;
  /** Estado OCDS crudo (`active`, `terminated`, ...). */
  estado: string | null;
  fecha_firma: string | null;
  inicio: string | null;
  fin: string | null;
  duracion_dias: number | null;
  /** Ítems del contrato (`contracts[].items[]`), si los trae. */
  items: ItemProceso[];
  /** Facturas del contrato (`contracts[].invoices[]`). */
  facturas: FacturaProceso[];
}

/** Detalle completo de un proceso (`record`). */
export interface ProcesoDetalle {
  ocid: string;
  /** Código del proceso (`tender.id`); el payload no trae URL por proceso. */
  codigo_proceso: string | null;
  titulo: string | null;
  entidad: string | null;
  entidad_ruc: string | null;
  metodo: string | null;
  tipo_proceso: string | null;
  estado: string | null;
  monto_usd: number | null;
  fecha_fin: string | null;
  /** Fecha de publicación de la release (`date`). */
  fecha_publicacion: string | null;
  /** Hasta cuándo se reciben preguntas (`enquiryPeriod.endDate`). */
  fecha_preguntas_hasta: string | null;
  /** Hasta cuándo se reciben ofertas (`tenderPeriod.endDate`). */
  fecha_ofertas_hasta: string | null;
  /** Hasta cuándo se responden preguntas (`enquiryPeriod.maxExtentDate`). */
  fecha_respuestas_hasta: string | null;
  /** Adjudicación estimada (`awardPeriod.endDate`). */
  fecha_adjudicacion_estimada: string | null;
  /** Inicio de la puja/subasta (`auctions.period.startDate`). */
  subasta_inicio: string | null;
  /** Fin de la puja/subasta (`auctions.period.endDate`). */
  subasta_fin: string | null;
  /** Categoría principal OCDS cruda (`goods`/`works`/`services`). */
  categoria_principal: string | null;
  numero_oferentes: number | null;
  proveedor_adjudicado: string | null;
  proveedor_ruc: string | null;
  /** Suma de montos de adjudicaciones con monto. */
  monto_adjudicado: number | null;
  fecha_adjudicacion: string | null;
  presupuesto_referencial: number | null;
  direccion_entidad: string | null;
  provincia_entidad: string | null;
  canton_entidad: string | null;
  participantes: ParticipanteProceso[];
  contratos: ContratoProceso[];
  items: ItemProceso[];
  /** Ítems adjudicados (`awards[].items[]`) siempre que existan. */
  items_adjudicados: ItemProceso[];
  documentos: DocumentoProceso[];
}

/** Resultado de un detalle, con procedencia del dato. */
export interface RecordOutcome {
  detalle: ProcesoDetalle;
  desde_cache: boolean;
  obsoleto: boolean;
  guardada_en: string | null;
}

/** Tarjeta del pipeline persistida en SQLite. */
export interface PipelineCard {
  id: number;
  ocid: string;
  titulo: string;
  monto_usd: number | null;
  columna: string;
  notas: string;
  responsable: string;
  creada_en: string;
  actualizada_en: string;
}

/** Alerta de proceso que calza con un CPC del usuario. */
export interface Alert {
  id: number;
  ocid: string;
  cpc: string;
  leida: boolean;
  creada_en: string;
}

/** Ajustes de la revisión de novedades por CPC (espejo de `CpcSettings` Rust). */
export interface CpcSettings {
  max_paginas: number;
  intervalo_minutos: number;
  ultima_revision: string | null;
}

/** Resultado de una revisión de novedades (espejo de `OutcomeRevision` Rust). */
export interface OutcomeRevision {
  nuevas: number;
  revisados: number;
  motivo: string | null;
  detenido_por: string | null;
}

/** Fila de adjunto de una tarjeta (solo metadatos; sin comandos en esta fase). */
export interface Attachment {
  id: number;
  card_id: number;
  nombre_local: string;
  ruta_relativa: string;
  tamano: number;
}

/** Respaldo exportado: adjuntos incluidos/omitidos y tamaño del ZIP. */
export interface ExportOutcome {
  adjuntos_incluidos: number;
  adjuntos_omitidos: number;
  tamano_zip: number;
}

/** Respaldo importado (validado, staged): fecha del respaldo, adjuntos y tarjetas. */
export interface ImportOutcome {
  creado_en: string;
  adjuntos: number;
  tarjetas: number;
}

/** Datos locales actuales para la vista de ajustes. */
export interface InfoLocal {
  app_data: string;
  ruta_bd: string;
  tamano_bd_bytes: number;
  tarjetas: number;
  adjuntos: number;
  tamano_adjuntos_bytes: number;
}

/** Documento guardado para revisión (o base legal), espejo de `DocEntrada` Rust. */
export interface DocEntrada {
  id: string;
  nombre_original: string;
  ruta_relativa: string;
  tamano: number;
  agregado_en: string;
  texto_chars: number;
  tiene_analisis: boolean;
}

/** Detección de la IA local (Ollama en loopback), espejo de `InfoIA` Rust. */
export interface InfoIA {
  disponible: boolean;
  modelos: string[];
  detalle: string;
}

/** Hallazgo de revisión del pliego, espejo de `Hallazgo` Rust. */
export interface Hallazgo {
  severidad: string;
  titulo: string;
  detalle: string;
  evidencia: string | null;
  referencia: string | null;
  base_legal: string | null;
  correccion: string | null;
}

/** Un ítem comparado entre documentos (ET/TDR, Pliego y Contrato). */
export interface ItemComparativo {
  detalle: string;
  cpc: string | null;
  valor_et_tdr: number | null;
  valor_pliego: number | null;
  valor_contrato: number | null;
  diferencia_valor: number | null;
  diferencia_pct: number | null;
  cpc_faltante_en: string[];
}

/** Análisis de un documento (IA local/remota o extractivo), espejo de `AnalisisIA` Rust. */
export interface AnalisisIA {
  resumen: string;
  puntos_clave: string[];
  riesgos: string[];
  plazos: string[];
  montos: string[];
  modelo: string;
  generado_en: string;
  fundamento: boolean;
  con_contexto_proceso: boolean;
  /** Requisitos mínimos/habilitantes del texto (vacío en resultados previos al campo). */
  requisitos_minimos: string[];
  /** Divergencias pliego↔contrato cuando hay contrato firmado en el contexto. */
  comparacion_contrato: string[];
  /** Hallazgos de revisión detectados (vacío en resultados previos al campo). */
  hallazgos: Hallazgo[];
  /** Veredicto derivado de los hallazgos (vacío en resultados previos). */
  veredicto: string;
  /** Aspectos correctos detectados en el texto (vacío en resultados previos). */
  aspectos_correctos: string[];
  /** Cotejo pliego vs documentos de referencia (vacío si no hay secciones). */
  contraste_documentos: string[];
  /** Documentos del expediente no encontrados entre los analizados. */
  checklist_faltantes: string[];
  /** Criterios de análisis detectados en el documento (vacío en resultados previos). */
  criterios_analisis?: string[];
  /** Aspectos/caras del proceso revisados (vacío en resultados previos). */
  caras_analisis?: string[];
  /** Fases del proceso de contratación evaluadas (vacío en resultados previos). */
  fases_proceso?: string[];
  /** Garantías exigidas en el documento (vacío en resultados previos). */
  garantias_exigidas?: string[];
  /** Parámetros de calificación (puntajes/ponderaciones). */
  parametros_calificacion?: string[];
  /** Equipo mínimo/técnico exigido, con su detalle. */
  equipo_tecnico?: string[];
  /** Experiencia del equipo técnico del oferente. */
  experiencia_equipo?: string[];
  /** Comparativa de ítems entre documentos (vacía si no hay secciones). */
  comparativa_items?: ItemComparativo[];
  /** Resumen de la comparativa de ítems. */
  comparativa_resumen?: string;
}

/** Tipo de documento para el cotejo (espejo de la clasificación Rust). */
export type TipoDocumento =
  | "Pliego"
  | "PAC"
  | "Informe de Necesidad"
  | "Estudio de Mercado"
  | "Especificaciones Técnicas"
  | "Términos de Referencia"
  | "Certificación Presupuestaria"
  | "Resolución"
  | "Garantía"
  | "Oferta"
  | "Otro";

/** Documento local a cotejar (ruta + tipo), espejo de `DocumentoCotejo` Rust. */
export interface DocumentoCotejo {
  ruta: string;
  tipo: TipoDocumento;
}

/** Vista previa de un documento del SOCE, espejo de `VistaPrevia` Rust. */
export interface VistaPrevia {
  nombre: string;
  extension: string;
  texto: string | null;
  texto_truncado: boolean;
  pdf_base64: string | null;
  imagen_data_url: string | null;
}

/** Configuración de IA remota (OpenAI-compatible), espejo de `IaRemotaConfig` Rust. */
export interface IaRemotaConfig {
  base_url: string;
  api_key: string;
  modelo: string;
}

/**
 * Error del backend ya mapeado a mensaje genérico en español.
 * `invoke` rechaza con este objeto (el backend lo serializa tal cual);
 * nunca hay que parsear strings de error.
 */
export interface CommandError {
  codigo: string;
  mensaje: string;
}
