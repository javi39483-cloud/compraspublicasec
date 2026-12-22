import type {
  BusquedaNecesidadSoce,
  ContratoProceso,
  FacturaProceso,
  ItemProceso,
  NecesidadSoce,
  SearchParams,
  TipoDocumento,
} from "./types";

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

/** Una fila de la comparación de precios pliego↔contrato. */
export interface FilaComparacionPrecios {
  descripcion: string | null;
  cpc: string | null;
  cantidad_pliego: number | null;
  precio_pliego: number | null;
  subtotal_pliego: number | null;
  cantidad_contrato: number | null;
  precio_contrato: number | null;
  subtotal_contrato: number | null;
  /** `(contrato − pliego) / pliego × 100` sobre subtotales; `null` si falta alguno o el del pliego es 0. */
  diferencia_pct: number | null;
}

/** Resultado de {@link compararPrecios}: filas en orden del pliego y totales por lado. */
export interface ComparacionPrecios {
  filas: FilaComparacionPrecios[];
  total_pliego: number | null;
  total_contrato: number | null;
}

function claveItem(item: ItemProceso): string {
  return `${(item.descripcion ?? "").trim().toLowerCase()}|${(item.codigo_cpc ?? "").trim().toLowerCase()}`;
}

function subtotalItem(item: ItemProceso | undefined): number | null {
  if (item === undefined || item.cantidad === null || item.precio_unitario === null) {
    return null;
  }
  return item.cantidad * item.precio_unitario;
}

/**
 * Compara precios del pliego (`itemsPliego`) contra el contrato
 * (`itemsContrato`). Cruce por ítem: primero por `id` exacto (recortado)
 * cuando ambos lados lo traen; luego por clave descripción+CPC
 * normalizada (minúsculas, trim) cuando hay descripción o CPC. Las filas
 * siguen el orden del pliego y los ítems solo-contrato van al final; el
 * lado faltante queda en `null`. Totales: suma de subtotales presentes
 * por lado (`null` si ninguno trae cantidad y precio).
 */
export function compararPrecios(
  itemsPliego: readonly ItemProceso[],
  itemsContrato: readonly ItemProceso[],
): ComparacionPrecios {
  const usadoContrato = new Array<boolean>(itemsContrato.length).fill(false);
  const cruce = new Array<number | undefined>(itemsPliego.length);

  const buscarLibre = (predicado: (item: ItemProceso) => boolean): number => {
    for (let j = 0; j < itemsContrato.length; j++) {
      const candidato = itemsContrato[j];
      if (!usadoContrato[j] && candidato !== undefined && predicado(candidato)) {
        return j;
      }
    }
    return -1;
  };

  // 1) Cruce por id exacto (ambos lados con id no vacío).
  itemsPliego.forEach((item, i) => {
    const id = item.id?.trim() ?? "";
    if (id === "") return;
    const j = buscarLibre((c) => (c.id?.trim() ?? "") === id);
    if (j >= 0) {
      cruce[i] = j;
      usadoContrato[j] = true;
    }
  });

  // 2) Cruce por descripción + CPC normalizados.
  itemsPliego.forEach((item, i) => {
    if (cruce[i] !== undefined) return;
    const clave = claveItem(item);
    if (clave === "|") return;
    const j = buscarLibre((c) => claveItem(c) === clave);
    if (j >= 0) {
      cruce[i] = j;
      usadoContrato[j] = true;
    }
  });

  const filas: FilaComparacionPrecios[] = [];
  const filaDesde = (
    pliego: ItemProceso | undefined,
    contrato: ItemProceso | undefined,
  ): FilaComparacionPrecios => {
    const subtotal_pliego = subtotalItem(pliego);
    const subtotal_contrato = subtotalItem(contrato);
    return {
      descripcion: pliego?.descripcion ?? contrato?.descripcion ?? null,
      cpc: pliego?.codigo_cpc ?? contrato?.codigo_cpc ?? null,
      cantidad_pliego: pliego?.cantidad ?? null,
      precio_pliego: pliego?.precio_unitario ?? null,
      subtotal_pliego,
      cantidad_contrato: contrato?.cantidad ?? null,
      precio_contrato: contrato?.precio_unitario ?? null,
      subtotal_contrato,
      diferencia_pct:
        subtotal_pliego !== null &&
        subtotal_pliego !== 0 &&
        subtotal_contrato !== null
          ? ((subtotal_contrato - subtotal_pliego) / subtotal_pliego) * 100
          : null,
    };
  };

  itemsPliego.forEach((item, i) => {
    const j = cruce[i];
    filas.push(filaDesde(item, j !== undefined ? itemsContrato[j] : undefined));
  });
  itemsContrato.forEach((item, j) => {
    if (!usadoContrato[j]) filas.push(filaDesde(undefined, item));
  });

  const sumaPresentes = (
    valores: (number | null)[],
  ): number | null => {
    const presentes = valores.filter((v): v is number => v !== null);
    return presentes.length === 0
      ? null
      : presentes.reduce((acc, v) => acc + v, 0);
  };

  return {
    filas,
    total_pliego: sumaPresentes(filas.map((f) => f.subtotal_pliego)),
    total_contrato: sumaPresentes(filas.map((f) => f.subtotal_contrato)),
  };
}

