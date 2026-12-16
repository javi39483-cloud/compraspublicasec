import { describe, expect, it } from "vitest";
import {
  coincideEstado,
  coincidePalabraClave,
  compararPrecios,
  construirParams,
  esTerminoCpc,
  filtrarInfimas,
  hayFiltrosCliente,
  isoLocal,
  isoLocalDiasAtras,
  normalizarClave,
  ordenarInfimas,
  paginarEntradas,
  parsePaginaDestino,
  primerProductoCoincidente,
  resumenComparacionContrato,
  tipoParaSegmentoInfimas,
  TIPO_CATALOGO_DIRECTA,
  type FiltrosInfimas,
  type ItemInfima,
} from "../lib/searchFilters";

describe("construirParams", () => {
  const base = {
    ano: "2026",
    texto: "",
    entidad: "",
    proveedor: "",
    tipo: "",
    metodo: "",
  };

  it("válido: recorta textos y omite vacíos (undefined)", () => {
    const p = construirParams(
      {
        ano: "2026",
        texto: "  resonancia ",
        entidad: "",
        proveedor: " acme  ",
        tipo: "",
        metodo: "  direct ",
      },
      2,
    );
    expect(p).not.toBeNull();
    expect(p?.year).toBe(2026);
    expect(p?.page).toBe(2);
    expect(p?.search).toBe("resonancia");
    expect(p?.buyer).toBeUndefined();
    expect(p?.supplier).toBe("acme");
    expect(p?.tipo).toBeUndefined();
    expect(p?.metodo).toBe("direct");
  });

  it("todos los textos vacíos → undefined en los cinco", () => {
    const p = construirParams(base, 1);
    expect(p?.search).toBeUndefined();
    expect(p?.buyer).toBeUndefined();
    expect(p?.supplier).toBeUndefined();
    expect(p?.tipo).toBeUndefined();
    expect(p?.metodo).toBeUndefined();
  });

  it("tipo no vacío se incluye recortado", () => {
    const p = construirParams(
      { ...base, tipo: "  Subasta Inversa Electrónica  " },
      1,
    );
    expect(p?.tipo).toBe("Subasta Inversa Electrónica");
  });

  it("metodo vacío o de espacios → undefined (sin filtro method)", () => {
    expect(construirParams({ ...base, metodo: "" }, 1)?.metodo).toBeUndefined();
    expect(
      construirParams({ ...base, metodo: "   " }, 1)?.metodo,
    ).toBeUndefined();
  });

  it("tipo y metodo juntos se incluyen (la API los intersecta)", () => {
    const p = construirParams(
      { ...base, tipo: "Catálogo electrónico - Compra directa", metodo: "direct" },
      1,
    );
    expect(p?.tipo).toBe("Catálogo electrónico - Compra directa");
    expect(p?.metodo).toBe("direct");
  });

  it("año inválido (fuera de rango, no entero, no numérico, vacío) → null", () => {
    for (const ano of ["1999", "2101", "abc", "2026.5", ""]) {
      expect(construirParams({ ...base, ano }, 1)).toBeNull();
    }
  });

  it("página menor que 1 se clampea a 1", () => {
    expect(construirParams(base, 0)?.page).toBe(1);
    expect(construirParams(base, -3)?.page).toBe(1);
  });
});

describe("paginarEntradas", () => {
  const items = Array.from({ length: 12 }, (_, i) => i + 1);

  it("defecto de 5 por página: segmento, página actual y total", () => {
    expect(paginarEntradas(items, 1)).toEqual({
      segmento: [1, 2, 3, 4, 5],
      pagina_actual: 1,
      total_paginas: 3,
    });
    expect(paginarEntradas(items, 2).segmento).toEqual([6, 7, 8, 9, 10]);
    expect(paginarEntradas(items, 3).segmento).toEqual([11, 12]);
  });

  it("clampea la página a 1..total_paginas (y trunca fracciones)", () => {
    expect(paginarEntradas(items, 0).pagina_actual).toBe(1);
    expect(paginarEntradas(items, -4).pagina_actual).toBe(1);
    expect(paginarEntradas(items, 99).pagina_actual).toBe(3);
    expect(paginarEntradas(items, 2.9).pagina_actual).toBe(2);
  });

  it("vacío → { [], 1, 0 }; porPagina inválido cae a 5; no muta", () => {
    expect(paginarEntradas([], 3)).toEqual({
      segmento: [],
      pagina_actual: 1,
      total_paginas: 0,
    });
    expect(paginarEntradas(items, 1, 0).segmento).toEqual([1, 2, 3, 4, 5]);
    expect(paginarEntradas(items, 4, 3)).toEqual({
      segmento: [10, 11, 12],
      pagina_actual: 4,
      total_paginas: 4,
    });
    expect(items[0]).toBe(1);
  });
});

