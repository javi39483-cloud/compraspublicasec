/**
 * Wrapper tipado sobre los comandos Tauri del backend (`commands.rs`).
 *
 * Mapeo de argumentos: Tauri convierte las claves camelCase de JS al
 * snake_case de Rust automáticamente (p. ej. `montoUsd` en JS llega como
 * `monto_usd` en Rust). Los wrappers de abajo lo hacen explícito.
 *
 * Errores: `invoke` rechaza con un `CommandError` (`{ codigo, mensaje }`)
 * ya serializado por el backend — no se parsea ningún string de error.
 */
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  Alert,
  AnalisisIA,
  Attachment,
  CommandError,
  CpcSettings,
  DocEntrada,
  DocumentoCotejo,
  DocumentoSorce,
  ExportOutcome,
  Favorite,
  ImportOutcome,
  InfoIA,
  InfoLocal,
  BusquedaInfimaSoce,
  FichaSoce,
  IaRemotaConfig,
  InfimaSoce,
  ProductoSoce,
  VistaPrevia,
  NecesidadSoce,
  OutcomeRevision,
  PipelineCard,
  PreguntaRespuesta,
  RecordOutcome,
  SearchOutcome,
  SearchParams,
} from "./types";

/** Entrada para crear una tarjeta. `montoUsd` (JS) → `monto_usd` (Rust). */
export interface CreateCardInput {
  ocid: string;
  titulo: string;
  montoUsd?: number | null;
  columna: string;
  notas: string;
  responsable: string;
}

/** Entrada para actualizar una tarjeta (`montoUsd` JS → `monto_usd` Rust). */
export interface UpdateCardInput extends CreateCardInput {
  id: number;
}

/** Busca procesos en el SERCOP. Arg JS `params` = struct `SearchParams` Rust. */
export function searchProcesses(params: SearchParams): Promise<SearchOutcome> {
  return invoke<SearchOutcome>("search_processes", { params });
}

/** Detalle de un proceso por OCID. Arg `ocid` idéntico en ambos lados. */
export function getProcess(ocid: string): Promise<RecordOutcome> {
  return invoke<RecordOutcome>("get_process", { ocid });
}

/** Documentos anexos públicos del SOCE para un código de proceso (el backend deriva el ID numérico). */
export function documentosProceso(codigo: string): Promise<DocumentoSorce[]> {
  return invoke<DocumentoSorce[]>("documentos_proceso", { codigo });
}

/** Preguntas y respuestas públicas del SOCE para un código de proceso (backend agrega todas las páginas). */
export function preguntasRespuestas(
  codigo: string,
): Promise<PreguntaRespuesta[]> {
  return invoke<PreguntaRespuesta[]>("preguntas_respuestas", { codigo });
}

/** Necesidades de contratación (NIC) del listado público NCO del SOCE por descripción (backend: POST DataTables legado). */
export function buscarNecesidadesSoce(
  descripcion: string,
): Promise<NecesidadSoce[]> {
  return invoke<NecesidadSoce[]>("buscar_necesidades_soce", { descripcion });
}

/** Ínfimas cuantía del buscador público IC del SOCE por factura/CPC/objeto/tipo (backend pagina de 20 en 20, tope 500). */
export function buscarInfimasSoce(
  consulta: BusquedaInfimaSoce,
): Promise<InfimaSoce[]> {
  return invoke<InfimaSoce[]>("buscar_infimas_soce", { consulta });
}

/**
 * URL directa de la ficha del proceso en el portal SOCE, resuelta por
 * código en el backend (sufijo verificado o token del buscador PC).
 */
export function urlSoceDirecta(codigo: string): Promise<string> {
  return invoke<string>("url_soce_directa", { codigo });
}

/** Productos de la pestaña 3 del SOCE para un código (backend resuelve el token si el sufijo no verifica). */
export function productosSoce(codigo: string): Promise<ProductoSoce[]> {
  return invoke<ProductoSoce[]>("productos_soce", { codigo });
}

/** Ficha mínima (estado/presupuesto) de la pestaña 1 del SOCE para un código. */
export function fichaSoce(codigo: string): Promise<FichaSoce> {
  return invoke<FichaSoce>("ficha_soce", { codigo });
}

