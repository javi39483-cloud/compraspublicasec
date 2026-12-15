import { describe, expect, it } from "vitest";
import {
  cuentaRegresiva,
  formatearFecha,
  formatearFechaHora,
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
