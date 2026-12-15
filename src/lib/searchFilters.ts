import type { ProcesoResumen } from "./types";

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