/** Página pública de Necesidades de Contratación (NCO) del SOCE. */
export const URL_SOCE_NCO =
  "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/NCO/FrmNCOListado.cpe";

/** Página pública de búsqueda de infima cuantía (IC) del SOCE. */
export const URL_SOCE_IC =
  "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/IC/buscarInfima.cpe";

/** CPCs que sigue el usuario. Sin argumentos. */
export function listCpcs(): Promise<string[]> {
  return invoke<string[]>("list_cpcs");
}

/** Agrega un CPC (el backend lo valida con trim + 5/9 dígitos). Arg `cpc`. */
export function addCpc(cpc: string): Promise<void> {
  return invoke<void>("add_cpc", { cpc });
}

/** Quita un CPC del usuario. Arg `cpc`. */
export function removeCpc(cpc: string): Promise<void> {
  return invoke<void>("remove_cpc", { cpc });
}

/** Alertas persistidas (más recientes primero). Sin argumentos. */
export function listAlerts(): Promise<Alert[]> {
  return invoke<Alert[]>("list_alerts");
}

/** Marca una alerta como leída. Arg `id`. */
export function markAlertRead(id: number): Promise<void> {
  return invoke<void>("mark_alert_read", { id });
}

/** Marca todas las alertas como leídas. Sin argumentos. */
export function markAllAlertsRead(): Promise<void> {
  return invoke<void>("mark_all_alerts_read");
}

/** Ajustes de revisión vigentes. Sin argumentos. */
export function getCpcSettings(): Promise<CpcSettings> {
  return invoke<CpcSettings>("get_cpc_settings");
}

/**
 * Actualiza los ajustes de revisión. Conversión verificada: Tauri mapea las
 * claves camelCase JS → snake_case Rust (`maxPaginas` → `max_paginas`,
 * `intervaloMinutos` → `intervalo_minutos`, igual que `montoUsd` →
 * `monto_usd` en las tarjetas). Lo omitido se envía como `null` explícito y
 * el backend conserva el valor vigente.
 */
export function setCpcSettings(input: {
  maxPaginas?: number;
  intervaloMinutos?: number;
}): Promise<CpcSettings> {
  return invoke<CpcSettings>("set_cpc_settings", {
    maxPaginas: input.maxPaginas ?? null,
    intervaloMinutos: input.intervaloMinutos ?? null,
  });
}

/** Revisa el SERCOP en busca de novedades CPC. Sin argumentos. */
export function checkAlerts(): Promise<OutcomeRevision> {
  return invoke<OutcomeRevision>("check_alerts");
}

/**
 * Notificación del SO si hay novedades. Flujo del plugin v2 (tipos 2.8.1):
 * `isPermissionGranted(): Promise<boolean>`; si es falso,
 * `requestPermission(): Promise<NotificationPermission>` y solo se envía si
 * resuelve `"granted"`; `sendNotification({ title, body }): void` (síncrono,
 * NO devuelve promesa). Cualquier error se traga en silencio: una
 * notificación jamás rompe el flujo de la revisión.
 */
export async function notificarNovedades(n: number): Promise<void> {
  try {
    let concedido = await isPermissionGranted();
    if (!concedido) {
      concedido = (await requestPermission()) === "granted";
    }
    if (!concedido) return;
    sendNotification({
      title: "COMPRASPUBLICASEC",
      body:
        n === 1
          ? "1 contrato nuevo coincide con tus CPC."
          : `${n} contratos nuevos coinciden con tus CPC.`,
    });
  } catch {
    return;
  }
}

/**
 * Crea una tarjeta del pipeline.
 * Conversión: la clave JS `montoUsd` se envía tal cual y Tauri la mapea al
 * parámetro Rust `monto_usd` (Option<f64>); `?? null` garantiza `null`
 * explícito cuando no hay monto.
 */
export function createCard(input: CreateCardInput): Promise<PipelineCard> {
  const { ocid, titulo, montoUsd, columna, notas, responsable } = input;
  return invoke<PipelineCard>("create_card", {
    ocid,
    titulo,
    montoUsd: montoUsd ?? null,
    columna,
    notas,
    responsable,
  });
}

/**
 * Actualiza una tarjeta del pipeline.
 * Conversión: igual que `createCard`, `montoUsd` (JS) → `monto_usd` (Rust).
 */
