import { useEffect, useRef, useState } from "react";
import { buscarEntidadesCe } from "../lib/api";
import type { EntidadCe } from "../lib/types";

interface AutocompletarEntidadProps {
  id: string;
  label: string;
  value: string;
  onChange: (valor: string) => void;
  /** Se llama al elegir una sugerencia (permite rellenar RUC/nombre). */
  onSelect?: (entidad: EntidadCe) => void;
  placeholder?: string;
  disabled?: boolean;
  inputClassName: string;
  labelClassName: string;
  /** Texto de ayuda bajo el campo. */
  ayuda?: string;
}

/**
 * Input de entidad con autocompletado (typeahead) sobre el catálogo
 * electrónico. Filtra a medida que se escribe (>= 3 caracteres) y permite
 * seleccionar una entidad para confirmar nombre/RUC antes de buscar.
 */
export function AutocompletarEntidad({
  id,
  label,
  value,
  onChange,
  onSelect,
  placeholder,
  disabled,
  inputClassName,
  labelClassName,
  ayuda,
}: AutocompletarEntidadProps) {
  const [sugerencias, setSugerencias] = useState<EntidadCe[]>([]);
  const [abierto, setAbierto] = useState(false);
  const [cargando, setCargando] = useState(false);
  const [activo, setActivo] = useState(-1);
  const seqRef = useRef(0);
  const contenedorRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const q = value.trim();
    if (disabled || q.length < 3) {
      setSugerencias([]);
      setAbierto(false);
      setCargando(false);
      return;
    }
    const seq = ++seqRef.current;
    setCargando(true);
    const t = window.setTimeout(async () => {
      try {
        const res = await buscarEntidadesCe(q);
        if (seq !== seqRef.current) return;
        // Si el texto ya coincide exactamente con la única sugerencia, no molestar.
        const unicoExacto =
          res.length === 1 &&
          res[0].rs_entidad.trim().toLowerCase() === q.toLowerCase();
        setSugerencias(res);
        setAbierto(res.length > 0 && !unicoExacto);
        setActivo(-1);
      } catch {
        if (seq !== seqRef.current) return;
        setSugerencias([]);
        setAbierto(false);
      } finally {
        if (seq === seqRef.current) setCargando(false);
      }
    }, 300);
    return () => window.clearTimeout(t);
  }, [value, disabled]);

  // Cerrar al hacer clic fuera.
  useEffect(() => {
    function fuera(e: MouseEvent) {
      if (!contenedorRef.current?.contains(e.target as Node)) {
        setAbierto(false);
      }
    }
    document.addEventListener("mousedown", fuera);
    return () => document.removeEventListener("mousedown", fuera);
  }, []);

  function elegir(ent: EntidadCe) {
    onChange(ent.rs_entidad);
    onSelect?.(ent);
    setAbierto(false);
    setSugerencias([]);
  }

  function onKeyDown(e: React.KeyboardEvent<HTMLInputElement>) {
    if (!abierto || sugerencias.length === 0) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActivo((i) => Math.min(i + 1, sugerencias.length - 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActivo((i) => Math.max(i - 1, 0));
    } else if (e.key === "Enter" && activo >= 0) {
      e.preventDefault();
      elegir(sugerencias[activo]);
    } else if (e.key === "Escape") {
      setAbierto(false);
    }
  }

  return (
    <div ref={contenedorRef} className="relative">
      <label htmlFor={id} className={labelClassName}>
        {label}
      </label>
      <input
        id={id}
        type="text"
        role="combobox"
        aria-expanded={abierto}
        aria-autocomplete="list"
        aria-controls={`${id}-lista`}
        autoComplete="off"
        value={value}
        disabled={disabled}
        onChange={(e) => onChange(e.currentTarget.value)}
        onFocus={() => {
          if (sugerencias.length > 0) setAbierto(true);
        }}
        onKeyDown={onKeyDown}
        placeholder={placeholder}
        className={inputClassName}
      />
      {cargando && value.trim().length >= 3 && (
        <div className="pointer-events-none absolute right-3 top-[2.1rem] text-xs text-slate-400">
          …
        </div>
      )}
      {abierto && sugerencias.length > 0 && (
        <ul
          id={`${id}-lista`}
          role="listbox"
          className="absolute z-30 mt-1 max-h-64 w-full overflow-auto rounded-lg border border-slate-200 bg-white py-1 shadow-lg dark:border-slate-700 dark:bg-slate-900"
        >
          {sugerencias.map((ent, i) => (
            <li
              key={`${ent.id_entidad}-${ent.ruc_entidad ?? i}`}
              role="option"
              aria-selected={i === activo}
              className={`cursor-pointer px-3 py-2 text-sm ${
                i === activo
                  ? "bg-emerald-50 text-emerald-900 dark:bg-emerald-900/30 dark:text-emerald-100"
                  : "text-slate-800 hover:bg-slate-50 dark:text-slate-100 dark:hover:bg-slate-800"
              }`}
              onMouseDown={(e) => {
                e.preventDefault();
                elegir(ent);
              }}
              onMouseEnter={() => setActivo(i)}
            >
              <div className="font-medium leading-snug">{ent.rs_entidad}</div>
              {ent.ruc_entidad ? (
                <div className="text-xs text-slate-500 dark:text-slate-400">
                  RUC: {ent.ruc_entidad}
                </div>
              ) : null}
            </li>
          ))}
        </ul>
      )}
      {ayuda ? (
        <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">{ayuda}</p>
      ) : null}
    </div>
  );
}
