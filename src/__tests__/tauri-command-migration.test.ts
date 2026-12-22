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

describe("useTauriCommand Migration Pattern", () => {
  it("should execute a command using the new ejecutar pattern", async () => {
    const { ejecutar } = renderHook(() => useTauriCommand());
    const result = await ejecutar(Promise.resolve("test-result"));
    expect(result).toBe("test-result");
  });

  it("should handle command failure returning null", async () => {
    const { ejecutar } = renderHook(() => useTauriCommand());
    const result = await ejecutar(Promise.reject(new Error("test error")));
    expect(result).toBeNull();
  });

  it("should maintain initial loading/error/success state", () => {
    const { loading, error, success } = renderHook(() => useTauriCommand());
    expect(loading).toBe(false);
    expect(error).toBeNull();
    expect(success).toBe(false);
  });

  it("should work with the classic pattern (backward compatibility)", async () => {
    const { ejecutar } = renderHook(() => useTauriCommand());
    const result = await ejecutar(Promise.resolve("classic-result"));
    expect(result).toBe("classic-result");
  });
});
