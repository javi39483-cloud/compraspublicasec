import { describe, expect, it } from "vitest";
import {
  TIPOS_DIRECTOS,
  TIPOS_PROCESO,
  codigoProcesoVisible,
  esCatalogoElectronico,
  cuentaRegresiva,
  esUrlSoce,
  etiquetaCategoria,
  ocidSinPrefijoSercop,
  pareceCodigoProceso,
  tituloProcesoVisible,
  etiquetaEstadoContrato,
  etiquetaMetodo,
  etiquetaRol,
  etiquetaTipoProceso,
  formatearFecha,
  formatearFechaHora,
  formatearFechaHoraCorta,
  formatearTamano,
  formatearUSD,
} from "../lib/format";

describe("formatearUSD", () => {
  it("agrupa en-US con 2 decimales", () => {
    expect(formatearUSD(12345.5)).toBe("$12,345.50");
    expect(formatearUSD(103723.2)).toBe("$103,723.20");
    expect(formatearUSD(1000000)).toBe("$1,000,000.00");
  });

  it("cero se muestra como $0.00", () => {
    expect(formatearUSD(0)).toBe("$0.00");
  });

  it("null/undefined/no finitos → —", () => {
    expect(formatearUSD(null)).toBe("—");
    expect(formatearUSD(undefined)).toBe("—");
    expect(formatearUSD(Number.NaN)).toBe("—");
    expect(formatearUSD(Number.POSITIVE_INFINITY)).toBe("—");
  });
});

describe("formatearFecha", () => {
  it("formatea dd/mm/aaaa con partes locales", () => {
    // Mediodía UTC: en UTC-5 (Ecuador) sigue siendo el mismo día local.
    expect(formatearFecha("2026-02-05T17:00:00Z")).toBe("05/02/2026");
    expect(formatearFecha("2026-12-31T17:00:00Z")).toBe("31/12/2026");
  });

  it("inválida o ausente → —", () => {
    expect(formatearFecha(null)).toBe("—");
    expect(formatearFecha(undefined)).toBe("—");
    expect(formatearFecha("")).toBe("—");
    expect(formatearFecha("no-es-fecha")).toBe("—");
  });
});

describe("formatearFechaHora", () => {
  it("formatea dd/mm/aaaa hh:mm", () => {
    expect(formatearFechaHora("2026-12-15T17:05:00Z")).toMatch(
      /^15\/12\/2026 \d{2}:\d{2}$/,
    );
  });

  it("inválida o ausente → —", () => {
    expect(formatearFechaHora(null)).toBe("—");
    expect(formatearFechaHora("basura")).toBe("—");
  });
});

describe("formatearFechaHoraCorta", () => {
  it("formatea `d mmm aaaa, hh:mm` en hora local (construido desde componentes locales)", () => {
    // Determinista en cualquier zona horaria: el ISO se construye de la
    // misma hora local que se espera ver de vuelta.
    const iso = new Date(2026, 11, 10, 20, 0, 0).toISOString();
    expect(formatearFechaHoraCorta(iso)).toBe("10 dic 2026, 20:00");
  });

  it("con offset -05:00 formatea la hora LOCAL del instante (sin asumir la zona)", () => {
    // La expectativa se deriva de la conversión local independiente en el
    // test (no se asume que la máquina esté en UTC-5).
    const MESES = ["ene","feb","mar","abr","may","jun","jul","ago","sep","oct","nov","dic"];
    const d = new Date("2026-12-10T20:00:00-05:00");
    const pad = (n: number): string => String(n).padStart(2, "0");
    const esperado = `${d.getDate()} ${MESES[d.getMonth()]} ${d.getFullYear()}, ${pad(d.getHours())}:${pad(d.getMinutes())}`;
    expect(formatearFechaHoraCorta("2026-12-10T20:00:00-05:00")).toBe(esperado);
  });

  it("rellena hora/minuto a 2 dígitos y no rellena el día", () => {
    const medianoche = new Date(2026, 0, 5, 0, 5, 0).toISOString();
    expect(formatearFechaHoraCorta(medianoche)).toBe("5 ene 2026, 00:05");
  });

  it("inválida o ausente → —", () => {
    expect(formatearFechaHoraCorta(null)).toBe("—");
    expect(formatearFechaHoraCorta(undefined)).toBe("—");
    expect(formatearFechaHoraCorta("")).toBe("—");
    expect(formatearFechaHoraCorta("no-es-fecha")).toBe("—");
  });
});

