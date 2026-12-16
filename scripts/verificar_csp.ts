// Gate de CSP y capabilities (Task 10, endurecido SEC-T10-1/2).
// Compara la configuración REAL contra políticas/permisos fijados exactos:
// cualquier directiva, token, permiso o scope distinto (agregado, quitado o
// modificado) hace fallar el gate con exit 1. Uso: bun run scripts/verificar_csp.ts
//
// El módulo es importable sin efectos secundarios: la ejecución principal
// solo corre cuando el archivo es el programa principal (bun run / node),
// nunca al importarlo desde los tests (vitest).

// --- Políticas fijadas (SEC-T10-4) ---
// Producción: mínima. La webview nunca hace fetch a SERCOP (eso lo hace el
// backend con reqwest), no carga imágenes ni webfonts remotas, ni <style>.
// Excepciones deliberadas de la vista previa de documentos: `img-src`
// admite `data:`/`blob:` (miniaturas y PDF/imagen en base64 entregados por
// el backend) y `object-src` admite `'self' blob:` para incrustar el PDF
// en un `<object>` desde un Blob local. Nada remoto nuevo entra por ahí.
export const CSP_PROD_TEXTO =
  "default-src 'self'; script-src 'self'; style-src 'self'; style-src-attr 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self'; connect-src 'self' ipc: http://ipc.localhost; object-src 'self' blob:; frame-src 'self' blob:; base-uri 'self'; form-action 'self'";

// Desarrollo: idéntica a producción EXCEPTO el preámbulo inline de Vite
// ('unsafe-inline' en script-src) y el HMR (ws/http en localhost:1420).
export const CSP_DEV_TEXTO =
  "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self'; style-src-attr 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self'; connect-src 'self' ipc: http://ipc.localhost ws://localhost:1420 http://localhost:1420; object-src 'self' blob:; frame-src 'self' blob:; base-uri 'self'; form-action 'self'";

/** Normaliza una política CSP: directiva → conjunto de fuentes (minúsculas). */
export function normalizarCsp(texto: string): Map<string, Set<string>> {
  const resultado = new Map<string, Set<string>>();
  for (const clausula of texto.split(";")) {
    const tokens = clausula.trim().split(/\s+/).filter(Boolean);
    if (tokens.length === 0) continue;
    const directiva = tokens[0]!.toLowerCase();
    const fuentes = tokens.slice(1).map((t) => t.toLowerCase());
    const existentes = resultado.get(directiva) ?? new Set<string>();
    for (const fuente of fuentes) existentes.add(fuente);
    resultado.set(directiva, existentes);
  }
  return resultado;
}

export const CSP_PROD_ESPERADA: Map<string, Set<string>> = normalizarCsp(CSP_PROD_TEXTO);
export const CSP_DEV_ESPERADA: Map<string, Set<string>> = normalizarCsp(CSP_DEV_TEXTO);

// --- Permisos fijados: copia literal y en orden de capabilities/default.json ---
export const PERMISOS_ESPERADOS: readonly unknown[] = [
  "core:default",
  "notification:allow-is-permission-granted",
  "notification:allow-request-permission",
  "notification:allow-notify",
  "dialog:allow-open",
  "dialog:allow-save",
  {
    identifier: "opener:allow-open-url",
    allow: [
      { url: "https://portal.compraspublicas.gob.ec/*" },
      { url: "https://www.compraspublicas.gob.ec/*" },
      { url: "https://datosabiertos.compraspublicas.gob.ec/*" },
    ],
  },
  {
    identifier: "opener:allow-open-path",
    allow: [{ path: "$APPDATA/attachments/**/*" }],
  },
];

// --- Utilidades de narrowing (sin any) ---
function esRegistro(valor: unknown): valor is Record<string, unknown> {
  return typeof valor === "object" && valor !== null && !Array.isArray(valor);
}

function deepEqual(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (Array.isArray(a) && Array.isArray(b)) {
    return a.length === b.length && a.every((item, i) => deepEqual(item, b[i]));
  }
  if (esRegistro(a) && esRegistro(b)) {
    const clavesA = Object.keys(a).sort();
    const clavesB = Object.keys(b).sort();
    return (
      clavesA.length === clavesB.length &&
      clavesA.every((clave, i) => clave === clavesB[i] && deepEqual(a[clave], b[clave]))
    );
  }
  return false;
}

function compararPolitica(
  nombre: string,
  actual: Map<string, Set<string>>,
  esperada: Map<string, Set<string>>,
  errores: string[],
): void {
  const directivas = new Set([...esperada.keys(), ...actual.keys()]);
  for (const directiva of [...directivas].sort()) {
    const fuentesActuales = actual.get(directiva);
    const fuentesEsperadas = esperada.get(directiva);
    if (fuentesEsperadas && !fuentesActuales) {
      errores.push(`CSP ${nombre}: falta la directiva ${directiva} 'self'. Política fijada: ${nombre === "producción" ? CSP_PROD_TEXTO : CSP_DEV_TEXTO}`);
      continue;
    }
    if (!fuentesEsperadas && fuentesActuales) {
      errores.push(
        `CSP ${nombre}: directiva no permitida ${directiva} (${[...fuentesActuales].sort().join(" ")}). La política fijada no la incluye.`,
      );
      continue;
    }
    if (fuentesActuales && fuentesEsperadas) {
      const faltan = [...fuentesEsperadas].filter((f) => !fuentesActuales.has(f)).sort();
      const sobran = [...fuentesActuales].filter((f) => !fuentesEsperadas.has(f)).sort();
      if (faltan.length > 0 || sobran.length > 0) {
        const partes: string[] = [];
        if (faltan.length > 0) partes.push(`faltan fuentes: ${faltan.join(" ")}`);
        if (sobran.length > 0) partes.push(`sobran fuentes: ${sobran.join(" ")}`);
        errores.push(
          `CSP ${nombre}: la directiva ${directiva} difiere de la política fijada (${partes.join("; ")}).`,
        );
      }
    }
  }
}

