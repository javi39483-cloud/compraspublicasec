import { describe, expect, it } from "vitest";
import { agruparDocumentosPartes } from "../lib/agruparPartes";

function nombres(docs: { nombre: string }[]): string[][] {
  return agruparDocumentosPartes(docs).map((grupo) =>
    grupo.map((d) => d.nombre),
  );
}

describe("agruparDocumentosPartes", () => {
  it("agrupa .partN.rar desordenados y los ordena por volumen", () => {
    const docs = [
      { nombre: "expediente.part03.rar" },
      { nombre: "expediente.part01.rar" },
      { nombre: "expediente.part02.rar" },
    ];
    expect(nombres(docs)).toEqual([
      ["expediente.part01.rar", "expediente.part02.rar", "expediente.part03.rar"],
    ]);
  });

  it("agrupa el estilo antiguo .rar/.r00/.r01 en orden", () => {
    const docs = [
      { nombre: "expediente.r01" },
      { nombre: "expediente.rar" },
      { nombre: "expediente.r00" },
    ];
    expect(nombres(docs)).toEqual([
      ["expediente.rar", "expediente.r00", "expediente.r01"],
    ]);
  });

  it("mantiene el agrupado histórico de partes USHAY (partN)", () => {
    const docs = [
      { nombre: "part2.ushay" },
      { nombre: "part0.ushay" },
      { nombre: "part1.ushay" },
    ];
    expect(nombres(docs)).toEqual([["part0.ushay", "part1.ushay", "part2.ushay"]]);
  });

  it("no agrupa volúmenes no consecutivos ni documentos simples", () => {
    const docs = [
      { nombre: "archivo.part1.rar" },
      { nombre: "otro.pdf" },
      { nombre: "archivo.part2.rar" },
      { nombre: "hoja.xlsx" },
    ];
    expect(nombres(docs)).toEqual([
      ["archivo.part1.rar"],
      ["otro.pdf"],
      ["archivo.part2.rar"],
      ["hoja.xlsx"],
    ]);
  });

  it("un solo archivo .rar queda intacto en su propio grupo", () => {
    expect(nombres([{ nombre: "pliego.rar" }])).toEqual([["pliego.rar"]]);
  });
});
