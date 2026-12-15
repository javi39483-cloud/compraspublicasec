import type { ProcesoResumen, SearchParams } from "./types";

/**
 * Filtra por método sobre la página ya descargada (el SERCOP no filtra
 * por método en `search_ocds`).
 *
 * `metodo` vacío (o solo espacios) → todos. Si hay filtro activo, los
 * procesos con `metodo` nulo quedan excluidos. Comparación exacta tras
 * trim + minúsculas en ambos lados.
 */
export function filtrarPorMetodo(
  procesos: ProcesoResumen[],
  metodo: string,
): ProcesoResumen[] {
  const buscado = metodo.trim().toLowerCase();
  if (buscado === "") return procesos;
  return procesos.filter(
    (p) => p.metodo !== null && p.metodo.trim().toLowerCase() === buscado,
  );
}

/** Entradas crudas del formulario de búsqueda (tal como están en los inputs). */
export interface EntradasBusqueda {
  ano: string;
  texto: string;
  entidad: string;
  proveedor: string;
}

function textoOpcional(valor: string): string | undefined {
  const recortado = valor.trim();
  return recortado === "" ? undefined : recortado;
}

/**
 * Construye los `SearchParams` desde las entradas del formulario.
 * Año no entero o fuera de 2000..2100 → `null` (sin llamada a la API).
 * Textos con trim; vacío → `undefined`. Página con clamp mínimo 1.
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
  };
}

/** Parsea el input «Ir a la página»: entero >= 1 tras trim; si no, `null`. */
export function parsePaginaDestino(s: string): number | null {
  const recortado = s.trim();
  if (recortado === "") return null;
  const n = Number(recortado);
  return Number.isInteger(n) && n >= 1 ? n : null;
}
