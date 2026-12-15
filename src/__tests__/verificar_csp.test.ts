import { describe, expect, it } from "vitest";
import {
  normalizarCsp,
  verificarConfig,
  CSP_PROD_ESPERADA,
  CSP_DEV_ESPERADA,
} from "../../scripts/verificar_csp";
import tauriConf from "../../src-tauri/tauri.conf.json";
import capabilitiesJson from "../../src-tauri/capabilities/default.json";

// Configuración y capabilities REALES del repo: si alguien toca los archivos
// fijados sin actualizar el gate (o al revés), el test (1) falla.
const configReal: unknown = tauriConf;
const capabilitiesReal: unknown = capabilitiesJson;

function clonar(valor: unknown): unknown {
  return JSON.parse(JSON.stringify(valor)) as unknown;
}

function comoRegistro(valor: unknown): Record<string, unknown> {
  if (typeof valor !== "object" || valor === null || Array.isArray(valor)) {
    throw new Error("se esperaba un objeto JSON");
  }
  return valor as Record<string, unknown>;
}

function seguridadDe(config: unknown): Record<string, unknown> {
  return comoRegistro(comoRegistro(config)["app"])["security"] as Record<string, unknown>;
}

function cspDe(config: unknown): string {
  const csp = seguridadDe(config)["csp"];
  if (typeof csp !== "string") throw new Error("csp real no es string");
  return csp;
}

function devCspDe(config: unknown): string {
  const devCsp = seguridadDe(config)["devCsp"];
  if (typeof devCsp !== "string") throw new Error("devCsp real no es string");
  return devCsp;
}

describe("verificarConfig (gate CSP/capabilities fijado)", () => {
  it("(1) pasa con tauri.conf.json y capabilities reales del repo", () => {
    expect(verificarConfig(configReal, capabilitiesReal)).toEqual([]);
  });

  it("(2) falla si script-src de producción suma 'unsafe-inline'", () => {
    const config = clonar(configReal);
    seguridadDe(config)["csp"] = cspDe(config).replace(
      "script-src 'self';",
      "script-src 'self' 'unsafe-inline';",
    );
    const errores = verificarConfig(config, capabilitiesReal);
    expect(errores.length).toBeGreaterThan(0);
    expect(errores.join("\n")).toContain("script-src");
  });

  it("(3) falla con 'UNSAFE-EVAL' en mayúsculas en script-src de producción", () => {
    const config = clonar(configReal);
    seguridadDe(config)["csp"] = cspDe(config).replace(
      "script-src 'self';",
      "script-src 'self' 'UNSAFE-EVAL';",
    );
    expect(verificarConfig(config, capabilitiesReal).length).toBeGreaterThan(0);
  });

  it("(4) falla si se agrega https://evil.example a connect-src de producción", () => {
    const config = clonar(configReal);
    seguridadDe(config)["csp"] = cspDe(config).replace(
      "connect-src 'self' ipc: http://ipc.localhost;",
      "connect-src 'self' ipc: http://ipc.localhost https://evil.example;",
    );
    const errores = verificarConfig(config, capabilitiesReal);
    expect(errores.length).toBeGreaterThan(0);
    expect(errores.join("\n")).toContain("evil.example");
  });

  it("(5) falla si la política de desarrollo se copia a producción (csp := devCsp)", () => {
    const config = clonar(configReal);
    seguridadDe(config)["csp"] = devCspDe(config);
    expect(verificarConfig(config, capabilitiesReal).length).toBeGreaterThan(0);
  });

  it("(6) falla si el scope de opener:allow-open-path se amplía a $APPDATA/**", () => {
    const capabilities = clonar(capabilitiesReal);
    const permisos = comoRegistro(capabilities)["permissions"] as unknown[];
    for (const permiso of permisos) {
      if (typeof permiso !== "object" || permiso === null) continue;
      const registro = comoRegistro(permiso);
      if (registro["identifier"] === "opener:allow-open-path") {
        registro["allow"] = [{ path: "$APPDATA/**" }];
      }
    }
    expect(verificarConfig(configReal, capabilities).length).toBeGreaterThan(0);
  });

  it("(7) falla si se agrega un permiso extra (fs:allow-read)", () => {
    const capabilities = clonar(capabilitiesReal);
    (comoRegistro(capabilities)["permissions"] as unknown[]).push("fs:allow-read");
    const errores = verificarConfig(configReal, capabilities);
    expect(errores.length).toBeGreaterThan(0);
    expect(errores.join("\n")).toContain("fs:allow-read");
  });

  it("(extra) falla con csp en forma de objeto: debe ser string", () => {
    const config = clonar(configReal);
    seguridadDe(config)["csp"] = { "default-src": "'self'" };
    const errores = verificarConfig(config, capabilitiesReal);
    expect(errores.join("\n")).toContain(
      "forma de csp no soportada: debe ser string",
    );
  });
});

describe("normalizarCsp", () => {
  it("(8) es insensible a mayúsculas y espacios/semicolones extra", () => {
    const normalizada = normalizarCsp("  DEFAULT-SRC   'SELF';;  Script-Src 'self' ; ; ");
    expect([...(normalizada.get("default-src") ?? [])]).toEqual(["'self'"]);
    expect([...(normalizada.get("script-src") ?? [])]).toEqual(["'self'"]);
    expect(normalizarCsp("script-src 'SELF'").get("script-src")).toEqual(
      normalizarCsp("SCRIPT-SRC 'self'").get("script-src"),
    );
  });

  it("las políticas fijadas de producción y desarrollo difieren solo en los deltas permitidos", () => {
    expect(CSP_PROD_ESPERADA.get("script-src")).toEqual(new Set(["'self'"]));
    expect(CSP_DEV_ESPERADA.get("script-src")).toEqual(
      new Set(["'self'", "'unsafe-inline'"]),
    );
    const devConnect = CSP_DEV_ESPERADA.get("connect-src") ?? new Set<string>();
    expect(devConnect.has("ws://localhost:1420")).toBe(true);
    expect(devConnect.has("http://localhost:1420")).toBe(true);
    const prodConnect = CSP_PROD_ESPERADA.get("connect-src") ?? new Set<string>();
    expect(prodConnect.has("ws://localhost:1420")).toBe(false);
  });
});
