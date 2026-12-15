// Gate de CSP y capabilities (Task 10).
// Falla (exit 1) si la CSP de producción falta/es débil o si los permisos
// de capabilities/default.json difieren del conjunto revisado.
// Uso: bun run scripts/verificar_csp.ts

import { readFileSync } from "node:fs";
import { join } from "node:path";

const root = join(import.meta.dir, "..");

function fail(mensaje: string): never {
  console.error(`ERROR CSP: ${mensaje}`);
  process.exit(1);
}

function leerJson(rutaRelativa: string): any {
  try {
    return JSON.parse(readFileSync(join(root, rutaRelativa), "utf-8"));
  } catch (e) {
    fail(`no se pudo leer ${rutaRelativa}: ${(e as Error).message}`);
  }
}

// --- CSP de producción ---
// Formas válidas según el schema de Tauri v2 (SecurityConfig.csp / devCsp):
// - string con la política completa, o
// - objeto { "default": "...", "dev": "..." } (se toma "default"), o
// - objeto de directivas { "default-src": "...", "script-src": [...] , ... }
function politicaProduccion(csp: unknown): string {
  if (typeof csp === "string") return csp;
  if (csp && typeof csp === "object") {
    const obj = csp as Record<string, unknown>;
    if (typeof obj["default"] === "string") return obj["default"] as string;
    return Object.entries(obj)
      .map(([directiva, valor]) => {
        const fuentes = Array.isArray(valor) ? valor.join(" ") : String(valor);
        return `${directiva} ${fuentes}`;
      })
      .join("; ");
  }
  return "";
}

function fuentesDe(politica: string, directiva: string): string[] {
  for (const parte of politica.split(";")) {
    const tokens = parte.trim().split(/\s+/).filter(Boolean);
    if (tokens[0] === directiva) return tokens.slice(1);
  }
  return [];
}

const conf = leerJson("src-tauri/tauri.conf.json");
const cspCruda = conf?.app?.security?.csp;
if (cspCruda === null || cspCruda === undefined || cspCruda === "") {
  fail(
    "app.security.csp falta o es null en src-tauri/tauri.conf.json. " +
      "Sin CSP no se debe compilar ni distribuir ningún instalador.",
  );
}
const prod = politicaProduccion(cspCruda);

if (!prod.includes("default-src 'self'")) {
  fail(`la CSP de producción debe contener "default-src 'self'". Actual: ${prod || "(vacía)"}`);
}
if (!prod.includes("object-src 'none'")) {
  fail(`la CSP de producción debe contener "object-src 'none'". Actual: ${prod}`);
}
if (prod.includes("unsafe-eval")) {
  fail(`la CSP de producción no debe contener 'unsafe-eval'. Actual: ${prod}`);
}
for (const directiva of ["default-src", "script-src"]) {
  if (fuentesDe(prod, directiva).includes("*")) {
    fail(`la CSP de producción no debe usar comodín "*" en ${directiva}. Actual: ${prod}`);
  }
}

// --- Capabilities: conjunto exacto revisado ---
const PERMISOS_REVISADOS = [
  "core:default",
  "notification:allow-is-permission-granted",
  "notification:allow-request-permission",
  "notification:allow-notify",
  "dialog:allow-open",
  "dialog:allow-save",
  "opener:allow-open-url",
  "opener:allow-open-path",
];

const caps = leerJson("src-tauri/capabilities/default.json");
const permisosCrudos: unknown[] = Array.isArray(caps?.permissions) ? caps.permissions : [];
const permisos = permisosCrudos.map((p: any) =>
  typeof p === "string" ? p : p?.identifier,
);
if (permisos.some((p) => typeof p !== "string" || p === "")) {
  fail(`hay permisos sin identificador válido en capabilities/default.json: ${JSON.stringify(permisosCrudos)}`);
}

const esperados = new Set(PERMISOS_REVISADOS);
const actuales = new Set(permisos as string[]);
const faltan = [...esperados].filter((p) => !actuales.has(p));
const sobran = [...actuales].filter((p) => !esperados.has(p));
if (faltan.length > 0 || sobran.length > 0 || permisos.length !== actuales.size) {
  const partes: string[] = [];
  if (faltan.length) partes.push(`faltan permisos revisados: ${faltan.join(", ")}`);
  if (sobran.length) partes.push(`hay permisos no revisados: ${sobran.join(", ")}`);
  if (permisos.length !== actuales.size) partes.push("hay permisos duplicados");
  fail(
    `capabilities/default.json no coincide con el conjunto revisado (${partes.join("; ")}). ` +
      `Revisado: ${PERMISOS_REVISADOS.join(", ")}. Actual: ${[...actuales].join(", ")}.`,
  );
}

console.log("OK CSP (producción):", prod);
console.log(
  `OK capabilities: ${actuales.size} permisos coinciden con el conjunto revisado (${[...actuales].sort().join(", ")}).`,
);
console.log("Gate CSP superado: se puede compilar/distribuir.");