describe("tipoParaSegmentoInfimas (type de servidor por segmento)", () => {
  it("infimas sin tipo elegido ⇒ undefined (SIN default «Contratacion directa»: verificado en vivo que filtraba casi todo)", () => {
    expect(tipoParaSegmentoInfimas("infimas", "")).toBeUndefined();
    expect(tipoParaSegmentoInfimas("infimas", "   ")).toBeUndefined();
  });

  it("infimas con tipo elegido lo usa recortado", () => {
    expect(tipoParaSegmentoInfimas("infimas", "Bienes y Servicios únicos")).toBe(
      "Bienes y Servicios únicos",
    );
    expect(tipoParaSegmentoInfimas("infimas", "  Contratacion directa ")).toBe(
      "Contratacion directa",
    );
  });

  it("catalogo ⇒ siempre el tipo fijo, ignore lo elegido", () => {
    expect(TIPO_CATALOGO_DIRECTA).toBe("Catálogo electrónico - Compra directa");
    expect(tipoParaSegmentoInfimas("catalogo", "")).toBe(TIPO_CATALOGO_DIRECTA);
    expect(tipoParaSegmentoInfimas("catalogo", "Contratacion directa")).toBe(
      TIPO_CATALOGO_DIRECTA,
    );
  });

  it("todas sin tipo ⇒ undefined (sin filtro type); con tipo ⇒ recortado", () => {
    expect(tipoParaSegmentoInfimas("todas", "")).toBeUndefined();
    expect(tipoParaSegmentoInfimas("todas", "  ")).toBeUndefined();
    expect(tipoParaSegmentoInfimas("todas", " Contratacion directa ")).toBe(
      "Contratacion directa",
    );
  });

  it("integrado con construirParams: infimas sin tipo ⇒ tipo undefined; con tipo elegido lo pasa", () => {
    const base = { ano: "2026", texto: "", entidad: "", proveedor: "", metodo: "direct" };
    const infimas = construirParams(
      { ...base, tipo: tipoParaSegmentoInfimas("infimas", "") ?? "" },
      1,
    );
    expect(infimas?.metodo).toBe("direct");
    expect(infimas?.tipo).toBeUndefined();
    const infimasConTipo = construirParams(
      {
        ...base,
        tipo: tipoParaSegmentoInfimas("infimas", "Bienes y Servicios únicos") ?? "",
      },
      1,
    );
    expect(infimasConTipo?.tipo).toBe("Bienes y Servicios únicos");
    const todas = construirParams(
      { ...base, tipo: tipoParaSegmentoInfimas("todas", "") ?? "" },
      1,
    );
    expect(todas?.metodo).toBe("direct");
    expect(todas?.tipo).toBeUndefined();
  });
});

