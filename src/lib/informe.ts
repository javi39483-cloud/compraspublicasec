import { formatearFechaHora } from "./format";
import type { AnalisisIA } from "./types";

/**
 * Veredicto efectivo de un análisis: el que trae el backend si no está
 * vacío; si no, se deriva de las severidades con las mismas reglas
 * (grave ⇒ errores graves; medio ⇒ observaciones; si no, sin errores
 * graves detectados). Puro.
 */
export function veredictoDe(a: Pick<AnalisisIA, "veredicto" | "hallazgos">): string {
  const directo = (a.veredicto ?? "").trim();
  if (directo !== "") return directo;
  const hallazgos = a.hallazgos ?? [];
  if (hallazgos.some((h) => h.severidad === "grave")) return "CON ERRORES GRAVES";
  if (hallazgos.some((h) => h.severidad === "medio")) return "CON OBSERVACIONES";
  return "SIN ERRORES GRAVES DETECTADOS";
}

const ORDEN_SEVERIDAD: Record<string, number> = { grave: 0, medio: 1, leve: 2 };

function seccion(lineas: string[], titulo: string, items: string[]): void {
  if (items.length === 0) return;
  lineas.push("", titulo);
  for (const item of items) lineas.push(`- ${item}`);
}

/**
 * Informe completo en texto plano de un análisis: resumen, requisitos,
 * LO QUE ESTÁ BIEN, LO QUE ESTÁ MAL (hallazgos agrupados por severidad
 * grave → medio → leve, orden estable dentro de cada grupo), puntos,
 * plazos, montos, riesgos y comparación con el contrato. Las secciones
 * vacías se omiten, excepto RESUMEN y LO QUE ESTÁ MAL, que siempre
 * aparecen. Puro y determinista.
 */
export function generarInformeCompleto(a: AnalisisIA): string {
  const lineas: string[] = [
    "INFORME COMPLETO DE REVISIÓN DEL PLIEGO",
    `Generado: ${formatearFechaHora(a.generado_en)} · Modelo: ${a.modelo}`,
    `VEREDICTO: ${veredictoDe(a)}`,
    "",
    "RESUMEN",
    a.resumen !== "" ? a.resumen : "—",
  ];

  seccion(lineas, "REQUISITOS MÍNIMOS", a.requisitos_minimos);

  seccion(lineas, "LO QUE ESTÁ BIEN", a.aspectos_correctos ?? []);

  lineas.push("", "LO QUE ESTÁ MAL");
  const hallazgos = [...(a.hallazgos ?? [])].sort(
    (x, y) =>
      (ORDEN_SEVERIDAD[x.severidad] ?? 1) - (ORDEN_SEVERIDAD[y.severidad] ?? 1),
  );
  if (hallazgos.length === 0) {
    lineas.push("- Sin hallazgos registrados.");
  } else {
    const grupos: [string, string][] = [
      ["grave", "HALLAZGOS GRAVES"],
      ["medio", "HALLAZGOS MEDIOS"],
      ["leve", "HALLAZGOS LEVES"],
    ];
    for (const [severidad, tituloGrupo] of grupos) {
      const delGrupo = hallazgos.filter((h) => h.severidad === severidad);
      if (delGrupo.length === 0) continue;
      lineas.push(tituloGrupo);
      for (const h of delGrupo) {
        lineas.push(`- ${h.titulo}: ${h.detalle}`);
        if (h.evidencia != null && h.evidencia !== "") {
          lineas.push(`  Evidencia: “${h.evidencia}”`);
        }
        if (h.referencia != null && h.referencia !== "") {
          lineas.push(`  Referencia: “${h.referencia}”`);
        }
      }
    }
  }

  seccion(lineas, "CONTRASTE DE DOCUMENTOS", a.contraste_documentos ?? []);

  seccion(lineas, "PUNTOS CLAVE", a.puntos_clave);
  seccion(lineas, "PLAZOS", a.plazos);
  seccion(lineas, "MONTOS", a.montos);
  seccion(lineas, "RIESGOS", a.riesgos);
  seccion(lineas, "COMPARACIÓN PLIEGO VS CONTRATO", a.comparacion_contrato);

  lineas.push(
    "",
    "Informe automático generado localmente; no sustituye la revisión legal ni la verificación en el portal.",
  );
  return lineas.join("\n");
}
