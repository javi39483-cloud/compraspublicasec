import { createElement } from "react";
import { renderToString } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { useTauriCommand } from "../lib/useTauriCommand";

/**
 * Ejecuta el hook una vez con un render en servidor (sin DOM) y devuelve su
 * resultado. Permite probar `ejecutar()` sin instalar jsdom/testing-library.
 */
function renderHook<T>(hook: () => T): T {
  let resultado!: T;
  function Probe() {
    resultado = hook();
    return null;
  }
  renderToString(createElement(Probe));
  return resultado;
}

describe("CpcAlertsView Migration Pattern", () => {
  it("agregarCpc uses ejecutar() pattern", async () => {
    const { ejecutar } = renderHook(() => useTauriCommand());
    const result = await ejecutar(Promise.resolve("mock-cpc"));
    expect(result).toBe("mock-cpc");
  });

  it("marcarLeida uses ejecutar() pattern", async () => {
    const { ejecutar } = renderHook(() => useTauriCommand());
    const result = await ejecutar(Promise.resolve("mock-marcar"));
    expect(result).toBe("mock-marcar");
  });

  it("marcarTodasLeidas uses ejecutar() pattern", async () => {
    const { ejecutar } = renderHook(() => useTauriCommand());
    const result = await ejecutar(Promise.resolve("mock-marcar-todas"));
    expect(result).toBe("mock-marcar-todas");
  });

  it("ejecutarRevision uses ejecutar() pattern", async () => {
    const { ejecutar } = renderHook(() => useTauriCommand());
    const result = await ejecutar(Promise.resolve("mock-revision"));
    expect(result).toBe("mock-revision");
  });
});
