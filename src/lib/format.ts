/**
 * Formateo puro para la UI (sin dependencias del DOM).
 * Determinista: `cuentaRegresiva` recibe el instante actual inyectado.
 */

function dosDigitos(n: number): string {
  return String(n).padStart(2, "0");
}

function fechaValida(iso: string | null | undefined): Date | null {
  if (iso == null || iso.trim() === "") return null;
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? null : d;
}

/** `12345.5` → `"$12,345.50"`; null/undefined/no finito → `"—"`. */
export function formatearUSD(
  valor: number | null | undefined,
): string {
  if (valor == null || !Number.isFinite(valor)) return "—";
  const agrupado = Math.abs(valor).toLocaleString("en-US", {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  });
  return `${valor < 0 ? "-" : ""}$${agrupado}`;
}

/** ISO → `dd/mm/aaaa` (partes locales); inválido → `"—"`. */
export function formatearFecha(iso: string | null | undefined): string {
  const d = fechaValida(iso);
  if (d === null) return "—";
  return `${dosDigitos(d.getDate())}/${dosDigitos(d.getMonth() + 1)}/${d.getFullYear()}`;
}

/** ISO → `dd/mm/aaaa hh:mm` (partes locales); inválido → `"—"`. */
export function formatearFechaHora(iso: string | null | undefined): string {
  const d = fechaValida(iso);
  if (d === null) return "—";
  return `${dosDigitos(d.getDate())}/${dosDigitos(d.getMonth() + 1)}/${d.getFullYear()} ${dosDigitos(d.getHours())}:${dosDigitos(d.getMinutes())}`;
}

/**
 * Cuenta regresiva en días calendario (local):
 * futuro >1 `Cierra en N días`, 1 `Cierra mañana`, 0 `Cierra hoy`;
 * pasado: `Cerró hace N días`, 1 `Cerró ayer`, 0 `Cerró hoy`.
 * ISO inválido/ausente → `null`.
 */
export function cuentaRegresiva(
  iso: string | null | undefined,
  ahoraMs: number,
): string | null {
  const d = fechaValida(iso);
  if (d === null || !Number.isFinite(ahoraMs)) return null;
  const ahora = new Date(ahoraMs);
  const inicio = (x: Date): number =>
    new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const dias = Math.round((inicio(d) - inicio(ahora)) / 86_400_000);
  if (dias > 1) return `Cierra en ${dias} días`;
  if (dias === 1) return "Cierra mañana";
  if (dias === 0) return "Cierra hoy";
  if (dias === -1) return "Cerró ayer";
  return `Cerró hace ${-dias} días`;
}
