import { describe, expect, it } from "vitest";
import { cantonesDeProvincia, PROVINCIAS_EC } from "../lib/geoEcuador";

// Totales del scrape del 2026-12-15 a la tabla #mwIA de
// https://es.wikipedia.org/wiki/Anexo:Cantones_de_Ecuador (24 provincias,
// 223 cantones según la tabla capturada ese día).
const TOTAL_CANTONES_SCRAPE = 223;

describe("PROVINCIAS_EC (dataset completo)", () => {
  it("tiene las 24 provincias, cada una con al menos un cantón", () => {
    expect(PROVINCIAS_EC).toHaveLength(24);
    for (const p of PROVINCIAS_EC) {
      expect(p.cantones.length).toBeGreaterThan(0);
    }
  });

  it("el total de cantones coincide con el scrape (223)", () => {
    const suma = PROVINCIAS_EC.reduce((acc, p) => acc + p.cantones.length, 0);
    expect(suma).toBe(TOTAL_CANTONES_SCRAPE);
  });

  it("cantones únicos dentro de cada provincia", () => {
    for (const p of PROVINCIAS_EC) {
      expect(new Set(p.cantones).size).toBe(p.cantones.length);
    }
  });

  it("spot checks de capitales representativas", () => {
    const de = (provincia: string) =>
      PROVINCIAS_EC.find((p) => p.provincia === provincia)?.cantones ?? [];
    expect(de("Guayas")).toContain("Guayaquil");
    expect(de("Pichincha")).toContain("Quito");
    expect(de("Santa Elena")).toContain("Santa Elena");
    expect(de("Galápagos")).toContain("San Cristóbal");
  });

  it("cantonesDeProvincia devuelve la lista completa o [] si no existe", () => {
    expect(cantonesDeProvincia("Guayas")).toContain("Durán");
    expect(cantonesDeProvincia("Provincia Inexistente")).toEqual([]);
    expect(cantonesDeProvincia("")).toEqual([]);
  });
});
