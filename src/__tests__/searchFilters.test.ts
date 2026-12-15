import { describe, expect, it } from "vitest";
import { filtrarPorMetodo } from "../lib/searchFilters";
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