describe("formatearTamano", () => {
  it("bytes enteros sin decimales", () => {
    expect(formatearTamano(0)).toBe("0 B");
    expect(formatearTamano(512)).toBe("512 B");
    expect(formatearTamano(1023)).toBe("1023 B");
  });

  it("KB y MB: entero sin decimales, fracción con 1 decimal", () => {
    expect(formatearTamano(1024)).toBe("1 KB");
    expect(formatearTamano(1536)).toBe("1.5 KB");
    expect(formatearTamano(1048576)).toBe("1 MB");
    expect(formatearTamano(26214400)).toBe("25 MB");
    expect(formatearTamano(1572864)).toBe("1.5 MB");
  });

  it("null/negativo/no finito → —", () => {
    expect(formatearTamano(null)).toBe("—");
    expect(formatearTamano(undefined)).toBe("—");
    expect(formatearTamano(-1)).toBe("—");
    expect(formatearTamano(Number.NaN)).toBe("—");
    expect(formatearTamano(Number.POSITIVE_INFINITY)).toBe("—");
  });
});

describe("codigoProcesoVisible", () => {
  it("quita solo el prefijo SERCOP conocido", () => {
    expect(codigoProcesoVisible("ocds-5wno2w-SIE-UPEC-2-001")).toBe("SIE-UPEC-2-001");
    expect(codigoProcesoVisible("OCDS-5WNO2W-SIE-1")).toBe("SIE-1");
  });

  it("otros prefijos quedan intactos y recorta espacios", () => {
    expect(codigoProcesoVisible("ocds-OTRO-x")).toBe("ocds-OTRO-x");
    expect(codigoProcesoVisible("  CE-1  ")).toBe("CE-1");
  });

  it("vacío → —", () => {
    expect(codigoProcesoVisible("")).toBe("—");
    expect(codigoProcesoVisible("   ")).toBe("—");
  });

  it("quita el sufijo de solicompra con ≥4 dígitos (CE-… nunca se recorta)", () => {
    expect(codigoProcesoVisible("SIE-DP13S-2026-014-479937")).toBe(
      "SIE-DP13S-2026-014",
    );
    expect(codigoProcesoVisible("SIE-HGLPS-2026-020-2038476")).toBe(
      "SIE-HGLPS-2026-020",
    );
    expect(codigoProcesoVisible("SIE-HPDA-2025-026-2728")).toBe(
      "SIE-HPDA-2025-026",
    );
    expect(codigoProcesoVisible("ocds-5wno2w-SIE-HPDA-2025-026-2728")).toBe(
      "SIE-HPDA-2025-026",
    );
    expect(codigoProcesoVisible("ocds-5wno2w-SIE-DP13S-2026-014-479937")).toBe(
      "SIE-DP13S-2026-014",
    );
    // 4 y 5 dígitos también se quitan (antes el umbral era ≥6: el caso
    // GADCM-21126, antes conservado, ahora se recorta por la nueva regla).
    expect(codigoProcesoVisible("SIE-GADCM-2025-005-21126")).toBe(
      "SIE-GADCM-2025-005",
    );
    expect(codigoProcesoVisible("SIE-X-2026-001-1234")).toBe("SIE-X-2026-001");
    // CE-… conserva siempre su orden completo, sin importar los dígitos.
    expect(codigoProcesoVisible("CE-20260002969199-2455")).toBe(
      "CE-20260002969199-2455",
    );
    expect(codigoProcesoVisible("ocds-5wno2w-CE-20260002969199-2455")).toBe(
      "CE-20260002969199-2455",
    );
    // 3 dígitos nunca se quita.
    expect(codigoProcesoVisible("SIE-CNT-005-2009-001")).toBe(
      "SIE-CNT-005-2009-001",
    );
    // Un código de un solo segmento numérico no es «sufijo»: intacto.
    expect(codigoProcesoVisible("479937")).toBe("479937");
  });
});

