/**
 * Formateo puro para la UI (sin dependencias del DOM).
 * Determinista: `cuentaRegresiva` recibe el instante actual inyectado.
 */

function dosDigitos(n: number): string {
  return String(n).padStart(2, "0");
}

const PREFIJO_OCID_SERCOP = "ocds-5wno2w-";

/**
 * Código visible de un OCID/código: quita el prefijo conocido del
 * publicador SERCOP (`ocds-5wno2w-`; otros prefijos genéricos quedan
 * intactos) y TAMBIÉN el segmento final `-{dígitos}` cuando ese segmento
 * es todo dígitos ASCII de longitud ≥ 4: es el ID interno de solicompra,
 * no parte del código del proceso que publica la entidad (p. ej.
 * `SIE-DP13S-2026-014-479937` → `SIE-DP13S-2026-014`;
 * `SIE-HPDA-2025-026-2728` → `SIE-HPDA-2025-026`). Con <4 dígitos el
 * segmento se conserva (`…-001` queda intacto), y los códigos `CE-…`
 * nunca se recortan (su orden de catálogo es parte del código:
 * `CE-20260002969199-2455` queda entero). Solo presentación: el código
 * crudo y la derivación/enlaces SOCE no cambian (su regla de confianza
 * sigue exigiendo ≥6 dígitos). Vacío/espacios → `"—"`.
 */
export function codigoProcesoVisible(ocid: string): string {
  const recortado = ocid.trim();
  if (recortado === "") return "—";
  let sinPrefijo = recortado.toLowerCase().startsWith(PREFIJO_OCID_SERCOP)
    ? recortado.slice(PREFIJO_OCID_SERCOP.length)
    : recortado;
  sinPrefijo = sinPrefijo.trim();
  const partes = sinPrefijo.split("-");

  // CE-<dígitos>[-<sufijo interno>] → CE-<dígitos>
  if (
    partes.length >= 2 &&
    partes[0].toLowerCase() === "ce" &&
    /^\d{10,}$/.test(partes[1] ?? "")
  ) {
    return `CE-${partes[1]}`;
  }
  // NIC se conserva intacto.
  if (sinPrefijo.toLowerCase().startsWith("nic-")) {
    return sinPrefijo;
  }

  // Sufijo interno: último segmento numérico >= 1000 y existe un año (4 dígitos).
  // El consecutivo del proceso (p. ej. 00002) NO se recorta.
  const ultimo = partes[partes.length - 1] ?? "";
  const hayAnio = partes.slice(0, -1).some((p) => /^\d{4}$/.test(p));
  if (
    partes.length >= 4 &&
    /^\d+$/.test(ultimo) &&
    Number(ultimo) >= 1000 &&
    hayAnio
  ) {
    return partes.slice(0, -1).join("-");
  }
  return sinPrefijo;
}

/**
 * OCID sin el prefijo del publicador SERCOP, SIN recorte de exhibición:
 * conserva el sufijo numérico completo porque es la entrada de la
 * derivación SOCE (id numérico) y de la búsqueda por código. Para
 * MOSTRAR el código usar {@link codigoProcesoVisible}.
 */
export function ocidSinPrefijoSercop(ocid: string): string {
  const recortado = ocid.trim();
  return recortado.toLowerCase().startsWith(PREFIJO_OCID_SERCOP)
    ? recortado.slice(PREFIJO_OCID_SERCOP.length)
    : recortado;
}

/**
 * ¿El texto ES un código de proceso (sin espacios, segmentos con guiones
 * y sufijo final numérico largo o prefijo `ocds-`)? Algunos listados
 * traen el código completo como «título» del proceso: esos casos deben
 * exhibirse recortados vía {@link codigoProcesoVisible}, no verbatim.
 * Los títulos reales con espacios nunca califican.
 */
export function pareceCodigoProceso(texto: string): boolean {
  const limpio = texto.trim();
  if (limpio === "" || /\s/.test(limpio)) return false;
  if (limpio.toLowerCase().startsWith(PREFIJO_OCID_SERCOP)) return true;
  const partes = limpio.split("-");
  if (partes.length < 3) return false;
  const ultimo = partes[partes.length - 1] ?? "";
  return ultimo.length >= 4 && /^\d+$/.test(ultimo);
}

