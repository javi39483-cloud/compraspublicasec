/**
 * Barrel file for src/lib - consolidated exports for improved DX.
 * Allows importing commonly used types and utilities from a single entry point.
 *
 * Usage:
 *   import { SearchParams, ProcesoResumen, AnalisisIA, CpcSettings } from "@/lib";
 *   import { useTauriCommand } from "@/lib/useTauriCommand";
 *   import { formatearUSD, formatearFecha } from "@/lib/format";
 */

// Types - use export type for isolatedModules compatibility
export type { SearchParams } from "./types";
export type { ProcesoResumen } from "./types";
export type { AnalisisIA } from "./types";
export type { CpcSettings } from "./types";
export type { CommandError } from "./types";

// API Wrappers
export * from "./api";
export { useTauriCommand } from "./useTauriCommand";

// Formatting - actual exports from format.ts
export { formatearUSD } from "./format";
export { formatearFecha } from "./format";
export { codigoProcesoVisible } from "./format";
export { esCatalogoElectronico } from "./format";
export { pareceCodigoProceso } from "./format";
export { tituloProcesoVisible } from "./format";
export { esUrlSoce } from "./format";

// Geography
export { PROVINCIAS_EC } from "./geoEcuador";
export { cantonesDeProvincia } from "./geoEcuador";

// Reports
export { veredictoDe } from "./informe";
export { semaforoDe } from "./informe";
export { generarInformeCompleto } from "./informe";

// Search Filters - actual function names
export { construirConsultaNic } from "./searchFilters";
export { coincideEstado } from "./searchFilters";
export { coincidePalabraClave } from "./searchFilters";
export { coincideTerminoNic } from "./searchFilters";
export { hayCriterioNic } from "./searchFilters";
export { construirParams } from "./searchFilters";
export { filtrarNecesidades } from "./searchFilters";
export { normalizarClave } from "./searchFilters";
export { esTerminoCpc } from "./searchFilters";
export { parsePaginaDestino } from "./searchFilters";
export { resumenComparacionContrato } from "./searchFilters";
export { sugerirTipoDocumento } from "./searchFilters";

// Note: dosDigitos es interno a format.ts, no exportado.
// contarPalabras también es interno.
