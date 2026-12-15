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
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  Alert,
  CommandError,
  PipelineCard,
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

/**
 * Portal oficial (datos abiertos) del SERCOP. Es una CONSTANTE: el payload
 * del SERCOP no trae URL por proceso (la raíz `uri` es este portal
 * genérico), así que jamás se abre una URL proveniente del backend.
 */
export const PORTAL_OFICIAL =
  "https://portal.compraspublicas.gob.ec/sercop/datos_abiertos/";

/**
 * Abre `url` en el navegador del sistema vía plugin-opener.
 * El llamador debe pasar SOLO constantes propias (p. ej. `PORTAL_OFICIAL`);
 * la capability limita los hosts permitidos a `*.compraspublicas.gob.ec`.
 */
export function abrirEnlace(url: string): Promise<void> {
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
