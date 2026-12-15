export type TipoBanner = "info" | "aviso" | "error" | "exito";

interface StateBannerProps {
  tipo: TipoBanner;
  mensaje: string;
  accionLabel?: string;
  onAccion?: () => void;
  /** Deshabilita el botón de acción (p. ej. mientras hay otra carga en curso). */
  accionDeshabilitada?: boolean;
}

const CLASES: Record<TipoBanner, string> = {
  info: "border-slate-400 bg-slate-50 text-slate-800",
  aviso: "border-amber-500 bg-amber-50 text-amber-900",
  error: "border-red-500 bg-red-50 text-red-900",
  exito: "border-green-600 bg-green-50 text-green-900",
};

/**
 * Aviso con borde izquierdo de color. `mensaje` se renderiza SIEMPRE como
 * texto React (nunca HTML): los strings remotos no se interpretan.
 */
export function StateBanner({
  tipo,
  mensaje,
  accionLabel,
  onAccion,
  accionDeshabilitada,
}: StateBannerProps) {
  return (
    <div
      role={tipo === "error" ? "alert" : "status"}
      className={`flex items-center gap-3 border-l-4 px-4 py-3 text-sm ${CLASES[tipo]}`}
    >
      <span className="min-w-0 flex-1">{mensaje}</span>
      {accionLabel !== undefined && onAccion !== undefined ? (
        <button
          type="button"
          onClick={onAccion}
          disabled={accionDeshabilitada === true}
          className="shrink-0 rounded-md border border-current px-3 py-1 text-xs font-semibold hover:bg-black/5 disabled:cursor-not-allowed disabled:opacity-50"
        >
          {accionLabel}
        </button>
      ) : null}
    </div>
  );
}
