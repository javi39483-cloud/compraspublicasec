import { describe, expect, it } from "vitest";
import {
  generarInformeCompleto,
  semaforoDe,
  veredictoDe,
} from "../lib/informe";
import type { AnalisisIA } from "../lib/types";

const base: AnalisisIA = {
  resumen: "Resumen del pliego de prueba.",
  puntos_clave: ["Punto uno"],
  riesgos: ["Riesgo uno"],
  plazos: [],
  montos: ["USD 1000"],
  modelo: "extractivo (sin IA)",
  generado_en: "2026-12-16T10:30:00Z",
  fundamento: false,
  con_contexto_proceso: false,
  requisitos_minimos: ["Experiencia mínima de 2 años"],
  comparacion_contrato: ["Ítem X: pliego $90 → contrato $95"],
  hallazgos: [
    {
      severidad: "leve",
      titulo: "Cronograma no mencionado",
      detalle: "Sin cronograma.",
      evidencia: null,
      referencia: null,
      base_legal: null,
      correccion: null,
    },
    {
      severidad: "grave",
      titulo: "Anticipo sin garantía de anticipo",
      detalle: "Anticipo del 50% sin respaldo.",
      evidencia: "anticipo del 50%",
      referencia: "[P1] garantía de anticipo",
      base_legal: "RGLOSNCP (pasaje P1)",
      correccion: "Exigir garantía de anticipo por el monto anticipado.",
    },
    {
      severidad: "medio",
      titulo: "Forma de pago no mencionada",
      detalle: "Sin forma de pago.",
      evidencia: null,
      referencia: null,
      base_legal: null,
      correccion: null,
    },
  ],
  veredicto: "CON ERRORES GRAVES",
  aspectos_correctos: [
    "Garantía de fiel cumplimiento: mencionada (10%)",
    "Plazo de ejecución: mencionado",
  ],
  contraste_documentos: [
    "Estudio de Mercado vs pliego: presupuesto difiere — Estudio de Mercado $120,000.00, pliego $100,000.00 (20%).",
  ],
  checklist_faltantes: [
    "No se encontró entre los documentos analizados: PAC.",
  ],
};