describe("compararPrecios", () => {
  const item = (
    parcial: Partial<{ id: string | null; descripcion: string | null; codigo_cpc: string | null; cantidad: number | null; precio_unitario: number | null }>,
  ) => ({
    id: null,
    descripcion: null,
    codigo_cpc: null,
    cantidad: null,
    precio_unitario: null,
    ...parcial,
  });

  it("cruza por id exacto aunque cambie el orden y la descripción", () => {
    const pliego = [
      item({ id: "1", descripcion: "A", codigo_cpc: "111", cantidad: 2, precio_unitario: 100 }),
      item({ id: "2", descripcion: "B", cantidad: 1, precio_unitario: 50 }),
    ];
    const contrato = [
      item({ id: "2", descripcion: "OTRA B", cantidad: 1, precio_unitario: 40 }),
      item({ id: "1", descripcion: "A", cantidad: 2, precio_unitario: 90 }),
    ];
    const r = compararPrecios(pliego, contrato);
    expect(r.filas).toHaveLength(2);
    expect(r.filas[0]?.precio_contrato).toBe(90);
    expect(r.filas[0]?.subtotal_pliego).toBe(200);
    expect(r.filas[0]?.subtotal_contrato).toBe(180);
    expect(r.filas[0]?.diferencia_pct).toBeCloseTo(-10);
    expect(r.filas[1]?.diferencia_pct).toBeCloseTo(-20);
    expect(r.total_pliego).toBe(250);
    expect(r.total_contrato).toBe(220);
  });

  it("sin ids cruza por descripción+CPC normalizados (trim/minúsculas)", () => {
    const r = compararPrecios(
      [item({ descripcion: "  Ítem X ", codigo_cpc: " 123 ", cantidad: 3, precio_unitario: 10 })],
      [item({ descripcion: "ítem x", codigo_cpc: "123", cantidad: 3, precio_unitario: 12 })],
    );
    expect(r.filas).toHaveLength(1);
    expect(r.filas[0]?.diferencia_pct).toBeCloseTo(20);
  });

  it("el id manda sobre la clave: no roba el ítem equivocado", () => {
    const r = compararPrecios(
      [item({ id: "1", descripcion: "A", cantidad: 1, precio_unitario: 100 })],
      [
        item({ descripcion: "A", cantidad: 1, precio_unitario: 99 }),
        item({ id: "1", descripcion: "DISTINTA", cantidad: 1, precio_unitario: 80 }),
      ],
    );
    expect(r.filas).toHaveLength(2);
    expect(r.filas[0]?.precio_contrato).toBe(80);
    expect(r.filas[1]?.descripcion).toBe("A");
    expect(r.filas[1]?.precio_pliego).toBeNull();
  });

  it("lados sin contraparte quedan en null y los solo-contrato van al final", () => {
    const r = compararPrecios(
      [item({ descripcion: "Solo pliego", cantidad: 1, precio_unitario: 10 })],
      [item({ descripcion: "Solo contrato", cantidad: 2, precio_unitario: 5 })],
    );
    expect(r.filas).toHaveLength(2);
    expect(r.filas[0]?.precio_contrato).toBeNull();
    expect(r.filas[0]?.diferencia_pct).toBeNull();
    expect(r.filas[1]?.descripcion).toBe("Solo contrato");
    expect(r.filas[1]?.subtotal_contrato).toBe(10);
    expect(r.total_pliego).toBe(10);
    expect(r.total_contrato).toBe(10);
  });

  it("sin cantidad no hay subtotal ni diferencia; referencial 0 tampoco", () => {
    const sinCant = compararPrecios(
      [item({ id: "1", cantidad: null, precio_unitario: 100 })],
      [item({ id: "1", cantidad: 1, precio_unitario: 90 })],
    );
    expect(sinCant.filas[0]?.subtotal_pliego).toBeNull();
    expect(sinCant.filas[0]?.diferencia_pct).toBeNull();
    expect(sinCant.total_pliego).toBeNull();

    const cero = compararPrecios(
      [item({ id: "1", cantidad: 0, precio_unitario: 100 })],
      [item({ id: "1", cantidad: 1, precio_unitario: 90 })],
    );
    expect(cero.filas[0]?.subtotal_pliego).toBe(0);
    expect(cero.filas[0]?.diferencia_pct).toBeNull();
  });

  it("ambos vacíos ⇒ sin filas y totales null", () => {
    expect(compararPrecios([], [])).toEqual({
      filas: [],
      total_pliego: null,
      total_contrato: null,
    });
  });
});