function resumenPermisos(permisos: readonly unknown[]): string {
  return permisos
    .map((p) => (typeof p === "string" ? p : esRegistro(p) && typeof p["identifier"] === "string" ? (p["identifier"] as string) : JSON.stringify(p)))
    .join(", ");
}

/**
 * Verifica config de Tauri + capabilities contra los valores fijados.
 * Devuelve la lista de errores en español (vacía = OK). Nunca lanza.
 */
export function verificarConfig(config: unknown, capabilities: unknown): string[] {
  const errores: string[] = [];

  // --- CSP ---
  if (!esRegistro(config)) {
    errores.push("config: tauri.conf.json no es un objeto JSON válido.");
  } else {
    const app = esRegistro(config["app"]) ? config["app"] : undefined;
    const security = app && esRegistro(app["security"]) ? app["security"] : undefined;
    if (!security) {
      errores.push("config.app.security: falta la sección de seguridad en tauri.conf.json.");
    } else {
      const csp = security["csp"];
      if (typeof csp !== "string") {
        errores.push(
          "config.app.security.csp: forma de csp no soportada: debe ser string" +
            (csp === undefined || csp === null
              ? " (falta o es null; sin CSP no se debe distribuir ningún instalador)."
              : ` (recibido: ${Array.isArray(csp) ? "arreglo" : typeof csp}).`),
        );
      } else {
        compararPolitica("producción", normalizarCsp(csp), CSP_PROD_ESPERADA, errores);
      }

      const devCsp = security["devCsp"];
      if (typeof devCsp !== "string") {
        errores.push(
          "config.app.security.devCsp: forma no soportada: debe ser string (la política de desarrollo fijada es obligatoria)",
        );
      } else {
        compararPolitica("desarrollo", normalizarCsp(devCsp), CSP_DEV_ESPERADA, errores);
      }
    }
  }

  // --- Capabilities ---
  if (!esRegistro(capabilities)) {
    errores.push("capabilities: default.json no es un objeto JSON válido.");
  } else {
    const permisos = capabilities["permissions"];
    if (!Array.isArray(permisos)) {
      errores.push("capabilities.permissions: falta el arreglo de permisos o no es un arreglo.");
    } else if (!deepEqual(permisos, PERMISOS_ESPERADOS)) {
      errores.push(
        "capabilities.permissions: no coincide exactamente con los permisos revisados y fijados " +
          `(incluidos los scopes de opener). Esperado: ${resumenPermisos(PERMISOS_ESPERADOS)}. ` +
          `Actual: ${resumenPermisos(permisos)}.`,
      );
    }
  }

  return errores;
}

// --- Ejecución principal (solo como programa; inocuo al importar en tests) ---
interface ProcesoMinimo {
  argv: string[];
  exit: (code: number) => never;
}

function proceso(): ProcesoMinimo | undefined {
  return (globalThis as unknown as { process?: ProcesoMinimo }).process;
}

async function main(): Promise<void> {
  const meta = import.meta as unknown as { dir?: string };
  const raiz = meta.dir ? `${meta.dir}/..` : ".";
  // Imports dinámicos con specifier no literal: el módulo no arrastra
  // dependencias de Node al evaluarse (importarlo en vitest es inocuo y
  // `tsc` no necesita @types/node).
  const specFs: string = "node:fs";
  const { readFileSync } = (await import(specFs)) as {
    readFileSync: (ruta: string, codificacion: string) => string;
  };

  const errores: string[] = [];
  let config: unknown;
  let capabilities: unknown;
  try {
    config = JSON.parse(readFileSync(`${raiz}/src-tauri/tauri.conf.json`, "utf-8")) as unknown;
  } catch (e) {
    errores.push(`no se pudo leer src-tauri/tauri.conf.json: ${e instanceof Error ? e.message : String(e)}`);
  }
  try {
    capabilities = JSON.parse(
      readFileSync(`${raiz}/src-tauri/capabilities/default.json`, "utf-8"),
    ) as unknown;
  } catch (e) {
    errores.push(
      `no se pudo leer src-tauri/capabilities/default.json: ${e instanceof Error ? e.message : String(e)}`,
    );
  }

  if (errores.length === 0) errores.push(...verificarConfig(config, capabilities));

  const proc = proceso();
  if (errores.length > 0) {
    for (const error of errores) console.error(`ERROR CSP: ${error}`);
    proc?.exit(1);
    return;
  }
  console.log("OK CSP (producción):", CSP_PROD_TEXTO);
  console.log("OK CSP (desarrollo):", CSP_DEV_TEXTO);
  console.log(
    `OK capabilities: ${PERMISOS_ESPERADOS.length} permisos coinciden exactamente con el conjunto revisado (${resumenPermisos(PERMISOS_ESPERADOS)}).`,
  );
  console.log("Gate CSP superado: se puede compilar/distribuir.");
}

const metaPrincipal = import.meta as unknown as { main?: boolean };
const argv1 = proceso()?.argv?.[1] ?? "";
const esProgramaPrincipal =
  metaPrincipal.main === true || /(^|[\\/])verificar_csp\.ts$/.test(argv1);
if (esProgramaPrincipal) {
  void main();
}