/**
 * Título exhibible de un proceso: si el título traído es en realidad el
 * código (con sufijo de solicompra), se muestra recortado; si es texto
 * real se respeta; sin título se deriva del OCID con
 * {@link codigoProcesoVisible}.
 */
export function tituloProcesoVisible(
  titulo: string | null | undefined,
  ocid: string,
  objeto?: string | null,
): string {
  const limpio = titulo?.trim() ?? "";
  if (limpio !== "" && !pareceCodigoProceso(limpio)) return titulo as string;
  const obj = objeto?.trim() ?? "";
  if (obj !== "" && !pareceCodigoProceso(obj)) return obj;
  return codigoProcesoVisible(limpio !== "" ? limpio : ocid);
}

/**
 * ¿La URL es https del host público del SOCE (`www.compraspublicas.gob.ec`)?
 * Solo esas URLs de documentos se pueden previsualizar/analizar desde la
 * app; el resto se abre con el navegador.
 */
export function esUrlSoce(url: string): boolean {
  try {
    const u = new URL(url);
    return (
      u.protocol === "https:" &&
      u.hostname.toLowerCase() === "www.compraspublicas.gob.ec"
    );
  } catch {
    return false;
  }
}

/**
 * ¿Es un proceso de catálogo electrónico? Verdadero si el código (recortado,
 * sin importar caso) empieza con `CE-` o si el tipo de proceso normalizado
 * (minúsculas, sin diacríticos) contiene «catalogo electronico». Nulos o
 * vacíos → `false`. Los CE no tienen ficha/pestañas en el SOCE.
 */
export function esCatalogoElectronico(
  codigo: string | null | undefined,
  tipoProceso?: string | null,
): boolean {
  let cod = codigo?.trim() ?? "";
  if (cod.toLowerCase().startsWith(PREFIJO_OCID_SERCOP)) {
    cod = cod.slice(PREFIJO_OCID_SERCOP.length).trim();
  }
  if (cod !== "" && cod.toUpperCase().startsWith("CE-")) return true;
  if (tipoProceso == null || tipoProceso.trim() === "") return false;
  return claveMetodo(tipoProceso).includes("catalogo-electronico");
}

/** Clave normalizada para mapear métodos: minúsculas, sin diacríticos, guiones. */
function claveMetodo(metodo: string): string {
  return metodo
    .trim()
    .toLowerCase()
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .replace(/[\s_]+/g, "-")
    .replace(/-+/g, "-")
    .replace(/^-+|-+$/g, "");
}

const ETIQUETAS_METODO: Readonly<Record<string, string>> = {
  direct: "Contratación directa",
  "contratacion-directa": "Contratación directa",
  open: "Abierto",
  selective: "Selectivo",
  limited: "Limitado",
  sie: "Subasta inversa electrónica",
  "subasta-inversa": "Subasta inversa electrónica",
  "subasta-inversa-electronica": "Subasta inversa electrónica",
  licitacion: "Licitación",
  lic: "Licitación",
  cotizacion: "Cotización",
  cot: "Cotización",
  "menor-cuantia": "Menor cuantía",
  "infima-cuantia": "Ínfima cuantía",
  "lista-corta": "Lista corta",
  consultoria: "Consultoría",
  "consultoria-lista-corta": "Consultoría lista corta",
  "lista-corta-por-contratacion-directa-desierta":
    "Lista corta por contratación directa desierta",
  catalogo: "Catálogo electrónico",
  "catalogo-electronico": "Catálogo electrónico",
  concurso: "Concurso público",
  "concurso-publico": "Concurso público",
  "regimen-especial": "Régimen especial",
  "cuadro-comparativo": "Cuadro comparativo",
};

/**
 * Etiqueta en español de un método/código. Nulo/vacío → `"—"`.
 * Normaliza (minúsculas, sin tildes, espacios/guiones bajos → guión) y mapea
 * códigos OCP y nombres en español conocidos; desconocido → texto original recortado.
 */
export function etiquetaMetodo(metodo: string | null | undefined): string {
  if (metodo == null || metodo.trim() === "") return "—";
  const etiqueta = ETIQUETAS_METODO[claveMetodo(metodo)];
  return etiqueta ?? metodo.trim();
}