describe("palabra clave / estado (helpers de búsqueda)", () => {
  const proceso = {
    titulo: "Adquisición de insumos médicos",
    entidad: "MINISTERIO DE SALUD",
    ocid: "ocds-5wno2w-SIE-HGLPS-2026-020-2038476",
    cpc_codes: ["3310000000"],
    productos: ["Orden de compra para adquirir: Sunitinib 50mg"],
  };

  it("normalizarClave quita diacríticos, caso y espacios", () => {
    expect(normalizarClave("  ADQUISICIÓN Sólido ")).toBe("adquisicion solido");
    expect(normalizarClave("")).toBe("");
  });

  it("coincidePalabraClave busca en título/entidad/código/CPC/productos", () => {
    expect(coincidePalabraClave(proceso, "sunitinib")).toBe(true);
    expect(coincidePalabraClave(proceso, "SALUD")).toBe(true);
    expect(coincidePalabraClave(proceso, "2038476")).toBe(true);
    expect(coincidePalabraClave(proceso, "3310000000")).toBe(true);
    expect(coincidePalabraClave(proceso, "insumos")).toBe(true);
    expect(coincidePalabraClave(proceso, "inexistente")).toBe(false);
    expect(coincidePalabraClave(proceso, "  ")).toBe(true);
  });

  it("primerProductoCoincidente devuelve el producto que matchea o null", () => {
    expect(primerProductoCoincidente(proceso.productos, "SUNITINIB")).toBe(
      "Orden de compra para adquirir: Sunitinib 50mg",
    );
    expect(primerProductoCoincidente(proceso.productos, "otra")).toBeNull();
    expect(primerProductoCoincidente(null, "sunitinib")).toBeNull();
    expect(primerProductoCoincidente(proceso.productos, " ")).toBeNull();
  });

  it("esTerminoCpc: dígitos ≥4 o dígitos con puntos", () => {
    expect(esTerminoCpc("85330")).toBe(true);
    expect(esTerminoCpc("28229.00.1")).toBe(true);
    expect(esTerminoCpc("12.3")).toBe(true);
    expect(esTerminoCpc("123")).toBe(false);
    expect(esTerminoCpc("SERVICIO")).toBe(false);
    expect(esTerminoCpc(" 85330 ")).toBe(true);
  });

  it("coincideEstado: todos pasa siempre; sin estado solo pasa con todos", () => {
    expect(coincideEstado(null, "todos")).toBe(true);
    expect(coincideEstado(null, "en_curso")).toBe(false);
    expect(coincideEstado(undefined, "finalizados")).toBe(false);
    expect(coincideEstado("active", "en_curso")).toBe(true);
    expect(coincideEstado("active", "finalizados")).toBe(false);
    expect(coincideEstado("terminated", "finalizados")).toBe(true);
    expect(coincideEstado("successful", "finalizados")).toBe(true);
    expect(coincideEstado("En Curso", "en_curso")).toBe(true);
    expect(coincideEstado("Finalizada", "finalizados")).toBe(true);
  });
});

describe("resumenComparacionContrato", () => {
  const fila = (
    descripcion: string,
    precio_pliego: number,
    precio_contrato: number,
    cantidad = 1,
  ) => ({
    descripcion,
    cpc: "123",
    cantidad_pliego: cantidad,
    precio_pliego,
    subtotal_pliego: cantidad * precio_pliego,
    cantidad_contrato: cantidad,
    precio_contrato,
    subtotal_contrato: cantidad * precio_contrato,
    diferencia_pct: null as number | null,
  });

  it("detecta divergencias de precio y calcula % facturado", () => {
    const filas = [fila("A", 100, 90), fila("B", 50, 50)];
    const contrato = {
      id: "C1",
      monto: 1000,
      estado: null,
      fecha_firma: null,
      inicio: null,
      fin: null,
      duracion_dias: null,
      items: [],
      facturas: [],
    };
    const facturas = [
      { id: "F1", monto: 400, fecha: null, estado: null },
      { id: "F2", monto: 100, fecha: null, estado: null },
      { id: "F3", monto: null, fecha: null, estado: null },
    ];
    const r = resumenComparacionContrato(filas, contrato, facturas);
    expect(r.numDivergencias).toBe(1);
    expect(r.divergencias[0]).toEqual({
      descripcion: "A",
      precioPliego: 100,
      precioContrato: 90,
    });
    expect(r.totalContrato).toBe(1000);
    expect(r.totalFacturado).toBe(500);
    expect(r.pctFacturado).toBe(50);
  });

  it("sin monto de contrato usa la suma de subtotales; sin facturas pct null", () => {
    const filas = [fila("A", 100, 90, 2)];
    const r = resumenComparacionContrato(filas, null, []);
    expect(r.totalContrato).toBe(180);
    expect(r.totalFacturado).toBeNull();
    expect(r.pctFacturado).toBeNull();
  });

  it("pct redondea a 1 decimal y contrato en 0 da null", () => {
    const filas = [fila("A", 10, 10)];
    const contrato = {
      id: null,
      monto: 0,
      estado: null,
      fecha_firma: null,
      inicio: null,
      fin: null,
      duracion_dias: null,
      items: [],
      facturas: [],
    };
    const r = resumenComparacionContrato(filas, contrato, [
      { id: "F", monto: 5, fecha: null, estado: null },
    ]);
    expect(r.pctFacturado).toBeNull();

    const r2 = resumenComparacionContrato(
      [],
      { ...contrato, monto: 300 },
      [{ id: "F", monto: 100, fecha: null, estado: null }],
    );
    expect(r2.pctFacturado).toBe(33.3);
  });
});