/**
 * Normaliza un texto para comparar palabras clave: trim, minúsculas y sin
 * diacríticos (NFD + marcas combinantes). Vacío ⇒ `""`.
 */
export function normalizarClave(texto: string): string {
  return texto
    .trim()
    .toLowerCase()
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "");
}

/**
 * Sugiere el tipo de un documento de cotejo desde su nombre (espejo de
 * `clasificar_tipo_documento` del backend, sin categoría): Estudio de
 * Mercado → Especificaciones Técnicas → Informe de Necesidad →
 * Términos de Referencia (incl. token `tdr` como segmento) → Pliego
 * (o `.ushay`) → Otro. Puro.
 */
export function sugerirTipoDocumento(nombre: string): TipoDocumento {
  const norm = normalizarClave(nombre);
  if (norm.includes("estudio de mercado") || norm.includes("estudio_mercado")) {
    return "Estudio de Mercado";
  }
  if (norm.includes("certificacion presupuestaria")) {
    return "Certificación Presupuestaria";
  }
  const segmentos = norm.split(/[^a-z0-9]+/);
  if (norm.includes("plan anual") || segmentos.includes("pac")) {
    return "PAC";
  }
  if (
    norm.includes("especificaciones tecnicas") ||
    norm.includes("especificacion tecnica")
  ) {
    return "Especificaciones Técnicas";
  }
  if (
    norm.includes("informe de necesidad") ||
    (norm.includes("informe") && norm.includes("necesidad"))
  ) {
    return "Informe de Necesidad";
  }
  if (norm.includes("terminos de referencia") || segmentos.includes("tdr")) {
    return "Términos de Referencia";
  }
  if (norm.includes("resolucion")) return "Resolución";
  if (norm.includes("garantia")) return "Garantía";
  if (norm.includes("oferta")) return "Oferta";
  if (norm.includes("pliego") || norm.includes("ushay")) return "Pliego";
  return "Otro";
}

/** Entradas crudas del formulario NIC (tal como están en los inputs). */
export interface EntradasConsultaNic {
  texto: string;
  entidad: string;
  provincia: string;
  canton: string;
  estado: string;
}

/**
 * Construye la consulta NIC para el backend desde el formulario:
 * recorta textos; vacío ⇒ `null` por campo (provincia/cantón `""` =
 * todas/os; estado `"todos"` = todos). Sin ningún criterio ⇒ `null`.
 * Puro.
 */
export function construirConsultaNic(
  entradas: EntradasConsultaNic,
): BusquedaNecesidadSoce | null {
  const limpio = (v: string): string | null => {
    const t = v.trim();
    return t === "" ? null : t;
  };
  const estadoCrudo = entradas.estado.trim();
  const consulta: BusquedaNecesidadSoce = {
    texto: limpio(entradas.texto),
    entidad: limpio(entradas.entidad),
    provincia: limpio(entradas.provincia),
    canton: limpio(entradas.canton),
    estado:
      estadoCrudo === "" || estadoCrudo === "todos" ? null : estadoCrudo,
  };
  return hayCriterioNic(consulta) ? consulta : null;
}

/** ¿La consulta NIC tiene al menos un criterio? (habilita «Buscar»). */
export function hayCriterioNic(consulta: BusquedaNecesidadSoce | null): boolean {
  return (
    consulta !== null &&
    (consulta.texto !== null ||
      consulta.entidad !== null ||
      consulta.provincia !== null ||
      consulta.canton !== null ||
      consulta.estado !== null)
  );
}

/** ¿El término parece un código CPC (solo dígitos ≥4, o dígitos con puntos)? */
export function esTerminoCpc(termino: string): boolean {
  const limpio = termino.trim();
  if (!/^\d+(\.\d+)*$/.test(limpio)) return false;
  const digitos = limpio.replace(/\./g, "").length;
  return digitos >= 4 || limpio.includes(".");
}