const ETIQUETAS_CATEGORIA: Readonly<Record<string, string>> = {
  goods: "Bienes",
  works: "Obras",
  services: "Servicios",
};

/**
 * Etiqueta en español de la categoría principal OCDS
 * (`goods`/`works`/`services`). Normaliza caso/espacios/tildes;
 * desconocida → texto original recortado; null/vacío → `"—"`.
 */
export function etiquetaCategoria(codigo: string | null | undefined): string {
  if (codigo == null || codigo.trim() === "") return "—";
  const etiqueta = ETIQUETAS_CATEGORIA[claveMetodo(codigo)];
  return etiqueta ?? codigo.trim();
}

const ETIQUETAS_ESTADO_CONTRATO: Readonly<Record<string, string>> = {
  terminated: "Terminado",
  active: "Activo",
  cancelled: "Cancelado",
  pending: "Pendiente",
};

/**
 * Etiqueta en español del estado de un contrato OCDS
 * (`terminated`/`active`/`cancelled`/`pending`). Normaliza
 * caso/espacios/tildes; desconocido → texto original recortado;
 * null/vacío → `"—"`.
 */
export function etiquetaEstadoContrato(
  estado: string | null | undefined,
): string {
  if (estado == null || estado.trim() === "") return "—";
  const etiqueta = ETIQUETAS_ESTADO_CONTRATO[claveMetodo(estado)];
  return etiqueta ?? estado.trim();
}

const ETIQUETAS_ROL: Readonly<Record<string, string>> = {
  tenderer: "Oferente",
  supplier: "Proveedor adjudicado",
  buyer: "Entidad contratante",
  procuringentity: "Entidad contratante",
  funder: "Financiador",
};

/**
 * Etiqueta en español de un rol de parte OCDS. Normaliza
 * caso/espacios/tildes; desconocido → texto original recortado;
 * null/vacío → `"—"`.
 */
export function etiquetaRol(rol: string | null | undefined): string {
  if (rol == null || rol.trim() === "") return "—";
  const etiqueta = ETIQUETAS_ROL[claveMetodo(rol)];
  return etiqueta ?? rol.trim();
}

/** Tipo visible: prefiere `tipo_proceso`; si falta, etiqueta del método. */
export function etiquetaTipoProceso(p: {
  tipo_proceso?: string | null;
  metodo?: string | null;
}): string {
  const tipo = p.tipo_proceso?.trim() ?? "";
  if (tipo !== "") return tipo;
  return etiquetaMetodo(p.metodo);
}

/** Tipos oficiales de proceso (nombres exactos de la plataforma, en orden). */
export const TIPOS_PROCESO: readonly string[] = [
  "Asesoría y Patrocinio Jurídico",
  "Asesoría y Patrocinio Jurídico – Cons. puntuales y específicas",
  "Bienes y Servicios únicos",
  "Catálogo electrónico - Compra directa",
  "Comunicación Social – Contratación Directa",
  "Contratación de Seguros",
  "Contratacion directa",
  "Contratación Directa por Terminación Unilateral",
  "Contrataciones con empresas públicas internacionales",
  "Contratos entre Entidades Públicas o sus subsidiarias",
  "Obra artística, científica o literaria",
  "Repuestos o Accesorios",
  "Transporte de correo interno o internacional",
  "Comunicación Social – Proceso de Selección",
  "Lista corta",
  "Lista Corta por Contratación Directa Desierta",
  "Concurso publico",
  "Concurso Público por Contratación Directa Desierta",
  "Concurso Público por Lista Corta Desierta",
  "Cotización",
  "Licitación",
  "Licitación de Seguros",
  "Subasta Inversa Electrónica",
  "Catálogo electrónico - Gran compra mejor oferta",
  "Catálogo electrónico - Gran compra puja",
  "Catálogo electrónico - Mejor oferta",
  "Menor Cuantía",
  "Ínfima Cuantía",
  "Régimen Especial",
  "Procedimiento Especial",
];

/**
 * Tipos oficiales compatibles con la vía directa en la vista Ínfimas
 * (nombres exactos de la plataforma; «Contratacion directa» va sin tilde
 * tal como lo publica datos abiertos). El catálogo electrónico se pide
 * aparte con su tipo fijo, no desde esta lista.
 */
