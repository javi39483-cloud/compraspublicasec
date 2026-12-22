import { describe, expect, it } from "vitest";
import {
  coincideEstado,
  construirConsultaNic,
  hayCriterioNic,
  coincidePalabraClave,
  coincideTerminoNic,
  compararPrecios,
  construirParams,
  esTerminoCpc,
  filtrarNecesidades,
  normalizarClave,
  paginarEntradas,
  parsePaginaDestino,
  primerProductoCoincidente,
  resumenComparacionContrato,
  sugerirTipoDocumento,
} from "../lib/searchFilters";

describe("construirConsultaNic / hayCriterioNic", () => {
  const vacio = { texto: "", entidad: "", provincia: "", canton: "", estado: "todos" };

  it("todo vacío (estado=todos) ⇒ null y sin criterio", () => {
    expect(construirConsultaNic(vacio)).toBeNull();
    expect(hayCriterioNic(construirConsultaNic(vacio))).toBe(false);
    expect(hayCriterioNic(null)).toBe(false);
  });

  it("solo texto: recorta y el resto va null", () => {
    expect(construirConsultaNic({ ...vacio, texto: "  LIMPIEZA " })).toEqual({
      texto: "LIMPIEZA",
      entidad: null,
      provincia: null,
      canton: null,
      estado: null,
    });
  });

  it("solo empresa habilita la búsqueda", () => {
    const consulta = construirConsultaNic({ ...vacio, entidad: " MONTUBIAS " });
    expect(consulta).toEqual({
      texto: null,
      entidad: "MONTUBIAS",
      provincia: null,
      canton: null,
      estado: null,
    });
    expect(hayCriterioNic(consulta)).toBe(true);
  });

  it("provincia + cantón + estado concreto", () => {
    expect(
      construirConsultaNic({
        texto: "",
        entidad: "",
        provincia: "Guayas",
        canton: "Daule",
        estado: "En Curso",
      }),
    ).toEqual({
      texto: null,
      entidad: null,
      provincia: "Guayas",
      canton: "Daule",
      estado: "En Curso",
    });
  });
});

describe("sugerirTipoDocumento", () => {
  it("clasifica por nombre con las mismas reglas del backend", () => {
    expect(sugerirTipoDocumento("contratacion_pli_subinv.ushay")).toBe("Pliego");
    expect(sugerirTipoDocumento("ESTUDIO DE MERCADO LAVADORA.pdf")).toBe(
      "Estudio de Mercado",
    );
    expect(sugerirTipoDocumento("TDR SERVICIO LIMPIEZA.docx")).toBe(
      "Términos de Referencia",
    );
    expect(sugerirTipoDocumento("ESPECIFICACIONES TECNICAS.pdf")).toBe(
      "Especificaciones Técnicas",
    );
    expect(sugerirTipoDocumento("INFORME DE NECESIDAD 001.pdf")).toBe(
      "Informe de Necesidad",
    );
    expect(sugerirTipoDocumento("ANEXO 1.pdf")).toBe("Otro");
    // Sin tildes también funciona.
    expect(sugerirTipoDocumento("terminos de referencia final.pdf")).toBe(
      "Términos de Referencia",
    );
    expect(sugerirTipoDocumento("CERTIFICACION PRESUPUESTARIA 2026.pdf")).toBe(
      "Certificación Presupuestaria",
    );
    expect(sugerirTipoDocumento("PLAN ANUAL DE CONTRATACION.pdf")).toBe("PAC");
    expect(sugerirTipoDocumento("certificacion_pac.pdf")).toBe("PAC");
    expect(sugerirTipoDocumento("RESOLUCION DE INICIO.pdf")).toBe("Resolución");
  });
});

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


describe("filtrarNecesidades / coincideTerminoNic", () => {
  const nic = (parcial: Partial<{
    codigo: string; descripcion: string | null; entidad: string | null;
    provincia: string | null; canton: string | null;
    tipo_necesidad: string | null; estado: string | null;
  }>) => ({
    codigo: "NIC-000",
    tipo_necesidad: null,
    fecha_publicacion: null,
    provincia: null,
    canton: null,
    descripcion: null,
    estado: null,
    fecha_limite_proformas: null,
    entidad: null,
    direccion_entrega: null,
    contacto: null,
    url_detalle: null,
    ...parcial,
  });

  const filas = [
    nic({
      codigo: "NIC-0968503790001-2026-12345",
      descripcion: "SERVICIO DE LIMPIEZA",
      entidad: "HOSPITAL DAULE",
      provincia: "GUAYAS",
      canton: "DAULE",
      tipo_necesidad: "Ínfimas Cuantías",
      estado: "En Curso",
    }),
    nic({
      codigo: "NIC-0360007320001-2021-40107",
      descripcion: "ADQUISICION DE MEDICAMENTOS",
      entidad: "HOSPITAL AZOGUES",
      provincia: "CAÑAR",
      canton: "AZOGUES",
      tipo_necesidad: "Contratación",
      estado: "Finalizada",
    }),
  ];
  const sinFiltros = {
    termino: "",
    provincia: "",
    canton: "",
    entidad: "",
    estado: "todos",
  };

  it("el término coincide en cualquier campo, sin tildes ni caso", () => {
    expect(coincideTerminoNic(filas[0]!, "daule")).toBe(true);
    expect(coincideTerminoNic(filas[0]!, "limpieza")).toBe(true);
    expect(coincideTerminoNic(filas[0]!, "nic-0968")).toBe(true);
    expect(coincideTerminoNic(filas[0]!, "cuantias")).toBe(true);
    expect(coincideTerminoNic(filas[1]!, "contratacion")).toBe(true);
    expect(coincideTerminoNic(filas[0]!, "azogues")).toBe(false);
    expect(coincideTerminoNic(filas[0]!, "")).toBe(true);
  });

  it("filtra por término + provincia/cantón + entidad + estado combinados", () => {
    expect(filtrarNecesidades(filas, sinFiltros)).toHaveLength(2);
    expect(
      filtrarNecesidades(filas, { ...sinFiltros, termino: "medicamentos" }).map((n) => n.codigo),
    ).toEqual(["NIC-0360007320001-2021-40107"]);
    expect(
      filtrarNecesidades(filas, { ...sinFiltros, provincia: "cañar" }).map((n) => n.codigo),
    ).toEqual(["NIC-0360007320001-2021-40107"]);
    expect(
      filtrarNecesidades(filas, { ...sinFiltros, entidad: "hospital daule" }).map((n) => n.codigo),
    ).toEqual(["NIC-0968503790001-2026-12345"]);
    expect(
      filtrarNecesidades(filas, { ...sinFiltros, estado: "En Curso" }).map((n) => n.codigo),
    ).toEqual(["NIC-0968503790001-2026-12345"]);
    expect(
      filtrarNecesidades(filas, { ...sinFiltros, termino: "hospital", provincia: "GUAYAS" }).map((n) => n.codigo),
    ).toEqual(["NIC-0968503790001-2026-12345"]);
  });
});