export function updateCard(input: UpdateCardInput): Promise<PipelineCard> {
  const { id, titulo, montoUsd, columna, notas, responsable } = input;
  return invoke<PipelineCard>("update_card", {
    id,
    titulo,
    montoUsd: montoUsd ?? null,
    columna,
    notas,
    responsable,
  });
}

/** Mueve una tarjeta de columna. Args `id` y `columna` (sin conversión). */
export function moveCard(id: number, columna: string): Promise<PipelineCard> {
  return invoke<PipelineCard>("move_card", { id, columna });
}

/** Lista las tarjetas del pipeline. Sin argumentos. */
export function listCards(): Promise<PipelineCard[]> {
  return invoke<PipelineCard[]>("list_cards");
}

/** Entrada para alternar un favorito. `montoUsd`/`tipoProceso` (JS) → `monto_usd`/`tipo_proceso` (Rust). */
export interface ToggleFavoriteInput {
  ocid: string;
  titulo?: string | null;
  entidad?: string | null;
  montoUsd?: number | null;
  fecha?: string | null;
  tipoProceso?: string | null;
}

/** Favoritos locales guardados (sin argumentos). */
export function listFavorites(): Promise<Favorite[]> {
  return invoke<Favorite[]>("list_favorites");
}

/**
 * Alterna un favorito: lo guarda con el snapshot dado si no estaba
 * (`true`) o lo quita si ya estaba (`false`). Las claves camelCase JS se
 * mapean a snake_case Rust como en las tarjetas; lo omitido va `null`.
 */
export function toggleFavorite(input: ToggleFavoriteInput): Promise<boolean> {
  const { ocid, titulo, entidad, montoUsd, fecha, tipoProceso } = input;
  return invoke<boolean>("toggle_favorite", {
    ocid,
    titulo: titulo ?? null,
    entidad: entidad ?? null,
    montoUsd: montoUsd ?? null,
    fecha: fecha ?? null,
    tipoProceso: tipoProceso ?? null,
  });
}

/**
 * Adjunta un archivo (ruta en el disco del usuario, elegida con el
 * selector) a una tarjeta. Conversión camelCase → snake_case de Tauri:
 * `cardId` → `card_id`, `rutaOrigen` → `ruta_origen`.
 */
export function attachFile(
  cardId: number,
  rutaOrigen: string,
): Promise<Attachment> {
  return invoke<Attachment>("attach_file", { cardId, rutaOrigen });
}

/** Adjuntos de una tarjeta. Arg `cardId` → `card_id` (Rust). */
export function listAttachments(cardId: number): Promise<Attachment[]> {
  return invoke<Attachment[]>("list_attachments", { cardId });
}

/**
 * Abre un adjunto guardado con la aplicación del sistema (el backend
 * resuelve y valida la ruta; el frontend solo pasa el id).
 * Arg `attachmentId` → `attachment_id` (Rust).
 */
export function openAttachment(id: number): Promise<void> {
  return invoke<void>("open_attachment", { attachmentId: id });
}

/** Quita un adjunto (archivo guardado + fila). `attachmentId` → `attachment_id`. */
export function deleteAttachment(id: number): Promise<void> {
  return invoke<void>("delete_attachment", { attachmentId: id });
}

/**
 * Abre el selector de archivos para elegir UN adjunto.
 * Tipos instalados (plugin-dialog 2.9.0): `open()` es genérico y con
 * `multiple: false` devuelve `Promise<string | null>` (null = cancelado).
 * Se maneja el retorno como `unknown` de forma defensiva: string → la
 * ruta; array → el primer string; cualquier otra cosa → null.
 */
export async function seleccionarArchivoAdjunto(): Promise<string | null> {
  const seleccionado: unknown = await open({
    multiple: false,
    filters: [
      {
        name: "Documentos e imágenes",
        extensions: [
          "pdf",
          "doc",
          "docx",
          "xls",
          "xlsx",
          "png",
          "jpg",
          "jpeg",
          "txt",
        ],
      },
    ],
  });
  if (typeof seleccionado === "string") return seleccionado;
  if (Array.isArray(seleccionado)) {
    const primero: unknown = seleccionado[0];
    return typeof primero === "string" ? primero : null;
  }
  return null;
}

