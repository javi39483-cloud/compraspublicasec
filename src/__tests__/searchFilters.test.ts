import { describe, expect, it } from "vitest";
import { construirParams, parsePaginaDestino } from "../lib/searchFilters";

describe("construirParams", () => {
  const base = { ano: "2026", texto: "", entidad: "", proveedor: "", tipo: "" };

  it("válido: recorta textos y omite vacíos (undefined)", () => {
    const p = construirParams(
      { ano: "2026", texto: "  resonancia ", entidad: "", proveedor: " acme  ", tipo: "" },
      2,
    );
    expect(p).not.toBeNull();
    expect(p?.year).toBe(2026);
    expect(p?.page).toBe(2);
    expect(p?.search).toBe("resonancia");
    expect(p?.buyer).toBeUndefined();
    expect(p?.supplier).toBe("acme");
    expect(p?.tipo).toBeUndefined();
  });

  it("todos los textos vacíos → undefined en los cuatro", () => {
    const p = construirParams(base, 1);
    expect(p?.search).toBeUndefined();
    expect(p?.buyer).toBeUndefined();
    expect(p?.supplier).toBeUndefined();
    expect(p?.tipo).toBeUndefined();
  });

  it("tipo no vacío se incluye recortado", () => {
    const p = construirParams(
      { ...base, tipo: "  Subasta Inversa Electrónica  " },
      1,
    );
    expect(p?.tipo).toBe("Subasta Inversa Electrónica");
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