describe("ocidSinPrefijoSercop (derivación, sin recorte de exhibición)", () => {
  it("quita solo el prefijo y conserva el sufijo numérico completo", () => {
    expect(ocidSinPrefijoSercop("ocds-5wno2w-SIE-HPDA-2025-026-2728")).toBe(
      "SIE-HPDA-2025-026-2728",
    );
    expect(ocidSinPrefijoSercop("  SIE-HGLPS-2026-020-2038476 ")).toBe(
      "SIE-HGLPS-2026-020-2038476",
    );
    expect(ocidSinPrefijoSercop("OCDS-5WNO2W-CE-20260002969199-2455")).toBe(
      "CE-20260002969199-2455",
    );
  });
});

describe("tituloProcesoVisible / pareceCodigoProceso", () => {
  it("un título que ES el código se muestra recortado (caso DPSB 18829)", () => {
    expect(pareceCodigoProceso("SIE-DPSB-2026-009-18829")).toBe(true);
    expect(
      tituloProcesoVisible(
        "SIE-DPSB-2026-009-18829",
        "ocds-5wno2w-SIE-DPSB-2026-009-18829",
      ),
    ).toBe("SIE-DPSB-2026-009");
    expect(
      tituloProcesoVisible(
        "ocds-5wno2w-SIE-DPSB-2026-009-18829",
        "ocds-5wno2w-SIE-DPSB-2026-009-18829",
      ),
    ).toBe("SIE-DPSB-2026-009");
  });

  it("los títulos reales con espacios se respetan verbatim", () => {
    expect(pareceCodigoProceso("Adquisición de equipos 2026")).toBe(false);
    expect(
      tituloProcesoVisible(
        "Adquisición de equipos médicos 2026",
        "ocds-5wno2w-SIE-X-1",
      ),
    ).toBe("Adquisición de equipos médicos 2026");
  });

  it("sin título se deriva del OCID recortado", () => {
    expect(
      tituloProcesoVisible(null, "ocds-5wno2w-SIE-HPDA-2025-026-2728"),
    ).toBe("SIE-HPDA-2025-026");
    expect(tituloProcesoVisible("  ", "ocds-5wno2w-CE-2026-2455")).toBe(
      "CE-2026-2455",
    );
  });
});

describe("esUrlSoce", () => {
  it("solo https del host www.compraspublicas.gob.ec", () => {
    expect(
      esUrlSoce(
        "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/PC/bajarArchivo.cpe?Archivo=X,",
      ),
    ).toBe(true);
    expect(esUrlSoce("http://www.compraspublicas.gob.ec/x.pdf")).toBe(false);
    expect(esUrlSoce("https://datosabiertos.compraspublicas.gob.ec/x")).toBe(
      false,
    );
    expect(esUrlSoce("https://evil.example.com/x.pdf")).toBe(false);
    expect(esUrlSoce("no-es-url")).toBe(false);
  });
});