describe("parsePaginaDestino", () => {
  it("entero válido → número (con trim)", () => {
    expect(parsePaginaDestino("3")).toBe(3);
    expect(parsePaginaDestino(" 4 ")).toBe(4);
    expect(parsePaginaDestino("1")).toBe(1);
  });

  it("vacío, cero, negativo, decimal o texto → null", () => {
    for (const s of ["", "   ", "0", "-2", "2.5", "abc"]) {
      expect(parsePaginaDestino(s)).toBeNull();
    }
  });
});

describe("filtrarInfimas / ordenarInfimas (filtros cliente de Ínfimas)", () => {
  const items: ItemInfima[] = [
    {
      ocid: "ocid-1",
      provincia: "PICHINCHA",
      canton: "QUITO",
      fecha: "2026-02-04T00:00:00-05:00",
      monto_usd: 100,
    },
    {
      ocid: "ocid-2",
      provincia: "PICHINCHA",
      canton: "RUMIÑAHUI",
      fecha: "2026-02-10T00:00:00-05:00",
      monto_usd: 50,
    },
    {
      ocid: "ocid-3",
      provincia: "GUAYAS",
      canton: "GUAYAQUIL",
      fecha: "2026-01-15T00:00:00-05:00",
      monto_usd: 200,
    },
    { ocid: "ocid-4", provincia: null, canton: null, fecha: null, monto_usd: null },
  ];

  const sinFiltros: FiltrosInfimas = {
    provincia: "",
    canton: "",
    fechaDesde: "",
    fechaHasta: "",
    montoMin: "",
    montoMax: "",
  };

  const ocids = (lista: readonly ItemInfima[]): string[] =>
    lista.map((i) => i.ocid);

  it("sin filtros devuelve todo (incluido el ítem sin datos)", () => {
    expect(ocids(filtrarInfimas(items, sinFiltros))).toEqual([
      "ocid-1",
      "ocid-2",
      "ocid-3",
      "ocid-4",
    ]);
    expect(hayFiltrosCliente(sinFiltros)).toBe(false);
  });

  it("provincia y cantón exactos (sin distinguir caso: dataset «Pichincha» vs API «PICHINCHA»)", () => {
    expect(
      ocids(filtrarInfimas(items, { ...sinFiltros, provincia: "pichincha" })),
    ).toEqual(["ocid-1", "ocid-2"]);
    expect(
      ocids(filtrarInfimas(items, { ...sinFiltros, canton: "guayaquil" })),
    ).toEqual(["ocid-3"]);

    expect(
      ocids(filtrarInfimas(items, { ...sinFiltros, provincia: "GUAYAS" })),
    ).toEqual(["ocid-3"]);
    expect(
      ocids(
        filtrarInfimas(items, {
          ...sinFiltros,
          provincia: "PICHINCHA",
          canton: "QUITO",
        }),
      ),
    ).toEqual(["ocid-1"]);
    expect(hayFiltrosCliente({ ...sinFiltros, provincia: "GUAYAS" })).toBe(true);
  });

  it("rango de fechas compara el día ISO (bordes inclusivos); sin fecha queda fuera", () => {
    expect(
      ocids(
        filtrarInfimas(items, {
          ...sinFiltros,
          fechaDesde: "2026-02-04",
          fechaHasta: "2026-02-04",
        }),
      ),
    ).toEqual(["ocid-1"]);
    expect(
      ocids(filtrarInfimas(items, { ...sinFiltros, fechaDesde: "2026-02-05" })),
    ).toEqual(["ocid-2"]);
    expect(
      ocids(filtrarInfimas(items, { ...sinFiltros, fechaHasta: "2026-01-31" })),
    ).toEqual(["ocid-3"]);
  });

  it("rango de montos inclusivo; monto nulo fuera; texto inválido se ignora", () => {
    expect(
      ocids(
        filtrarInfimas(items, { ...sinFiltros, montoMin: "100", montoMax: "200" }),
      ),
    ).toEqual(["ocid-1", "ocid-3"]);
    expect(
      ocids(filtrarInfimas(items, { ...sinFiltros, montoMax: "60" })),
    ).toEqual(["ocid-2"]);
    // Texto no numérico: no se aplica el filtro (no excluye todo).
    expect(
      ocids(filtrarInfimas(items, { ...sinFiltros, montoMin: "abc" })),
    ).toEqual(["ocid-1", "ocid-2", "ocid-3", "ocid-4"]);
    expect(hayFiltrosCliente({ ...sinFiltros, montoMin: "abc" })).toBe(false);
    expect(hayFiltrosCliente({ ...sinFiltros, montoMin: "10" })).toBe(true);
  });

  it("excluirCatalogo quita ítems CE-/catálogo; sin la bandera quedan", () => {
    const mixtos: ItemInfima[] = [
      ...items,
      {
        ocid: "CE-20260002969199-2455",
        provincia: "PICHINCHA",
        canton: "QUITO",
        fecha: "2026-02-05T00:00:00-05:00",
        monto_usd: 10,
      },
      {
        ocid: "ocid-5",
        tipo_proceso: "Catálogo electrónico - Compra directa",
        provincia: "PICHINCHA",
        canton: "QUITO",
        fecha: "2026-02-05T00:00:00-05:00",
        monto_usd: 10,
      },
    ];
    expect(ocids(filtrarInfimas(mixtos, sinFiltros, true))).toEqual([
      "ocid-1",
      "ocid-2",
      "ocid-3",
      "ocid-4",
    ]);
    expect(ocids(filtrarInfimas(mixtos, sinFiltros, false))).toContain(
      "CE-20260002969199-2455",
    );
    expect(ocids(filtrarInfimas(mixtos, sinFiltros))).toContain("ocid-5");
  });

  it("ordenar: recientes/antiguas y montos, nulos al final, sin mutar", () => {
    expect(ocids(ordenarInfimas(items, "recientes"))).toEqual([
      "ocid-2",
      "ocid-1",
      "ocid-3",
      "ocid-4",
    ]);
    expect(ocids(ordenarInfimas(items, "antiguas"))).toEqual([
      "ocid-3",
      "ocid-1",
      "ocid-2",
      "ocid-4",
    ]);
    expect(ocids(ordenarInfimas(items, "menorMonto"))).toEqual([
      "ocid-2",
      "ocid-1",
      "ocid-3",
      "ocid-4",
    ]);
    expect(ocids(ordenarInfimas(items, "mayorMonto"))).toEqual([
      "ocid-3",
      "ocid-1",
      "ocid-2",
      "ocid-4",
    ]);
    // La entrada no se muta.
    expect(items[0]?.ocid).toBe("ocid-1");
  });

  it("isoLocal e isoLocalDiasAtras usan partes locales y cruzan el año", () => {
    expect(isoLocal(new Date(2026, 1, 4, 23, 59))).toBe("2026-02-04");
    expect(isoLocalDiasAtras(new Date(2026, 0, 10), 14)).toBe("2025-12-27");
    expect(isoLocalDiasAtras(new Date(2026, 11, 15), 14)).toBe("2026-12-01");
  });
});
