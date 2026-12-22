import { describe, expect, it } from "vitest";
import { esUshayConSecciones, seccionesUshay } from "../lib/ushay";

const BUNDLE = `== proceso.xml ==
Entidad: MUNICIPIO DE QUITO
Presupuesto: 1200

== pliego.docx ==
Garantía de fiel cumplimiento 2%.

== anexo.xml ==
Plazo de ejecución 30 días.`;

describe("seccionesUshay", () => {
  it("divide el bundle en sus entradas internas", () => {
    const secciones = seccionesUshay(BUNDLE);
    expect(secciones.map((s) => s.nombre)).toEqual([
      "proceso.xml",
      "pliego.docx",
      "anexo.xml",
    ]);
    expect(secciones[1].contenido).toContain("Garantía de fiel cumplimiento");
  });

  it("sin marcadores devuelve una sola sección con todo", () => {
    const secciones = seccionesUshay("Texto plano sin secciones.");
    expect(secciones).toEqual([
      { nombre: "(documento)", contenido: "Texto plano sin secciones." },
    ]);
    expect(esUshayConSecciones(secciones)).toBe(false);
  });

  it("conserva el texto previo al primer marcador como encabezado", () => {
    const secciones = seccionesUshay("preludio\n== a.xml ==\ncuerpo");
    expect(secciones[0].nombre).toBe("(encabezado)");
    expect(secciones[0].contenido).toBe("preludio");
    expect(secciones[1]).toEqual({ nombre: "a.xml", contenido: "cuerpo" });
    expect(esUshayConSecciones(secciones)).toBe(true);
  });

  it("no confunde líneas comunes con marcadores", () => {
    const secciones = seccionesUshay("== no cierra\n==x==\ny");
    expect(secciones.map((s) => s.nombre)).toEqual([
      "(encabezado)",
      "x",
    ]);
  });
});
