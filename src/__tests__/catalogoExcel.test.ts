import { describe, expect, it } from "vitest";
import {
  nombreExcelCatalogo,
  ordenesCatalogoAExcelXml,
} from "../lib/catalogoExcel";
import type { OrdenCompraCe } from "../lib/types";

const ORDEN: OrdenCompraCe = {
  codigo: "CE-20260003143378",
  entidad: "EMPRESA PUBLICA <X>",
  ruc_entidad: "0160048390001",
  tipo_catalogo: "Catálogo de vigencia tecnológica",
  estado: "Revisada",
  proveedor: "KMSOLUTIONS S.A.",
  ruc_proveedor: "1792094429001",
  monto: 563.5,
  fecha_emision: "2026-12-09 15:55:22",
};

describe("ordenesCatalogoAExcelXml", () => {
  const libro = ordenesCatalogoAExcelXml(
    [{ periodo: "3er período 2026", orden: ORDEN }],
    "22/12/2026 17:40",
  );

  it("genera un libro con las hojas Órdenes y Resumen", () => {
    expect(libro).toContain('<?mso-application progid="Excel.Sheet"?>');
    expect(libro).toContain('<Worksheet ss:Name="Órdenes">');
    expect(libro).toContain('<Worksheet ss:Name="Resumen">');
    expect(libro.trimEnd().endsWith("</Workbook>")).toBe(true);
  });

  it("escribe la orden con su período, monto numérico y total", () => {
    expect(libro).toContain("CE-20260003143378");
    expect(libro).toContain("3er período 2026");
    expect(libro).toContain('<Data ss:Type="Number">563.5</Data>');
    expect(libro).toContain("TOTAL");
  });

  it("escapa el XML de los textos", () => {
    expect(libro).toContain("EMPRESA PUBLICA &lt;X&gt;");
    expect(libro).not.toContain("<X>");
  });

  it("sin órdenes deja el total en cero", () => {
    const vacio = ordenesCatalogoAExcelXml([], "22/12/2026");
    expect(vacio).toContain('<Data ss:Type="Number">0</Data>');
    expect(nombreExcelCatalogo("2026")).toBe("Catalogo-ordenes-2026.xls");
    expect(nombreExcelCatalogo("")).toBe("Catalogo-ordenes-actual.xls");
  });
});