/**
 * Selector de documentos para revisión/análisis (PDF, DOCX, XLSX, TXT,
 * selección múltiple). Retorno defensivo como `unknown`: string → `[ruta]`;
 * array → solo sus strings; cualquier otra cosa → `[]`.
 */
export async function seleccionarDocumentosAnalisis(): Promise<string[]> {
  const seleccionado: unknown = await open({
    multiple: true,
    filters: [
      { name: "Documentos", extensions: ["pdf", "docx", "xlsx", "txt"] },
    ],
  });
  if (typeof seleccionado === "string") return [seleccionado];
  if (Array.isArray(seleccionado)) {
    return seleccionado.filter(
      (v): v is string => typeof v === "string",
    );
  }
  return [];
}

/**
 * Agrega documentos de revisión desde rutas del disco del usuario.
 * Arg `rutas` tal cual (éxito parcial: devuelve los agregados).
 */
export function agregarDocumentosAnalisis(
  rutas: string[],
): Promise<DocEntrada[]> {
  return invoke<DocEntrada[]>("agregar_documentos_analisis", { rutas });
}

/**
 * Selector de documentos para COTEJAR (pliego + referencias en disco,
 * selección múltiple). Mismo diálogo del sistema que
 * `seleccionarDocumentosAnalisis` (plugin-dialog del frontend); el
 * cotejo en sí lo hace el comando `cotejar_documentos`. Retorno
 * defensivo como `unknown`: string → `[ruta]`; array → solo strings;
 * cualquier otra cosa → `[]` (cancelado ⇒ `[]`).
 */
export async function seleccionarDocumentosRevision(): Promise<string[]> {
  const seleccionado: unknown = await open({
    multiple: true,
    filters: [
      { name: "Documentos", extensions: ["pdf", "docx", "xlsx", "txt", "ushay"] },
    ],
  });
  if (typeof seleccionado === "string") return [seleccionado];
  if (Array.isArray(seleccionado)) {
    return seleccionado.filter((v): v is string => typeof v === "string");
  }
  return [];
}

/** Documentos de revisión guardados en esta PC. Sin argumentos. */
export function listarDocumentosAnalisis(): Promise<DocEntrada[]> {
  return invoke<DocEntrada[]>("listar_documentos_analisis");
}

/** Elimina un documento de revisión. Arg `id`. */
export function eliminarDocumentoAnalisis(id: string): Promise<void> {
  return invoke<void>("eliminar_documento_analisis", { id });
}

/** Texto extraído de un documento de revisión (acotado). Arg `id`. */
export function verTextoDocumento(id: string): Promise<string> {
  return invoke<string>("ver_texto_documento", { id });
}

/** Agrega documentos normativos a la base legal local. Arg `rutas`. */
export function agregarDocumentosLegales(
  rutas: string[],
): Promise<DocEntrada[]> {
  return invoke<DocEntrada[]>("agregar_documentos_legales", { rutas });
}

/** Documentos de la base legal local. Sin argumentos. */
export function listarDocumentosLegales(): Promise<DocEntrada[]> {
  return invoke<DocEntrada[]>("listar_documentos_legales");
}

/** Elimina un documento de la base legal. Arg `id`. */
export function eliminarDocumentoLegal(id: string): Promise<void> {
  return invoke<void>("eliminar_documento_legal", { id });
}

/** Detecta Ollama local (loopback). Sin argumentos; nunca rechaza por ausencia de IA. */
export function detectarIA(): Promise<InfoIA> {
  return invoke<InfoIA>("detectar_ia");
}

/**
 * Analiza un documento con IA local (u resumen básico si no hay modelo).
 * Args `id`, `modelo` (`modelo ?? null`: omitido ⇒ Qwen detectado) y
 * `ocid` opcional (`ocid ?? null`): código/OCID del proceso para
 * contrastar el documento contra el registro oficial OCDS.
 */
export function analizarDocumento(
  id: string,
  modelo?: string,
  ocid?: string,
  iaRemota?: IaRemotaConfig | null,
): Promise<AnalisisIA> {
  return invoke<AnalisisIA>("analizar_documento", {
    id,
    modelo: modelo ?? null,
    ocid: ocid ?? null,
    iaRemota: iaRemota ?? null,
  });
}

