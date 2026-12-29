import type { ProcesoResumen } from "./types";

/** Código de orden de catálogo (`CE-<dígitos>`) presente en un texto. */
export function normalizarCodigoCe(texto: string): string | null {
  const coincidencia = texto.toUpperCase().match(/CE-\d+/);
  return coincidencia === null ? null : coincidencia[0];
}

/** Códigos CE que ya lista el API de compras públicas (OCID o título del
 * proceso, p. ej. `ocds-…-CE-20260003014667-282237`). Sirve para no repetir
 * en pantalla las órdenes de catálogo que el API ya trajo. */
export function codigosCatalogoDe(
  procesos: readonly ProcesoResumen[],
): string[] {
  const codigos = new Set<string>();
  for (const proceso of procesos) {
    for (const texto of [proceso.ocid, proceso.titulo ?? ""]) {
      const codigo = normalizarCodigoCe(texto);
      if (codigo !== null) {
        codigos.add(codigo);
      }
    }
  }
  return [...codigos];
}
