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

/** Criterios de búsqueda IC (argumento del comando `buscar_infimas_soce`). */
export interface BusquedaInfimaSoce {
  factura: string | null;
  cpc: string | null;
  objeto: string | null;
  /** Valor del select de tipo de compra (`""`/null = TODOS). */
  tipo_compra: string | null;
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
}

/** Tipo de documento para el cotejo (espejo de la clasificación Rust). */
export type TipoDocumento =
  | "Pliego"
  | "Informe de Necesidad"
  | "Estudio de Mercado"
  | "Especificaciones Técnicas"
  | "Términos de Referencia"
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
