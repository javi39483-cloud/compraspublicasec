/** Vistas disponibles en la carcasa de la app. */
export type Vista =
  | "buscar"
  | "infimas"
  | "alertas"
  | "pipeline"
  | "revisar"
  | "ajustes";

interface SidebarProps {
  vista: Vista;
  onSelect: (vista: Vista) => void;
}

const ITEMS: ReadonlyArray<{ id: Vista; label: string }> = [
  { id: "buscar", label: "Buscar" },
  { id: "infimas", label: "Ínfimas" },
  { id: "alertas", label: "Mis CPC y alertas" },
  { id: "pipeline", label: "Pipeline" },
  { id: "revisar", label: "Revisar pliegos" },
  { id: "ajustes", label: "Ajustes" },
];

/** Barra lateral fija: título, navegación y nota de procedencia de datos. */
export function Sidebar({ vista, onSelect }: SidebarProps) {
  return (
    <aside className="flex w-60 shrink-0 flex-col bg-emerald-950 text-white">
      <div className="border-b border-white/10 px-5 py-5">
        <h1 className="text-lg font-semibold tracking-tight">
          COMPRASPUBLICASEC
        </h1>
        <p className="mt-1 text-xs text-emerald-100/70">
          Tablero técnico de contratación pública
        </p>
      </div>

      <nav aria-label="Secciones" className="flex flex-col gap-1 px-3 py-4">
        {ITEMS.map((item) => {
          const activo = item.id === vista;
          return (
            <button
              key={item.id}
              type="button"
              aria-current={activo ? "page" : undefined}
              onClick={() => onSelect(item.id)}
              className={`rounded-md px-3 py-2 text-left text-sm font-medium transition-colors ${
                activo
                  ? "bg-white/15 text-white"
                  : "text-emerald-50/80 hover:bg-white/5 hover:text-white"
              }`}
            >
              {item.label}
            </button>
          );
        })}
      </nav>

      <p className="mt-auto px-5 py-4 text-xs leading-relaxed text-emerald-100/60">
        Datos: API abierta del SERCOP · Tus datos quedan en tu PC
      </p>
    </aside>
  );
}