describe("etiquetaMetodo", () => {
  it("códigos OCP → español", () => {
    expect(etiquetaMetodo("direct")).toBe("Contratación directa");
    expect(etiquetaMetodo("open")).toBe("Abierto");
    expect(etiquetaMetodo("selective")).toBe("Selectivo");
    expect(etiquetaMetodo("limited")).toBe("Limitado");
  });

  it("SIE y nombres con/sin tildes y mayúsculas", () => {
    expect(etiquetaMetodo("SIE")).toBe("Subasta inversa electrónica");
    expect(etiquetaMetodo("Subasta Inversa Electrónica")).toBe("Subasta inversa electrónica");
    expect(etiquetaMetodo("subasta inversa electronica")).toBe("Subasta inversa electrónica");
    expect(etiquetaMetodo("Licitación")).toBe("Licitación");
    expect(etiquetaMetodo("MENOR CUANTÍA")).toBe("Menor cuantía");
  });

  it("desconocido pasa tal cual recortado; nulo/vacío → —", () => {
    expect(etiquetaMetodo("xyz")).toBe("xyz");
    expect(etiquetaMetodo("  xyz  ")).toBe("xyz");
    expect(etiquetaMetodo(null)).toBe("—");
    expect(etiquetaMetodo(undefined)).toBe("—");
    expect(etiquetaMetodo("")).toBe("—");
  });
});

describe("esCatalogoElectronico", () => {
  it("código CE- (cualquier caso) → verdadero", () => {
    expect(esCatalogoElectronico("CE-20260002969199-2455")).toBe(true);
    expect(esCatalogoElectronico("ce-1")).toBe(true);
    expect(esCatalogoElectronico("  Ce-2026-1  ")).toBe(true);
    expect(esCatalogoElectronico("ocds-5wno2w-CE-2026-1")).toBe(true);
  });

  it("tipo catálogo electrónico (con tilde) → verdadero", () => {
    expect(esCatalogoElectronico("OCDS-1", "Catálogo electrónico - Compra directa")).toBe(true);
    expect(esCatalogoElectronico(null, "catalogo electronico")).toBe(true);
  });

  it("otros códigos/tipos y nulos → falso", () => {
    expect(esCatalogoElectronico("SIE-X")).toBe(false);
    expect(esCatalogoElectronico("SIE-HGLPS-2026-020", "Licitación")).toBe(false);
    expect(esCatalogoElectronico(null)).toBe(false);
    expect(esCatalogoElectronico(undefined, undefined)).toBe(false);
    expect(esCatalogoElectronico("")).toBe(false);
    expect(esCatalogoElectronico("  ", "  ")).toBe(false);
  });

  it("TIPOS_DIRECTOS trae los 4 tipos de vía directa exactos, sin catálogo", () => {
    expect(TIPOS_DIRECTOS).toHaveLength(4);
    expect(TIPOS_DIRECTOS).toContain("Contratacion directa");
    expect(TIPOS_DIRECTOS).toContain("Bienes y Servicios únicos");
    expect(TIPOS_DIRECTOS.some((t) => t.includes("Catálogo"))).toBe(false);
    for (const t of TIPOS_DIRECTOS) expect(TIPOS_PROCESO).toContain(t);
  });
});

describe("etiquetaTipoProceso", () => {
  it("prefiere tipo_proceso y cae al método si falta", () => {
    expect(
      etiquetaTipoProceso({ tipo_proceso: "Licitación", metodo: "direct" }),
    ).toBe("Licitación");
    expect(etiquetaTipoProceso({ tipo_proceso: "  ", metodo: "direct" })).toBe(
      "Contratación directa",
    );
    expect(etiquetaTipoProceso({ tipo_proceso: null, metodo: null })).toBe("—");
  });

  it("TIPOS_PROCESO trae los oficiales exactos (con régimen, especial e ínfima)", () => {
    expect(TIPOS_PROCESO).toHaveLength(30);
    expect(TIPOS_PROCESO).toContain("Subasta Inversa Electrónica");
    expect(TIPOS_PROCESO).toContain("Catálogo electrónico - Compra directa");
    expect(TIPOS_PROCESO).toContain("Régimen Especial");
    expect(TIPOS_PROCESO).toContain("Procedimiento Especial");
    expect(TIPOS_PROCESO).toContain("Ínfima Cuantía");
    expect(TIPOS_PROCESO).not.toContain("all");
  });
});