/**
 * Analiza el pliego completo del proceso: el backend descarga los
 * documentos anexos públicos del SOCE (pliegos/TDR), extrae su texto y lo
 * analiza con IA local contra el registro oficial y la base legal local.
 * Args `codigo` y `modelo` (`modelo ?? null`: omitido ⇒ Qwen detectado).
 */
export function analizarPliego(
  codigo: string,
  modelo?: string,
  iaRemota?: IaRemotaConfig | null,
): Promise<AnalisisIA> {
  return invoke<AnalisisIA>("analizar_pliego", {
    codigo,
    modelo: modelo ?? null,
    iaRemota: iaRemota ?? null,
  });
}

/**
 * Vista previa de un documento del portal SOCE (texto acotado y/o
 * PDF/imagen en base64 para el visor). La URL debe ser del host oficial.
 */
export function previsualizarDocumento(
  url: string,
  nombre: string,
): Promise<VistaPrevia> {
  return invoke<VistaPrevia>("previsualizar_documento", { url, nombre });
}

/**
 * Analiza un documento remoto del SOCE (el de la vista previa) contra el
 * registro del proceso (`codigo`, opcional) y la base legal local.
 * Args `url`, `nombre`, `codigo`, `modelo` e `iaRemota` (opcionales con
 * `?? null`). No persiste el resultado.
 */
export function analizarDocumentoRemoto(
  url: string,
  nombre: string,
  codigo?: string,
  modelo?: string,
  iaRemota?: IaRemotaConfig | null,
): Promise<AnalisisIA> {
  return invoke<AnalisisIA>("analizar_documento_remoto", {
    url,
    nombre,
    codigo: codigo ?? null,
    modelo: modelo ?? null,
    iaRemota: iaRemota ?? null,
  });
}

/**
 * Coteja documentos LOCALES (pliego + Informe de Necesidad, Estudio de
 * Mercado, Especificaciones Técnicas y/o Términos de Referencia en
 * disco) sin persistir el resultado. Args `documentos`, `modelo`
 * (`modelo ?? null`: omitido ⇒ Qwen detectado) e `iaRemota`.
 */
export function cotejarDocumentos(
  documentos: DocumentoCotejo[],
  modelo?: string,
  iaRemota?: IaRemotaConfig | null,
): Promise<AnalisisIA> {
  return invoke<AnalisisIA>("cotejar_documentos", {
    documentos,
    modelo: modelo ?? null,
    iaRemota: iaRemota ?? null,
  });
}

/** Prueba la conexión con el proveedor de IA remoto indicado (mensaje corto o error genérico). */
export function probarIaRemota(config: IaRemotaConfig): Promise<string> {
  return invoke<string>("probar_ia_remota", { config });
}

/** Almacenamiento mínimo para la configuración local de IA (inyectable en tests). */
export interface AlmacenamientoSimple {
  getItem(clave: string): string | null;
  setItem(clave: string, valor: string): void;
  removeItem(clave: string): void;
}

const CLAVES_IA = {
  proveedor: "compraspublicasec.ia.proveedor",
  base: "compraspublicasec.ia.base",
  clave: "compraspublicasec.ia.clave",
  modelo: "compraspublicasec.ia.modelo",
} as const;

function almacenPorDefecto(): AlmacenamientoSimple | null {
  try {
    const storage = (
      globalThis as {
        localStorage?: AlmacenamientoSimple;
      }
    ).localStorage;
    return storage && typeof storage.getItem === "function" ? storage : null;
  } catch {
    return null;
  }
}

/**
 * Lee la configuración de IA remota guardada en este equipo. Devuelve
 * `null` salvo que base, clave y modelo estén todos no vacíos (tras
 * trim). Nunca lanza: sin almacenamiento disponible ⇒ `null`.
 */
export function leerIaRemota(
  almacen?: AlmacenamientoSimple | null,
): IaRemotaConfig | null {
  const store = almacen === undefined ? almacenPorDefecto() : almacen;
  if (store === null) return null;
  try {
    const base_url = (store.getItem(CLAVES_IA.base) ?? "").trim();
    const api_key = (store.getItem(CLAVES_IA.clave) ?? "").trim();
    const modelo = (store.getItem(CLAVES_IA.modelo) ?? "").trim();
    if (base_url === "" || api_key === "" || modelo === "") return null;
    return { base_url, api_key, modelo };
  } catch {
    return null;
  }
}

