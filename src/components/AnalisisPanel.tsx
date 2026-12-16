import { formatearFechaHora } from "../lib/format";
import type { AnalisisIA } from "../lib/types";

/**
 * Cuerpo compartido del resultado de un análisis (documento local en
 * Revisar o pliego completo del proceso en la ficha): línea meta (modelo ·
 * fecha · fundamento/contexto), resumen y secciones por bullets solo si
 * no están vacías. El contenedor y el título los pone cada vista.
 * Todos los textos se renderizan como texto React, nunca HTML.
 */
export function AnalisisPanel({ analisis }: { analisis: AnalisisIA }) {
  const meta = [
    formatearFechaHora(analisis.generado_en),
    analisis.fundamento
      ? "Con fundamento legal local"
      : analisis.modelo.startsWith("extractivo")
        ? "Análisis básico sin IA"
        : "Sin base legal cargada (sin citas legales)",
    ...(analisis.con_contexto_proceso
      ? ["Con datos oficiales del proceso"]
      : []),
  ].join(" · ");

  return (
    <>
      <p className="mt-1 text-xs text-slate-500">
        Modelo: {analisis.modelo} · {meta}
      </p>
      {analisis.resumen !== "" ? (
        <p className="mt-3 text-sm leading-relaxed text-slate-800">
          {analisis.resumen}
        </p>
      ) : null}
      <SeccionAnalisis titulo="Puntos clave" items={analisis.puntos_clave} />
      <SeccionAnalisis
        titulo="Requisitos mínimos"
        items={analisis.requisitos_minimos}
      />
      <SeccionAnalisis
        titulo="Riesgos y observaciones"
        items={analisis.riesgos}
        clase="text-amber-900"
      />
      <SeccionAnalisis titulo="Plazos" items={analisis.plazos} />
      <SeccionAnalisis titulo="Montos" items={analisis.montos} />
      <SeccionAnalisis
        titulo="Comparación pliego vs contrato"
        items={analisis.comparacion_contrato}
      />
    </>
  );
}

interface SeccionAnalisisProps {
  titulo: string;
  items: string[];
  clase?: string;
}

/** Sección de bullets del análisis; no se renderiza si está vacía. */
function SeccionAnalisis({ titulo, items, clase }: SeccionAnalisisProps) {
  if (items.length === 0) return null;
  return (
    <div className="mt-4">
      <h4 className="text-sm font-semibold text-slate-900">{titulo}</h4>
      <ul
        className={`mt-1 list-disc space-y-1 pl-5 text-sm text-slate-800 ${clase ?? ""}`}
      >
        {items.map((item, i) => (
          <li key={`${i}-${item.slice(0, 24)}`}>{item}</li>
        ))}
      </ul>
    </div>
  );
}
