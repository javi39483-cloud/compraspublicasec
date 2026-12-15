import type { SearchParams } from "./types";

/** Entradas crudas del formulario de búsqueda (tal como están en los inputs). */
export interface EntradasBusqueda {
  ano: string;
  texto: string;
  entidad: string;
  proveedor: string;
  tipo: string;
  metodo: string;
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
 * `metodo` (código OCP) vacío → `undefined` (sin filtro `method`).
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
    metodo: textoOpcional(entradas.metodo),
  };
}

/** Parsea el input «Ir a la página»: entero >= 1 tras trim; si no, `null`. */
export function parsePaginaDestino(s: string): number | null {
  const recortado = s.trim();
  if (recortado === "") return null;
  const n = Number(recortado);
  return Number.isInteger(n) && n >= 1 ? n : null;
}

// ---------------------------------------------------------------------------
// Ínfimas: filtros/orden CLIENTE sobre la página ya consultada al SERCOP
// (el payload no admite provincia/cantón/fechas/montos del lado servidor).
// ---------------------------------------------------------------------------

/** Filtros cliente de la vista Ínfimas (valores crudos de los inputs). */
export interface FiltrosInfimas {
  provincia: string;
  canton: string;
  /** Fecha `yyyy-mm-dd` o `""` (sin cota inferior). */
  fechaDesde: string;
  /** Fecha `yyyy-mm-dd` o `""` (sin cota superior). */
  fechaHasta: string;
  /** Texto del input numérico o `""` (sin mínimo). */
  montoMin: string;
  /** Texto del input numérico o `""` (sin máximo). */
  montoMax: string;
}

/** Orden cliente de la vista Ínfimas. */
export type OrdenInfimas =
  | "recientes"
  | "antiguas"
  | "menorMonto"
  | "mayorMonto";

/** Vista mínima de un ítem para filtrar/ordenar (un `ProcesoResumen`). */
export interface ItemInfima {
  ocid: string;
  provincia: string | null;
  canton: string | null;
  fecha: string | null;
  monto_usd: number | null;
}

const REGEX_DIA = /^\d{4}-\d{2}-\d{2}/;

/** Día `yyyy-mm-dd` de una fecha ISO, o `null` si no empieza así. */
function diaDe(fecha: string | null): string | null {
  if (fecha == null) return null;
  const m = REGEX_DIA.exec(fecha);
  return m === null ? null : m[0];
}

/** Monto de filtro válido (finito, >= 0) o `undefined` si no aplica. */
function montoFiltro(texto: string): number | undefined {
  const recortado = texto.trim();
  if (recortado === "") return undefined;
  const n = Number(recortado);
  return Number.isFinite(n) && n >= 0 ? n : undefined;
}

/**
 * Aplica los filtros cliente (provincia, cantón, rango de fechas por día
 * ISO y rango de montos) a los ítems de UNA página. Con una cota activa,
 * los ítems sin fecha/monto válido quedan fuera. No muta la entrada.
 */
export function filtrarInfimas<T extends ItemInfima>(
  items: readonly T[],
  filtros: FiltrosInfimas,
): T[] {
  const desde = filtros.fechaDesde.trim();
  const hasta = filtros.fechaHasta.trim();
  const min = montoFiltro(filtros.montoMin);
  const max = montoFiltro(filtros.montoMax);
  return items.filter((it) => {
    if (filtros.provincia !== "" && it.provincia !== filtros.provincia) {
      return false;
    }
    if (filtros.canton !== "" && it.canton !== filtros.canton) {
      return false;
    }
    if (desde !== "" || hasta !== "") {
      const dia = diaDe(it.fecha);
      if (dia === null) return false;
      if (desde !== "" && dia < desde) return false;
      if (hasta !== "" && dia > hasta) return false;
    }
    if (min !== undefined || max !== undefined) {
      if (it.monto_usd === null || !Number.isFinite(it.monto_usd)) return false;
      if (min !== undefined && it.monto_usd < min) return false;
      if (max !== undefined && it.monto_usd > max) return false;
    }
    return true;
  });
}

function msFecha(fecha: string | null): number | null {
  if (fecha == null || fecha.trim() === "") return null;
  const ms = Date.parse(fecha);
  return Number.isFinite(ms) ? ms : null;
}

/**
 * Ordena una copia de los ítems. Los valores ausentes (sin fecha/monto)
 * van al final en cualquier modo; el desempate es por OCID ascendente.
 */
export function ordenarInfimas<T extends ItemInfima>(
  items: readonly T[],
  orden: OrdenInfimas,
): T[] {
  const clave = (it: T): number | null =>
    orden === "recientes" || orden === "antiguas"
      ? msFecha(it.fecha)
      : it.monto_usd !== null && Number.isFinite(it.monto_usd)
        ? it.monto_usd
        : null;
  const descendente = orden === "recientes" || orden === "mayorMonto";
  return [...items].sort((a, b) => {
    const ka = clave(a);
    const kb = clave(b);
    if (ka === null && kb === null) return a.ocid.localeCompare(b.ocid);
    if (ka === null) return 1;
    if (kb === null) return -1;
    if (ka !== kb) return descendente ? kb - ka : ka - kb;
    return a.ocid.localeCompare(b.ocid);
  });
}

/** Provincias distintas presentes en los ítems, ordenadas. */
export function provinciasDe(items: readonly ItemInfima[]): string[] {
  const valores = new Set<string>();
  for (const it of items) {
    const v = it.provincia?.trim() ?? "";
    if (v !== "") valores.add(v);
  }
  return [...valores].sort((a, b) => a.localeCompare(b, "es"));
}

/**
 * Cantones distintos presentes en los ítems; con provincia vigente, solo
 * los de esa provincia. Ordenados y sin vacíos.
 */
export function cantonesDe(
  items: readonly ItemInfima[],
  provincia: string,
): string[] {
  const valores = new Set<string>();
  for (const it of items) {
    if (provincia !== "" && it.provincia !== provincia) continue;
    const v = it.canton?.trim() ?? "";
    if (v !== "") valores.add(v);
  }
  return [...valores].sort((a, b) => a.localeCompare(b, "es"));
}

/** `yyyy-mm-dd` (partes LOCALES) de una fecha. */
export function isoLocal(fecha: Date): string {
  const dos = (n: number): string => String(n).padStart(2, "0");
  return `${fecha.getFullYear()}-${dos(fecha.getMonth() + 1)}-${dos(fecha.getDate())}`;
}

/** `yyyy-mm-dd` local de `dias` días ANTES de `desde` (cruza meses/año). */
export function isoLocalDiasAtras(desde: Date, dias: number): string {
  return isoLocal(
    new Date(desde.getFullYear(), desde.getMonth(), desde.getDate() - dias),
  );
}

/** ¿Hay algún filtro cliente activo? (para el conteo honesto de la vista). */
export function hayFiltrosCliente(filtros: FiltrosInfimas): boolean {
  return (
    filtros.provincia !== "" ||
    filtros.canton !== "" ||
    filtros.fechaDesde.trim() !== "" ||
    filtros.fechaHasta.trim() !== "" ||
    montoFiltro(filtros.montoMin) !== undefined ||
    montoFiltro(filtros.montoMax) !== undefined
  );
}

