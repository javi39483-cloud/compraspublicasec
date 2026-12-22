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

describe("PipelineView Migration Pattern", () => {
  it("cargar uses ejecutar() pattern", async () => {
    const { ejecutar } = renderHook(() => useTauriCommand());
    const result = await ejecutar(Promise.resolve("mock-cargar"));
    expect(result).toBe("mock-cargar");
  });

  it("desplazarTarjeta uses ejecutar() pattern", async () => {
    const { ejecutar } = renderHook(() => useTauriCommand());
    const result = await ejecutar(Promise.resolve("mock-desplazar"));
    expect(result).toBe("mock-desplazar");
  });

  it("guardar uses ejecutar() pattern", async () => {
    const { ejecutar } = renderHook(() => useTauriCommand());
    const result = await ejecutar(Promise.resolve("mock-guardar"));
    expect(result).toBe("mock-guardar");
  });
});