describe("generarInformeCompleto", () => {
  it("encabezado, veredicto y nota final", () => {
    const informe = generarInformeCompleto(base);
    expect(informe).toContain("INFORME COMPLETO DE REVISIÓN DEL PLIEGO");
    expect(informe).toContain("Modelo: extractivo (sin IA)");
    expect(informe).toContain("VEREDICTO: CON ERRORES GRAVES");
    expect(informe).toContain("SEMÁFORO: Riesgo Alto");
    expect(informe).toContain("RESUMEN\nResumen del pliego de prueba.");
    expect(informe).toContain(
      "Informe automático generado localmente; no sustituye la revisión legal ni la verificación en el portal.",
    );
  });

  it("agrupa graves antes que medios y leves, con evidencia y referencia", () => {
    const informe = generarInformeCompleto(base);
    const iGraves = informe.indexOf("HALLAZGOS GRAVES");
    const iMedios = informe.indexOf("HALLAZGOS MEDIOS");
    const iLeves = informe.indexOf("HALLAZGOS LEVES");
    expect(iGraves).toBeGreaterThanOrEqual(0);
    expect(iMedios).toBeGreaterThan(iGraves);
    expect(iLeves).toBeGreaterThan(iMedios);
    expect(informe).toContain(
      "- Anticipo sin garantía de anticipo: Anticipo del 50% sin respaldo.",
    );
    expect(informe).toContain("Evidencia: “anticipo del 50%”");
    expect(informe).toContain("Referencia: “[P1] garantía de anticipo”");
    expect(informe).toContain("Base legal: “RGLOSNCP (pasaje P1)”");
    expect(informe).toContain(
      "Corrección: Exigir garantía de anticipo por el monto anticipado.",
    );
    expect(informe).toContain("- Forma de pago no mencionada: Sin forma de pago.");
    expect(informe).toContain("- Cronograma no mencionado: Sin cronograma.");
  });

  it("omite secciones vacías (plazos) y conserva las demás", () => {
    const informe = generarInformeCompleto(base);
    expect(informe).not.toContain("\nPLAZOS\n");
    expect(informe).toContain("REQUISITOS MÍNIMOS\n- Experiencia mínima de 2 años");
    expect(informe).toContain("PUNTOS CLAVE\n- Punto uno");
    expect(informe).toContain("MONTOS\n- USD 1000");
    expect(informe).toContain("RIESGOS\n- Riesgo uno");
    expect(informe).toContain(
      "COMPARACIÓN PLIEGO VS CONTRATO\n- Ítem X: pliego $90 → contrato $95",
    );
  });

  it("LO QUE ESTÁ BIEN va antes que LO QUE ESTÁ MAL y se omite si está vacío", () => {
    const informe = generarInformeCompleto(base);
    const iBien = informe.indexOf("LO QUE ESTÁ BIEN");
    const iMal = informe.indexOf("LO QUE ESTÁ MAL");
    expect(iBien).toBeGreaterThanOrEqual(0);
    expect(iMal).toBeGreaterThan(iBien);
    expect(informe).toContain(
      "LO QUE ESTÁ BIEN\n- Garantía de fiel cumplimiento: mencionada (10%)",
    );
    const sinBien = generarInformeCompleto({ ...base, aspectos_correctos: [] });
    expect(sinBien).not.toContain("LO QUE ESTÁ BIEN");
    expect(sinBien).toContain("LO QUE ESTÁ MAL");
  });

  it("MATRIZ DE TRAZABILIDAD tras los hallazgos + DOCUMENTOS FALTANTES; se omiten si están vacíos", () => {
    const informe = generarInformeCompleto(base);
    expect(informe).toContain(
      "MATRIZ DE TRAZABILIDAD Y CONSISTENCIA\n- Estudio de Mercado vs pliego: presupuesto difiere — Estudio de Mercado $120,000.00, pliego $100,000.00 (20%).",
    );
    expect(informe).toContain(
      "DOCUMENTOS FALTANTES\n- No se encontró entre los documentos analizados: PAC.",
    );
    expect(informe.indexOf("MATRIZ DE TRAZABILIDAD")).toBeGreaterThan(
      informe.indexOf("HALLAZGOS GRAVES"),
    );
    expect(informe.indexOf("DOCUMENTOS FALTANTES")).toBeLessThan(
      informe.indexOf("PUNTOS CLAVE"),
    );
    const sinContraste = generarInformeCompleto({
      ...base,
      contraste_documentos: [],
      checklist_faltantes: [],
    });
    expect(sinContraste).not.toContain("MATRIZ DE TRAZABILIDAD");
    expect(sinContraste).not.toContain("DOCUMENTOS FALTANTES");
  });

  it("sin hallazgos muestra la línea honesta y el veredicto derivado", () => {
    const informe = generarInformeCompleto({
      ...base,
      hallazgos: [],
      veredicto: "",
    });
    expect(informe).toContain("- Sin hallazgos registrados.");
    expect(informe).toContain("VEREDICTO: SIN ERRORES GRAVES DETECTADOS");
  });
});

describe("veredictoDe", () => {
  it("usa el veredicto guardado si no está vacío", () => {
    expect(veredictoDe(base)).toBe("CON ERRORES GRAVES");
    expect(veredictoDe({ ...base, veredicto: " CON OBSERVACIONES " })).toBe(
      "CON OBSERVACIONES",
    );
  });

  it("deriva de las severidades cuando viene vacío", () => {
    expect(veredictoDe({ ...base, veredicto: "" })).toBe("CON ERRORES GRAVES");
    expect(
      veredictoDe({
        veredicto: "",
        hallazgos: [
          { severidad: "medio", titulo: "t", detalle: "d", evidencia: null, referencia: null, base_legal: null, correccion: null },
        ],
      }),
    ).toBe("CON OBSERVACIONES");
    expect(veredictoDe({ veredicto: "", hallazgos: [] })).toBe(
      "SIN ERRORES GRAVES DETECTADOS",
    );
    expect(
      veredictoDe({
        veredicto: "",
        hallazgos: [
          { severidad: "leve", titulo: "t", detalle: "d", evidencia: null, referencia: null, base_legal: null, correccion: null },
        ],
      }),
    ).toBe("SIN ERRORES GRAVES DETECTADOS");
  });
});

describe("semaforoDe", () => {
  it("mapea veredicto/hallazgos a Riesgo Alto / Con Observaciones / Sin errores graves", () => {
    expect(semaforoDe(base)).toBe("Riesgo Alto");
    expect(
      semaforoDe({
        veredicto: "",
        hallazgos: [
          {
            severidad: "medio",
            titulo: "t",
            detalle: "d",
            evidencia: null,
            referencia: null,
            base_legal: null,
            correccion: null,
          },
        ],
      }),
    ).toBe("Con Observaciones");
    expect(semaforoDe({ veredicto: "", hallazgos: [] })).toBe(
      "Sin errores graves",
    );
    expect(
      semaforoDe({ ...base, veredicto: "SIN ERRORES GRAVES DETECTADOS", hallazgos: [] }),
    ).toBe("Sin errores graves");
  });
});
