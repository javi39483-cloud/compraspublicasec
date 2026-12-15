import { describe, expect, it } from "vitest";
import {
  cantonesDe,
  construirParams,
  filtrarInfimas,
  hayFiltrosCliente,
  isoLocal,
  isoLocalDiasAtras,
  ordenarInfimas,
  parsePaginaDestino,
  provinciasDe,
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

  it("provincia y cantón exactos; cascada de cantones por provincia", () => {
    expect(provinciasDe(items)).toEqual(["GUAYAS", "PICHINCHA"]);
    expect(cantonesDe(items, "")).toEqual(["GUAYAQUIL", "QUITO", "RUMIÑAHUI"]);
    expect(cantonesDe(items, "PICHINCHA")).toEqual(["QUITO", "RUMIÑAHUI"]);
    expect(cantonesDe(items, "GUAYAS")).toEqual(["GUAYAQUIL"]);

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