export const TIPOS_DIRECTOS: readonly string[] = [
  "Contratacion directa",
  "Contratación Directa por Terminación Unilateral",
  "Comunicación Social – Contratación Directa",
  "Bienes y Servicios únicos",
];

function fechaValida(iso: string | null | undefined): Date | null {
  if (iso == null || iso.trim() === "") return null;
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? null : d;
}

/** `12345.5` → `"$12,345.50"`; null/undefined/no finito → `"—"`. */
export function formatearUSD(
  valor: number | null | undefined,
): string {
  if (valor == null || !Number.isFinite(valor)) return "—";
  const agrupado = Math.abs(valor).toLocaleString("en-US", {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  });
  return `${valor < 0 ? "-" : ""}$${agrupado}`;
}

/**
 * Tamaño en bytes → `"512 B"`, `"1.5 KB"`, `"25 MB"`.
 * Entero si el valor redondeado (1 decimal) es entero; si no, 1 decimal.
 * null/undefined/no finito/negativo → `"—"`.
 */
export function formatearTamano(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes) || bytes < 0) return "—";
  const corto = (valor: number): string => {
    const r = Math.round(valor * 10) / 10;
    return Number.isInteger(r) ? String(r) : r.toFixed(1);
  };
  if (bytes < 1024) return `${corto(bytes)} B`;
  if (bytes < 1024 * 1024) return `${corto(bytes / 1024)} KB`;
  return `${corto(bytes / (1024 * 1024))} MB`;
}

/** ISO → `dd/mm/aaaa` (partes locales); inválido → `"—"`. */
export function formatearFecha(iso: string | null | undefined): string {
  const d = fechaValida(iso);
  if (d === null) return "—";
  return `${dosDigitos(d.getDate())}/${dosDigitos(d.getMonth() + 1)}/${d.getFullYear()}`;
}

/** ISO → `dd/mm/aaaa hh:mm` (partes locales); inválido → `"—"`. */
export function formatearFechaHora(iso: string | null | undefined): string {
  const d = fechaValida(iso);
  if (d === null) return "—";
  return `${dosDigitos(d.getDate())}/${dosDigitos(d.getMonth() + 1)}/${d.getFullYear()} ${dosDigitos(d.getHours())}:${dosDigitos(d.getMinutes())}`;
}

const MESES_CORTOS = [
  "ene",
  "feb",
  "mar",
  "abr",
  "may",
  "jun",
  "jul",
  "ago",
  "sep",
  "oct",
  "nov",
  "dic",
] as const;

/**
 * ISO → `d mmm aaaa, hh:mm` en hora local (p. ej. `10 dic 2026, 20:00`).
 * Día sin relleno; hora/minuto con relleno a 2 dígitos. Inválido → `"—"`.
 */
export function formatearFechaHoraCorta(
  iso: string | null | undefined,
): string {
  const d = fechaValida(iso);
  if (d === null) return "—";
  return `${d.getDate()} ${MESES_CORTOS[d.getMonth()]} ${d.getFullYear()}, ${dosDigitos(d.getHours())}:${dosDigitos(d.getMinutes())}`;
}

/**
 * Cuenta regresiva en días calendario (local):
 * futuro >1 `Cierra en N días`, 1 `Cierra mañana`, 0 `Cierra hoy`;
 * pasado: `Cerró hace N días`, 1 `Cerró ayer`, 0 `Cerró hoy`.
 * ISO inválido/ausente → `null`.
 */
export function cuentaRegresiva(
  iso: string | null | undefined,
  ahoraMs: number,
): string | null {
  const d = fechaValida(iso);
  if (d === null || !Number.isFinite(ahoraMs)) return null;
  const ahora = new Date(ahoraMs);
  const inicio = (x: Date): number =>
    new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const dias = Math.round((inicio(d) - inicio(ahora)) / 86_400_000);
  if (dias > 1) return `Cierra en ${dias} días`;
  if (dias === 1) return "Cierra mañana";
  if (dias === 0) return "Cierra hoy";
  if (dias === -1) return "Cerró ayer";
  return `Cerró hace ${-dias} días`;
}