describe("etiquetaCategoria", () => {
  it("códigos OCDS → español", () => {
    expect(etiquetaCategoria("goods")).toBe("Bienes");
    expect(etiquetaCategoria("works")).toBe("Obras");
    expect(etiquetaCategoria("services")).toBe("Servicios");
  });

  it("normaliza caso y espacios", () => {
    expect(etiquetaCategoria("  GOODS ")).toBe("Bienes");
    expect(etiquetaCategoria("Services")).toBe("Servicios");
  });

  it("desconocida pasa tal cual recortada; nula/vacía → —", () => {
    expect(etiquetaCategoria("  mixto ")).toBe("mixto");
    expect(etiquetaCategoria(null)).toBe("—");
    expect(etiquetaCategoria(undefined)).toBe("—");
    expect(etiquetaCategoria("")).toBe("—");
    expect(etiquetaCategoria("   ")).toBe("—");
  });
});

describe("etiquetaEstadoContrato", () => {
  it("estados OCDS → español", () => {
    expect(etiquetaEstadoContrato("terminated")).toBe("Terminado");
    expect(etiquetaEstadoContrato("active")).toBe("Activo");
    expect(etiquetaEstadoContrato("cancelled")).toBe("Cancelado");
    expect(etiquetaEstadoContrato("pending")).toBe("Pendiente");
  });

  it("normaliza caso, espacios y tildes", () => {
    expect(etiquetaEstadoContrato("  TERMINATED ")).toBe("Terminado");
    expect(etiquetaEstadoContrato("Active")).toBe("Activo");
  });

  it("desconocido pasa tal cual recortado; nulo/vacío → —", () => {
    expect(etiquetaEstadoContrato("  archivado ")).toBe("archivado");
    expect(etiquetaEstadoContrato(null)).toBe("—");
    expect(etiquetaEstadoContrato(undefined)).toBe("—");
    expect(etiquetaEstadoContrato("")).toBe("—");
  });
});

describe("etiquetaRol", () => {
  it("roles OCDS → español", () => {
    expect(etiquetaRol("tenderer")).toBe("Oferente");
    expect(etiquetaRol("supplier")).toBe("Proveedor adjudicado");
    expect(etiquetaRol("buyer")).toBe("Entidad contratante");
    expect(etiquetaRol("procuringEntity")).toBe("Entidad contratante");
    expect(etiquetaRol("funder")).toBe("Financiador");
  });

  it("normaliza caso y espacios", () => {
    expect(etiquetaRol("  TENDERER ")).toBe("Oferente");
    expect(etiquetaRol("Supplier")).toBe("Proveedor adjudicado");
  });

  it("desconocido pasa tal cual recortado; nulo/vacío → —", () => {
    expect(etiquetaRol("  testigo ")).toBe("testigo");
    expect(etiquetaRol(null)).toBe("—");
    expect(etiquetaRol(undefined)).toBe("—");
    expect(etiquetaRol("")).toBe("—");
  });
});

describe("cuentaRegresiva", () => {
  // 15/12/2026 al mediodía local.
  const ahora = new Date(2026, 11, 15, 12, 0, 0).getTime();
  const isoDia = (dia: number): string =>
    new Date(2026, 11, dia, 12, 0, 0).toISOString();

  it("futuro: hoy, mañana y N días", () => {
    expect(cuentaRegresiva(isoDia(15), ahora)).toBe("Cierra hoy");
    expect(cuentaRegresiva(isoDia(16), ahora)).toBe("Cierra mañana");
    expect(cuentaRegresiva(isoDia(20), ahora)).toBe("Cierra en 5 días");
  });

  it("pasado: ayer y hace N días", () => {
    expect(cuentaRegresiva(isoDia(14), ahora)).toBe("Cerró ayer");
    expect(cuentaRegresiva(isoDia(10), ahora)).toBe("Cerró hace 5 días");
  });

  it("inválida o ausente → null", () => {
    expect(cuentaRegresiva(null, ahora)).toBeNull();
    expect(cuentaRegresiva(undefined, ahora)).toBeNull();
    expect(cuentaRegresiva("no-es-fecha", ahora)).toBeNull();
  });
});
