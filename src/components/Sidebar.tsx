/** Vistas disponibles en la carcasa de la app. */
export type Vista =
  | "buscar"
  | "infimas"
  | "pac"
  | "catalogos"
  | "alertas"
  | "pipeline"
  | "revisar"
  | "ajustes"
  | "aviso";

interface SidebarProps {
  vista: Vista;
  onSelect: (vista: Vista) => void;
}

const ITEMS: ReadonlyArray<{ id: Vista; label: string }> = [
  { id: "buscar", label: "Buscar" },
  { id: "catalogos", label: "Catálogos" },
  { id: "infimas", label: "Ínfimas" },
  { id: "pac", label: "PAC ejecutado" },
  { id: "alertas", label: "Mis CPC y alertas" },
  { id: "pipeline", label: "Oportunidades" },
  { id: "revisar", label: "Documentos" },
  { id: "ajustes", label: "Ajustes" },
  { id: "aviso", label: "Aviso legal" },
];

/**
 * Barra de navegación: lateral fija en escritorio; en pantallas <768px se
 * vuelve barra superior compacta con navegación horizontal deslizable
 * (una mano), sin reestructurar las vistas.
 */
export function Sidebar({ vista, onSelect }: SidebarProps) {
  return (
    <aside className="order-2 flex shrink-0 flex-row items-center border-t border-white/10 bg-emerald-950 text-white md:order-none md:w-60 md:flex-col md:items-stretch md:border-t-0">
      <div className="shrink-0 border-b-0 px-3 py-2 md:border-b md:border-white/10 md:px-5 md:py-5">
        <h1 className="text-sm font-semibold tracking-tight md:text-lg">
          COMPRASPUBLICASEC
        </h1>
        <p className="mt-1 hidden text-xs text-emerald-100/70 md:block">
          Tablero técnico de contratación pública
        </p>
      </div>

      <nav
        aria-label="Secciones"
        className="flex min-w-0 flex-1 flex-row gap-1 overflow-x-auto px-2 py-2 md:flex-col md:px-3 md:py-4"
      >
        {ITEMS.map((item) => {
          const activo = item.id === vista;
          return (
            <button
              key={item.id}
              type="button"
              aria-current={activo ? "page" : undefined}
              onClick={() => onSelect(item.id)}
              className={`shrink-0 rounded-md px-3 py-2 text-left text-sm font-medium whitespace-nowrap transition-colors ${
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

      <div className="mt-auto hidden px-5 py-4 text-xs leading-relaxed text-emerald-100/60 md:block">
        <p>Datos: API abierta del SERCOP ? Tus datos quedan en tu PC</p>
        <p className="mt-2 text-emerald-100/50">Herramienta independiente. No afiliada al SERCOP. Verifica en la fuente oficial.</p>
      </div>
    </aside>
  );
}