/** Campos de un proceso contra los que se prueba la palabra clave. */
export interface CamposPalabraClave {
  titulo: string | null;
  entidad: string | null;
  ocid: string;
  cpc_codes: readonly string[];
  productos?: readonly string[] | null;
}

/**
 * ¿La palabra clave (normalizada) aparece en título, entidad, código,
 * CPCs o productos del proceso? Término vacío ⇒ `true` (sin filtro).
 * OJO: en las búsquedas OCDS el servidor ya busca en título/productos
 * (verificado en vivo), así que esto se usa para exhibir el producto
 * coincidente y para filtrar filas ya traídas de IC/NIC, no para
 * re-filtrar lo que el servidor devolvió por `search`.
 */
export function coincidePalabraClave(
  campos: CamposPalabraClave,
  termino: string,
): boolean {
  const clave = normalizarClave(termino);
  if (clave === "") return true;
  const candidatos: (string | null | undefined)[] = [
    campos.titulo,
    campos.entidad,
    campos.ocid,
    ...campos.cpc_codes,
    ...(campos.productos ?? []),
  ];
  return candidatos.some(
    (c) => c != null && normalizarClave(c).includes(clave),
  );
}

/** Primer producto que contiene la palabra clave (para la línea «Producto: …»); `null` si ninguno. */
export function primerProductoCoincidente(
  productos: readonly string[] | null | undefined,
  termino: string,
): string | null {
  const clave = normalizarClave(termino);
  if (clave === "" || productos == null) return null;
  return (
    productos.find((p) => normalizarClave(p).includes(clave)) ?? null
  );
}

/** Filtro cliente de estado del proceso (el listado `search_ocds` no acepta parámetro de estado — verificado en vivo). */
export type FiltroEstado = "todos" | "en_curso" | "finalizados";

const ESTADOS_EN_CURSO = new Set(["active", "en curso", "en_curso"]);
const ESTADOS_FINALIZADOS = new Set([
  "terminated",
  "complete",
  "completed",
  "successful",
  "cancelled",
  "canceled",
  "finalizada",
  "finalizado",
  "terminado",
  "terminada",
]);

/**
 * ¿`estado` (crudo OCDS: `active`, `terminated`, … o texto tipo NIC
 * «En Curso») cae en el filtro elegido? Con `todos` siempre `true`.
 * Sin estado (`null`) solo pasa con `todos`: el listado de búsqueda
 * live no trae el campo, así que un filtro activo puede mostrar cero
 * hasta que el registro lo exponga (se avisa en la UI y se auto-rellena
 * con páginas siguientes, igual que la exclusión de catálogo).
 */
export function coincideEstado(
  estado: string | null | undefined,
  filtro: FiltroEstado,
): boolean {
  if (filtro === "todos") return true;
  const clave = normalizarClave(estado ?? "");
  if (clave === "") return false;
  return filtro === "en_curso"
    ? ESTADOS_EN_CURSO.has(clave)
    : ESTADOS_FINALIZADOS.has(clave);
}

/** Una divergencia de precio unitario entre pliego y contrato. */
export interface DivergenciaPrecio {
  descripcion: string | null;
  precioPliego: number;
  precioContrato: number;
}

/** Resumen de contrato/facturación para la sección de comparación. */
export interface ResumenComparacionContrato {
  /** Filas con precio en ambos lados y valores distintos (orden del pliego). */
  divergencias: DivergenciaPrecio[];
  numDivergencias: number;
  /** `contrato.monto` o, sin él, la suma de subtotales de contrato; `null` si ninguno. */
  totalContrato: number | null;
  /** Suma de montos de facturas con monto; `null` si ninguna. */
  totalFacturado: number | null;
  /** `totalFacturado / totalContrato × 100` (1 decimal); `null` si falta alguno o el contrato es 0. */
  pctFacturado: number | null;
}

/**
 * Resume la comparación pliego↔contrato para la ficha: divergencias de
 * precio unitario, total contratado y porcentaje facturado. Puro.
 */