/**
 * ¿Hay una configuración de IA remota PARCIAL guardada (alguna de las
 * claves no vacía pero `leerIaRemota()` devuelve `null` por faltar otra)?
 * Para avisar en vez de fallar en silencio. Nunca lanza.
 */
export function iaRemotaPresenteIncompleta(
  almacen?: AlmacenamientoSimple | null,
): boolean {
  if (leerIaRemota(almacen) !== null) return false;
  const store = almacen === undefined ? almacenPorDefecto() : almacen;
  if (store === null) return false;
  try {
    return [CLAVES_IA.base, CLAVES_IA.clave, CLAVES_IA.modelo].some(
      (k) => (store.getItem(k) ?? "").trim() !== "",
    );
  } catch {
    return false;
  }
}

/**
 * Guarda (o limpia con `null`) la configuración de IA remota en este
 * equipo. La clave solo vive en el almacenamiento local del webview:
 * nunca entra al respaldo ZIP. Nunca lanza.
 */
export function guardarIaRemota(
  cfg: IaRemotaConfig | null,
  almacen?: AlmacenamientoSimple | null,
): void {
  const store = almacen === undefined ? almacenPorDefecto() : almacen;
  if (store === null) return;
  try {
    if (cfg === null) {
      store.removeItem(CLAVES_IA.proveedor);
      store.removeItem(CLAVES_IA.base);
      store.removeItem(CLAVES_IA.clave);
      store.removeItem(CLAVES_IA.modelo);
      return;
    }
    store.setItem(CLAVES_IA.proveedor, "personalizado");
    store.setItem(CLAVES_IA.base, cfg.base_url.trim());
    store.setItem(CLAVES_IA.clave, cfg.api_key.trim());
    store.setItem(CLAVES_IA.modelo, cfg.modelo.trim());
  } catch {
    // Sin almacenamiento usable: la configuración simplemente no persiste.
  }
}

/** Proveedores frecuentes de IA compatibles con OpenAI (URL base y modelo sugeridos). */
export const PRESETS_IA: readonly {
  id: string;
  etiqueta: string;
  baseUrl: string;
  modeloSugerido: string;
}[] = [
  { id: "openai", etiqueta: "OpenAI", baseUrl: "https://api.openai.com/v1", modeloSugerido: "gpt-4o-mini" },
  { id: "deepseek", etiqueta: "DeepSeek", baseUrl: "https://api.deepseek.com/v1", modeloSugerido: "deepseek-chat" },
  { id: "openrouter", etiqueta: "OpenRouter", baseUrl: "https://openrouter.ai/api/v1", modeloSugerido: "openai/gpt-4o-mini" },
  { id: "groq", etiqueta: "Groq", baseUrl: "https://api.groq.com/openai/v1", modeloSugerido: "llama-3.3-70b-versatile" },
  { id: "personalizado", etiqueta: "Personalizado", baseUrl: "", modeloSugerido: "" },
];

/** Exporta el respaldo ZIP completo (BD + adjuntos) a `destino`. Arg `destino`. */
export function exportBackup(destino: string): Promise<ExportOutcome> {
  return invoke<ExportOutcome>("export_backup", { destino });
}

/**
 * Importa un respaldo ZIP eligiendo `rutaZip` (JS camelCase → `ruta_zip`
 * Rust). El backend valida y deja el respaldo EN STAGING: se aplica al
 * reiniciar la app, nunca reemplaza la BD en uso.
 */
export function importBackup(rutaZip: string): Promise<ImportOutcome> {
  return invoke<ImportOutcome>("import_backup", { rutaZip });
}

/** Datos locales actuales (carpeta, BD, conteos, tamaños). Sin argumentos. */
export function getInfoLocal(): Promise<InfoLocal> {
  return invoke<InfoLocal>("get_info_local");
}

/**
 * Reinicia la app (el backend nunca retorna: al arrancar se aplica la
 * importación pendiente, si la hay). El `await` jamás resuelve en la
 * práctica; si el invoke rechaza, el llamador muestra el error.
 */
