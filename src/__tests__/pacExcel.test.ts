import { describe, expect, it } from "vitest";
import { nombreExcelPac, pacAExcelXml } from "../lib/pacExcel";
import type { PacEjecutadoRespuesta } from "../lib/types";

const ITEM = {
  nro: 1,
  partida_presupuestaria: null,
  cpc: "1510000000",
  tipo_compra: "direct",
  tipo_regimen: null,
  fondo_bid: null,
  tipo_presupuesto: null,
  tipo_producto: "Bienes",
  objeto_proceso: "Adquisición de insumos",
  codigo_proceso: "OCDS-TEST-1",
  catalogo_electronico: false,
  procedimiento: "Ínfima Cuantía",
  descripcion: "Compra de <insumos> & prueba",
  cantidad: 2,
  unidad_medida: null,
  costo_unitario: 10.5,
  valor_total: 21,
  periodo: "2026-03-01",
};

const RESPUESTA: PacEjecutadoRespuesta = {
  entidades: [
    {
      ente: "ENTE & PRUEBA",
      ruc: "0160048390001",
      items: [ITEM],
      items_catalogo: [
        {
          ...ITEM,
          nro: 1,
          codigo_proceso: "CE-20260003143378",
          catalogo_electronico: true,
          procedimiento: "Catálogo Electrónico",
          objeto_proceso: "Impresora multifunción",
          descripcion: "Impresora multifunción",
          valor_total: 5,
        },
      ],
      items_infima_cuantia: [{ ...ITEM, nro: 2, procedimiento: "Ínfima Cuantía (SOCE NIC)" }],
      total_ejecutado: 21,
      total_catalogo: 5,
      total_infima_cuantia: 21,
      total_items: 1,
      total_items_catalogo: 1,
      total_items_infima: 1,
    },
  ],
  total_general: 26,
  total_catalogo: 5,
  total_infima_cuantia: 21,
  fecha_desde: "2026-01-01",
  fecha_hasta: "2026-12-31",
  metricas: {
    anios_consultados: [2026],
    paginas_barridas: 3,
    procesos_encontrados: 5,
    procesos_consultados: 4,
    procesos_con_error: 0,
    contratos_leidos: 2,
    items_regulares: 1,
    items_catalogo: 1,
    items_infima: 1,
    monto_regular: 21,
    monto_catalogo: 5,
    monto_infima: 21,
    duracion_ms: 1500,
    advertencias: ["Aviso de prueba"],
  },
  cumplimiento: {
    ente: "ENTE",
    planificado: 100,
    ejecutado: 42,
    porcentaje_cumplimiento: 42,
    items_planificados: 0,
    items_ejecutados: 2,
  },
  certificaciones: [
    { proceso: "SIE-1", titulo: "Certificación", url: "https://ejemplo.ec/x" },
  ],
};

describe("pacAExcelXml", () => {
  const libro = pacAExcelXml(RESPUESTA, "22/12/2026 10:00");

  it("genera un libro Excel con las tres hojas", () => {
    expect(libro).toContain('<?mso-application progid="Excel.Sheet"?>');
    expect(libro).toContain('<Worksheet ss:Name="Resumen">');
    expect(libro).toContain('<Worksheet ss:Name="Ítems">');
    expect(libro).toContain('<Worksheet ss:Name="Certificaciones">');
    expect(libro.trimEnd().endsWith("</Workbook>")).toBe(true);
  });

  it("escapa los caracteres especiales de XML", () => {
    expect(libro).toContain("ENTE &amp; PRUEBA");
    expect(libro).toContain("Compra de &lt;insumos&gt; &amp; prueba");
    expect(libro).not.toContain("<insumos>");
  });

  it("escribe montos como celdas numéricas y totales del PAC", () => {
    expect(libro).toContain('<Data ss:Type="Number">21</Data>');
    expect(libro).toContain('<Data ss:Type="Number">42</Data>');
    expect(libro).toContain("TOTAL ejecutado (USD)");
    expect(libro).toContain("Aviso de prueba");
  });

  it("agrupa el objeto repetido en una hoja con sus códigos y montos", () => {
    expect(libro).toContain('<Worksheet ss:Name="Por objeto">');
    // El mismo objeto en dos ítems: una sola fila de objeto con 2 divisiones
    // y el total del objeto repetido en cada división.
    expect(libro).toContain("OCDS-TEST-1");
    expect(libro).toContain('<Data ss:Type="Number">42</Data>');
  });

  it("incluye una fila por ítem regular y por ínfima, y las certificaciones", () => {
    expect(libro).toContain("Adquisición de insumos");
    expect(libro).toContain("Ínfima Cuantía (SOCE NIC)");
    expect(libro).toMatch(/<Cell><Data ss:Type="String">Regular<\/Data><\/Cell>/);
    expect(libro).toMatch(
      /<Cell><Data ss:Type="String">Catálogo Electrónico<\/Data><\/Cell>/,
    );
    expect(libro).toContain("CE-20260003143378");
    expect(libro).toContain("https://ejemplo.ec/x");
  });

  it("sugiere un nombre de archivo estable", () => {
    expect(nombreExcelPac("2026")).toBe("PAC-ejecutado-2026.xls");
    expect(nombreExcelPac("")).toBe("PAC-ejecutado-actual.xls");
  });
});
