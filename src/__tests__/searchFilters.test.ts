import { describe, expect, it } from "vitest";
import {
  construirParams,
  filtrarPorMetodo,
  parsePaginaDestino,
} from "../lib/searchFilters";
import type { ProcesoResumen } from "../lib/types";

function proceso(metodo: string | null, ocid: string): ProcesoResumen {
  return {
    ocid,
    titulo: null,
    entidad: null,
    metodo,
    estado: null,
    monto_usd: null,
    fecha_fin: null,
    cpc_codes: [],
  };
}

const procesos: ProcesoResumen[] = [
  proceso("direct", "ocid-1"),
  proceso("subasta-inversa", "ocid-2"),
  proceso(null, "ocid-3"),
  proceso("DIRECT", "ocid-4"),
];

describe("filtrarPorMetodo", () => {
  it("sin filtro (vacío) devuelve todos", () => {
    expect(filtrarPorMetodo(procesos, "")).toHaveLength(4);
    expect(filtrarPorMetodo(procesos, "   ")).toHaveLength(4);
  });

  it("coincidencia exacta tras trim", () => {
    const r = filtrarPorMetodo(procesos, " subasta-inversa ");
    expect(r.map((p) => p.ocid)).toEqual(["ocid-2"]);
  });

  it("insensible a mayúsculas en ambos lados", () => {
    const r = filtrarPorMetodo(procesos, "Direct");
    expect(r.map((p) => p.ocid)).toEqual(["ocid-1", "ocid-4"]);
  });

  it("con filtro activo excluye metodo nulo", () => {
    const r = filtrarPorMetodo(procesos, "direct");
    expect(r.some((p) => p.metodo === null)).toBe(false);
  });

  it("sin coincidencias devuelve vacío", () => {
    expect(filtrarPorMetodo(procesos, "menor-cuantia")).toEqual([]);
  });
});

describe("construirParams", () => {
  const base = { ano: "2026", texto: "", entidad: "", proveedor: "" };

  it("válido: recorta textos y omite vacíos (undefined)", () => {
    const p = construirParams(
      { ano: "2026", texto: "  resonancia ", entidad: "", proveedor: " acme  " },
      2,
    );
    expect(p).not.toBeNull();
    expect(p?.year).toBe(2026);
    expect(p?.page).toBe(2);
    expect(p?.search).toBe("resonancia");
    expect(p?.buyer).toBeUndefined();
    expect(p?.supplier).toBe("acme");
  });

  it("todos los textos vacíos → undefined en los tres", () => {
    const p = construirParams(base, 1);
    expect(p?.search).toBeUndefined();
    expect(p?.buyer).toBeUndefined();
    expect(p?.supplier).toBeUndefined();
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
