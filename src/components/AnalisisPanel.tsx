import { useState } from "react";
import { formatearFechaHora } from "../lib/format";
import {
  generarInformeCompleto,
  semaforoDe,
  veredictoDe,
} from "../lib/informe";
import type { AnalisisIA, Hallazgo } from "../lib/types";
import { CLASE_BOTON_SECUNDARIO } from "./clases";

/**
 * Cuerpo compartido del resultado de un análisis (documento local en
 * Revisar o pliego completo del proceso en la ficha): línea meta (modelo ·
 * fecha · fundamento/contexto), veredicto, resumen, hallazgos por
 * severidad y secciones por bullets solo si no están vacías. El botón
 * «Mostrar informe completo» despliega el informe en texto plano
 * copiable. El contenedor y el título los pone cada vista.
 * Todos los textos se renderizan como texto React, nunca HTML.
 */
export function AnalisisPanel({ analisis }: { analisis: AnalisisIA }) {
  const [mostrarInforme, setMostrarInforme] = useState(false);
  const [avisoCopia, setAvisoCopia] = useState<string | null>(null);
  const veredicto = veredictoDe(analisis);
  const claseVeredicto = veredicto.includes("SIN ERRORES")
    ? "text-green-700"
    : veredicto.includes("OBSERVACIONES")
      ? "text-amber-700"
      : veredicto.includes("ERRORES GRAVES")
        ? "text-red-700"
        : "text-slate-700";

  async function copiarInforme(): Promise<void> {
    try {
      await navigator.clipboard.writeText(generarInformeCompleto(analisis));
      setAvisoCopia("Copiado");
    } catch {
      setAvisoCopia("No se pudo copiar");
    }
  }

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
      <div className="mt-1 flex flex-wrap items-start justify-between gap-2">
        <p className="text-xs text-slate-500">
          Modelo: {analisis.modelo} · {meta}
        </p>
        <button
          type="button"
          aria-expanded={mostrarInforme}
          onClick={() => {
            setMostrarInforme((v) => !v);
            setAvisoCopia(null);
          }}
          className={CLASE_BOTON_SECUNDARIO}
        >
          Mostrar informe completo
        </button>
      </div>
      <p className={`mt-2 text-sm font-semibold ${claseVeredicto}`}>
        Veredicto: {veredicto}{" "}
        <span
          className={`ml-1 inline-block rounded-full px-2 py-0.5 text-xs font-semibold ${
            semaforoDe(analisis) === "Riesgo Alto"
              ? "bg-red-100 text-red-900"
              : semaforoDe(analisis) === "Con Observaciones"
                ? "bg-amber-100 text-amber-900"
                : "bg-green-100 text-green-900"
          }`}
        >
          Semáforo: {semaforoDe(analisis)}
        </span>
      </p>
      {mostrarInforme ? (
        <div className="mt-3">
          <pre className="max-h-96 overflow-auto rounded-md border border-slate-200 bg-slate-50 p-3 text-xs leading-relaxed whitespace-pre-wrap text-slate-800">
            {generarInformeCompleto(analisis)}
          </pre>
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => void copiarInforme()}
              className={CLASE_BOTON_SECUNDARIO}
            >
              Copiar informe
            </button>
            {avisoCopia !== null ? (
              <span role="status" className="text-xs text-slate-600">
                {avisoCopia}
              </span>
            ) : null}
          </div>
        </div>
      ) : null}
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
        titulo="Garantías exigidas"
        items={analisis.garantias_exigidas ?? []}
      />
      <SeccionAnalisis
        titulo="Parámetros de calificación"
        items={analisis.parametros_calificacion ?? []}
      />
      <SeccionAnalisis
        titulo="Equipo mínimo/técnico"
        items={analisis.equipo_tecnico ?? []}
      />
      <SeccionAnalisis
        titulo="Experiencia del equipo"
        items={analisis.experiencia_equipo ?? []}
      />
      {analisis.aspectos_correctos.length > 0 ? (
        <div className="mt-4">
          <h4 className="text-sm font-semibold text-slate-900">
            Lo que está bien
          </h4>
          <ul className="mt-1 space-y-1 text-sm text-green-900">
            {analisis.aspectos_correctos.map((aspecto, i) => (
              <li key={`${i}-${aspecto.slice(0, 24)}`}>✓ {aspecto}</li>
            ))}
          </ul>
        </div>
      ) : null}
      {analisis.hallazgos.length > 0 ? (
        <h4 className="mt-4 text-sm font-semibold text-slate-900">
          Lo que está mal (hallazgos)
        </h4>
      ) : null}
      <SeccionHallazgos
        titulo="Hallazgos graves"
        hallazgos={analisis.hallazgos.filter((h) => h.severidad === "grave")}
        clase="text-red-900"
      />
      <SeccionHallazgos
        titulo="Hallazgos medios"
        hallazgos={analisis.hallazgos.filter((h) => h.severidad === "medio")}
        clase="text-amber-900"
      />
      <SeccionHallazgos
        titulo="Hallazgos leves"
        hallazgos={analisis.hallazgos.filter((h) => h.severidad === "leve")}
      />
      <SeccionAnalisis
        titulo="Matriz de trazabilidad y consistencia"
        items={analisis.contraste_documentos ?? []}
      />
      <SeccionAnalisis
        titulo="Documentos faltantes"
        items={analisis.checklist_faltantes ?? []}
      />
      <SeccionAnalisis
        titulo="Criterios de análisis"
        items={analisis.criterios_analisis ?? []}
      />
      <SeccionAnalisis
        titulo="Caras del proceso revisadas"
        items={analisis.caras_analisis ?? []}
      />
      <SeccionAnalisis
        titulo="Fases del proceso"
        items={analisis.fases_proceso ?? []}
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
      {(analisis.comparativa_items ?? []).length > 0 ? (
        <div className="mt-4">
          <h4 className="text-sm font-semibold text-slate-900">
            Comparativa de ítems entre documentos
          </h4>
          {analisis.comparativa_resumen !== undefined &&
          analisis.comparativa_resumen !== "" ? (
            <p className="mt-1 text-sm text-slate-700">
              {analisis.comparativa_resumen}
            </p>
          ) : null}
          <ul className="mt-1 list-disc space-y-1 pl-5 text-sm text-slate-800">
            {(analisis.comparativa_items ?? []).map((it, i) => (
              <li key={`${i}-${it.detalle.slice(0, 20)}`}>
                <span className="font-medium">{it.detalle}</span>
                {it.cpc !== null ? ` · CPC ${it.cpc}` : ""}
                {it.diferencia_valor !== null
                  ? ` · diferencia ${it.diferencia_valor.toFixed(2)} (${
                      it.diferencia_pct?.toFixed(1) ?? "0"
                    }%)`
                  : ""}
                {it.cpc_faltante_en.length > 0
                  ? ` · CPC faltante en ${it.cpc_faltante_en.join(", ")}`
                  : ""}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </>
  );
}

interface SeccionHallazgosProps {
  titulo: string;
  hallazgos: Hallazgo[];
  clase?: string;
}

/** Grupo de hallazgos de una severidad; no se renderiza si está vacío. */
function SeccionHallazgos({ titulo, hallazgos, clase }: SeccionHallazgosProps) {
  if (hallazgos.length === 0) return null;
  return (
    <div className="mt-4">
      <h4 className="text-sm font-semibold text-slate-900">{titulo}</h4>
      <ul
        className={`mt-1 list-disc space-y-1 pl-5 text-sm text-slate-800 ${clase ?? ""}`}
      >
        {hallazgos.map((h, i) => (
          <li key={`${i}-${h.titulo.slice(0, 24)}`}>
            <span className="font-medium">{h.titulo}:</span> {h.detalle}
            {h.evidencia != null && h.evidencia !== "" ? (
              <span className="block text-xs text-slate-600">
                Evidencia: “{h.evidencia}”
              </span>
            ) : null}
            {h.referencia != null && h.referencia !== "" ? (
              <span className="block text-xs text-slate-500">
                Referencia: “{h.referencia}”
              </span>
            ) : null}
            {h.base_legal != null && h.base_legal !== "" ? (
              <span className="block text-xs text-slate-600">
                Base legal: “{h.base_legal}”
              </span>
            ) : null}
            {h.correccion != null && h.correccion !== "" ? (
              <span className="block text-xs text-slate-700">
                Corrección: {h.correccion}
              </span>
            ) : null}
          </li>
        ))}
      </ul>
    </div>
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
