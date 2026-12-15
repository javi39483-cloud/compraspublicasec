import type { SearchParams } from "./types";

/** Entradas crudas del formulario de búsqueda (tal como están en los inputs). */
export interface EntradasBusqueda {
  ano: string;
  texto: string;
  entidad: string;
  proveedor: string;
  tipo: string;
}

function textoOpcional(valor: string): string | undefined {
  const recortado = valor.trim();
  return recortado === "" ? undefined : recortado;
}

/**
 * Construye los `SearchParams` desde las entradas del formulario.
 * Año no entero o fuera de 2000..2100 → `null` (sin llamada a la API).
 * Textos con trim; vacío → `undefined`. Página con clamp mínimo 1.
 * `tipo` (nombre oficial) vacío → `undefined` (sin filtro `type` en el SERCOP).
 */
export function construirParams(
  entradas: EntradasBusqueda,
  pagina: number,
): SearchParams | null {
  const anoNum = Number(entradas.ano);
  if (!Number.isInteger(anoNum) || anoNum < 2000 || anoNum > 2100) {
    return null;
  }
  return {
    year: anoNum,
    page: Math.max(1, pagina),
    search: textoOpcional(entradas.texto),
    buyer: textoOpcional(entradas.entidad),
    supplier: textoOpcional(entradas.proveedor),
    tipo: textoOpcional(entradas.tipo),
  };
}

/** Parsea el input «Ir a la página»: entero >= 1 tras trim; si no, `null`. */
export function parsePaginaDestino(s: string): number | null {
  const recortado = s.trim();
  if (recortado === "") return null;
  const n = Number(recortado);
  return Number.isInteger(n) && n >= 1 ? n : null;
}