export function reiniciarApp(): Promise<never> {
  return invoke<never>("reiniciar_app");
}

/**
 * Selector de destino para guardar el respaldo ZIP (plugin-dialog `save()`:
 * `save({ defaultPath, filters })` → `Promise<string | null>`, null =
 * cancelado). Retorno defensivo como `unknown`: string → la ruta; cualquier
 * otra cosa → null.
 */
export async function seleccionarDestinoRespaldo(
  defaultPath?: string,
): Promise<string | null> {
  const opciones: {
    defaultPath?: string;
    filters: { name: string; extensions: string[] }[];
  } = {
    filters: [{ name: "Respaldo ZIP", extensions: ["zip"] }],
  };
  if (defaultPath !== undefined) opciones.defaultPath = defaultPath;
  const seleccionado: unknown = await save(opciones);
  return typeof seleccionado === "string" ? seleccionado : null;
}

/**
 * Selector para elegir el ZIP de respaldo a importar (`open()` con
 * `multiple: false` + filtro zip): string → la ruta; null u otro retorno
 * → null (defensivo, mismo patrón que `seleccionarArchivoAdjunto`).
 */
export async function seleccionarArchivoRespaldo(): Promise<string | null> {
  const seleccionado: unknown = await open({
    multiple: false,
    filters: [{ name: "Respaldo ZIP", extensions: ["zip"] }],
  });
  if (typeof seleccionado === "string") return seleccionado;
  if (Array.isArray(seleccionado)) {
    const primero: unknown = seleccionado[0];
    return typeof primero === "string" ? primero : null;
  }
  return null;
}

/**
 * Base de la plataforma de datos abiertos del SERCOP. La ficha de un proceso
 * es `{PORTAL_BASE}/ocds/{ocid}` (ruta verificada de la propia plataforma).
 */
export const PORTAL_BASE =
  "https://datosabiertos.compraspublicas.gob.ec/PLATAFORMA";

/**
 * Ingreso al portal transaccional SOCE (página de login verificada 200).
 * Los anexos del proceso (Documentos Anexos) solo se entregan con sesión
 * SOCE iniciada en el navegador: primero ingresar aquí, luego abrir la
 * pestaña de documentos del proceso ({@link urlSercopTab}).
 */
export const SOCE_INGRESO =
  "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/";

/** URL de la ficha de un proceso en la plataforma de datos abiertos. */
export function urlProcesoEnPortal(ocid: string): string {
  return `${PORTAL_BASE}/ocds/${encodeURIComponent(ocid)}`;
}

/**
 * ID numérico que espera el SOCE en sus rutas públicas: último segmento
 * del código tras `-` si es todo dígitos (`SIE-HGLPS-2026-020-2038476` →
 * `2038476`; `CE-20260002969199-2455` → `2455`); si no, el código tal
 * cual (recortado). Espejo de `id_numerico` en el backend Rust.
 */
export function idNumericoSonce(codigo: string): string {
  const limpio = codigo.trim();
  const partes = limpio.split("-");
  const ultimo = partes[partes.length - 1] ?? "";
  return ultimo !== "" && /^\d+$/.test(ultimo) ? ultimo : limpio;
}

/** Alias de {@link idNumericoSonce}. */
export const idNumericoSoce = idNumericoSonce;

/**
 * Segmento numérico final del código (tras el último `-`, todo dígitos) o
 * `null` si no hay. Espejo de `id_numerico` en el backend Rust.
 */
function segmentoNumerico(codigo: string): string | null {
  const limpio = codigo.trim();
  if (limpio === "") return null;
  const partes = limpio.split("-");
  const ultimo = partes[partes.length - 1] ?? "";
  return ultimo !== "" && /^\d+$/.test(ultimo) ? ultimo : null;
}