export function resumenComparacionContrato(
  filas: readonly FilaComparacionPrecios[],
  contrato: ContratoProceso | null | undefined,
  facturas: readonly FacturaProceso[],
): ResumenComparacionContrato {
  const divergencias: DivergenciaPrecio[] = [];
  for (const fila of filas) {
    if (
      fila.precio_pliego !== null &&
      fila.precio_contrato !== null &&
      fila.precio_pliego !== fila.precio_contrato
    ) {
      divergencias.push({
        descripcion: fila.descripcion,
        precioPliego: fila.precio_pliego,
        precioContrato: fila.precio_contrato,
      });
    }
  }
  const sumaPresentes = (valores: (number | null)[]): number | null => {
    const presentes = valores.filter((v): v is number => v !== null);
    return presentes.length === 0
      ? null
      : presentes.reduce((acc, v) => acc + v, 0);
  };
  const totalContrato =
    contrato?.monto ??
    sumaPresentes(filas.map((f) => f.subtotal_contrato));
  const totalFacturado = sumaPresentes(facturas.map((f) => f.monto));
  const pctFacturado =
    totalContrato !== null &&
    totalContrato > 0 &&
    totalFacturado !== null
      ? Math.round((totalFacturado / totalContrato) * 1000) / 10
      : null;
  return {
    divergencias,
    numDivergencias: divergencias.length,
    totalContrato,
    totalFacturado,
    pctFacturado,
  };
}

/** Filtros cliente del listado NIC (sobre las filas ya traídas del SOCE). */
export interface FiltrosNecesidad {
  termino: string;
  provincia: string;
  canton: string;
  entidad: string;
  estado: string;
}

/**
 * ¿La necesidad coincide con la palabra de búsqueda en cualquiera de
 * sus campos visibles (código, descripción, entidad, provincia, cantón,
 * tipo o estado), sin distinguir caso ni tildes? Término vacío ⇒ `true`.
 */
export function coincideTerminoNic(n: NecesidadSoce, termino: string): boolean {
  const clave = normalizarClave(termino);
  if (clave === "") return true;
  const campos: (string | null | undefined)[] = [
    n.codigo,
    n.descripcion,
    n.entidad,
    n.provincia,
    n.canton,
    n.tipo_necesidad,
    n.estado,
  ];
  return campos.some((c) => c != null && normalizarClave(c).includes(clave));
}

/**
 * Filtra las necesidades traídas por término (cualquier campo), entidad
 * (contiene, normalizado), provincia/cantón (iguales sin caso) y estado
 * (`"todos"` o igualdad sin caso). No muta la entrada.
 */
export function filtrarNecesidades<T extends NecesidadSoce>(
  filas: readonly T[],
  filtros: FiltrosNecesidad,
): T[] {
  const entidadClave = normalizarClave(filtros.entidad);
  const igual = (a: string | null | undefined, b: string) =>
    (a ?? "").trim().toLowerCase() === b.trim().toLowerCase();
  return filas.filter(
    (n) =>
      coincideTerminoNic(n, filtros.termino) &&
      (filtros.provincia === "" || igual(n.provincia, filtros.provincia)) &&
      (filtros.canton === "" || igual(n.canton, filtros.canton)) &&
      (entidadClave === "" ||
        normalizarClave(n.entidad ?? "").includes(entidadClave)) &&
      (filtros.estado === "todos" || igual(n.estado, filtros.estado)),
  );
}

/**
 * Pagina una lista en memoria (p. ej. preguntas del SOCE en la ficha):
 * `porPagina` (defecto 5; no válido ⇒ 5), `pagina` clampeada a
 * `1..total_paginas` (no finita ⇒ 1; fracciones se truncan). Vacío ⇒
 * `{ segmento: [], pagina_actual: 1, total_paginas: 0 }`. No muta la entrada.
 */
export function paginarEntradas<T>(
  items: readonly T[],
  pagina: number,
  porPagina = 5,
): { segmento: T[]; pagina_actual: number; total_paginas: number } {
  if (items.length === 0) {
    return { segmento: [], pagina_actual: 1, total_paginas: 0 };
  }
  const porPaginaEfectiva =
    Number.isFinite(porPagina) && porPagina > 0 ? Math.floor(porPagina) : 5;
  const total_paginas = Math.ceil(items.length / porPaginaEfectiva);
  const pedida = Number.isFinite(pagina) ? Math.floor(pagina) : 1;
  const pagina_actual = Math.min(Math.max(1, pedida), total_paginas);
  const inicio = (pagina_actual - 1) * porPaginaEfectiva;
  return {
    segmento: items.slice(inicio, inicio + porPaginaEfectiva),
    pagina_actual,
    total_paginas,
  };
}

/** Parsea el input «Ir a la página»: entero >= 1 tras trim; si no, `null`. */
export function parsePaginaDestino(s: string): number | null {
  const recortado = s.trim();
  if (recortado === "") return null;
  const n = Number(recortado);
  return Number.isInteger(n) && n >= 1 ? n : null;
}