/**
 * Regla de confianza del ID numérico SOCE para ENLACES directos al portal
 * (acceso público sin sesión, como al abrir el resultado de Google): el
 * último segmento del código NO siempre es el ID global de solicompra
 * (verificado en vivo: `21126` abre un CNT 2009 ajeno y `2728` de HPDA
 * abre un SRI 2008), pero el usuario pide acceso directo por código y el
 * portal no ofrece búsqueda pública por código. Compromiso: con sufijo
 * de ≥4 dígitos (alineado con el recorte de exhibición) se construye la
 * URL SOCE directa; los `CE-…` nunca (sin pestañas SOCE) y sin sufijo o
 * con <4 se cae a la búsqueda de datos abiertos por el código completo.
 * Riesgo residual conocido: un sufijo de 4-5 dígitos que no sea el ID
 * global puede aterrizar en otro proceso; las secciones dentro de la app
 * están protegidas por la guarda de pertenencia del backend.
 */
function urlSoceConConfianza(
  codigo: string,
  plantillaSoce: (idNumerico: string) => string,
): string {
  const id = segmentoNumerico(codigo);
  const esCatalogo = codigo.trim().toLowerCase().startsWith("ce-");
  if (esCatalogo || id === null || id.length < 4) {
    return `${PORTAL_BASE}/busqueda?search=${encodeURIComponent(codigo)}`;
  }
  return plantillaSoce(id);
}

/**
 * URLs públicas del SOCE (portal de contratación) por código corto de
 * proceso (p. ej. `SIE-HGLPS-2026-020-2038476`): llevan el ID NUMÉRICO
 * con la coma final DENTRO del valor codificado (`%2C`), tal como las
 * verifica el portal oficial (con el código completo la pestaña de
 * documentos devuelve solo el encabezado; con el numérico responde
 * públicamente). Con sufijo numérico de <4 dígitos, sin él o en códigos
 * `CE-…`, caen a la búsqueda de datos abiertos (ver
 * {@link urlSoceConConfianza}). No son
 * llamadas al backend de terceros.
 */
export function urlSercopTab(codigo: string): string {
  return urlSoceConConfianza(
    codigo,
    (id) =>
      `https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/ProcesoContratacion/tab.php?tab=6&id=${encodeURIComponent(`${id},`)}`,
  );
}

/** Datos del pliego de un proceso en el SOCE (o búsqueda de datos abiertos si el ID numérico no es confiable). */
export function urlSercopInfo(codigo: string): string {
  return urlSoceConConfianza(
    codigo,
    (id) =>
      `https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/PC/informacionProcesoContratacion2.cpe?idSoliCompra=${encodeURIComponent(`${id},`)}`,
  );
}

/** Preguntas y respuestas de un proceso en el SOCE (o búsqueda de datos abiertos si el ID numérico no es confiable). */
export function urlSercopPreguntas(codigo: string): string {
  return urlSoceConConfianza(
    codigo,
    (id) =>
      `https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/PC/pregunta.cpe?id=${encodeURIComponent(`${id},`)}&pagina=1`,
  );
}

function esUrlPermitida(url: string): boolean {
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    return false;
  }
  if (parsed.protocol !== "https:") return false;
  const host = parsed.hostname.toLowerCase();
  return host === "compraspublicas.gob.ec" || host.endsWith(".compraspublicas.gob.ec");
}

/**
 * Abre `url` en el navegador del sistema vía plugin-opener, SOLO si es
 * https y su host es `compraspublicas.gob.ec` o un subdominio. En caso
 * contrario rechaza con `Error("URL no permitida")` SIN llamar a openUrl
 * (defensa además de la capability, p. ej. para URLs de documentos).
 */
export function abrirEnlace(url: string): Promise<void> {
  if (!esUrlPermitida(url)) {
    return Promise.reject(new Error("URL no permitida"));
  }
  return openUrl(url);
}

/**
 * Normaliza un rechazo desconocido a `CommandError` SIN parsear strings:
 * si ya es un objeto con `codigo`/`mensaje` string (error del backend),
 * pasa tal cual; en cualquier otro caso (Error, string, null…) devuelve
 * el fallback indicado por el llamador.
 */
export function aCommandError(
  e: unknown,
  mensajeFallback: string,
): CommandError {
  if (
    typeof e === "object" &&
    e !== null &&
    "codigo" in e &&
    "mensaje" in e &&
    typeof (e as { codigo: unknown }).codigo === "string" &&
    typeof (e as { mensaje: unknown }).mensaje === "string"
  ) {
    return e as CommandError;
  }
  return { codigo: "ERROR", mensaje: mensajeFallback };
}
