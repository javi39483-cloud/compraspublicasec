import type { PacEjecutadoRespuesta, PacItemEjecutado } from "./types";

/**
 * Exporta el PAC ejecutado a Excel sin dependencias: SpreadsheetML 2003
 * (`.xls`), un formato XML que Excel y LibreOffice abren como libro con
 * varias hojas. Es texto, así que se guarda con el mismo mecanismo que los
 * documentos (selector de ruta en escritorio, descarga en la web).
 */

function xml(valor: unknown): string {
  return String(valor ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

type Celda = string | number | null | undefined;

function fila(celdas: Celda[]): string {
  const celdasXml = celdas
    .map((c) => {
      if (typeof c === "number" && Number.isFinite(c)) {
        return `<Cell><Data ss:Type="Number">${c}</Data></Cell>`;
      }
      return `<Cell><Data ss:Type="String">${xml(c)}</Data></Cell>`;
    })
    .join("");
  return `<Row>${celdasXml}</Row>`;
}

function hoja(nombre: string, filas: string[]): string {
  return `<Worksheet ss:Name="${xml(nombre)}"><Table>${filas.join("")}</Table></Worksheet>`;
}

function filaItem(ente: string, seccion: string, item: PacItemEjecutado): string {
  return fila([
    ente,
    seccion,
    item.codigo_proceso,
    item.nro,
    item.cpc,
    item.tipo_compra,
    item.procedimiento,
    item.catalogo_electronico ? "Sí" : "No",
    item.descripcion,
    item.objeto_proceso,
    item.tipo_producto,
    item.cantidad,
    item.unidad_medida,
    item.costo_unitario,
    item.valor_total,
    item.periodo,
  ]);
}

/** Libro Excel del PAC ejecutado: hojas Resumen, Ítems y Certificaciones. */
export function pacAExcelXml(
  respuesta: PacEjecutadoRespuesta,
  generadoEn: string,
): string {
  const m = respuesta.metricas;
  const resumen: string[] = [fila(["Campo", "Valor"]), fila(["Generado", generadoEn])];
  resumen.push(fila(["Período desde", respuesta.fecha_desde ?? "(todo)"]));
  resumen.push(fila(["Período hasta", respuesta.fecha_hasta ?? "(todo)"]));
  for (const e of respuesta.entidades) {
    resumen.push(fila([`Ente: ${e.ente}`, ""]));
    resumen.push(fila(["RUC", e.ruc ?? ""]));
    resumen.push(fila(["Total ejecutado regular (USD)", e.total_ejecutado]));
    resumen.push(fila(["Total Catálogo Electrónico (USD)", e.total_catalogo ?? 0]));
    resumen.push(fila(["Total Ínfima Cuantía (USD)", e.total_infima_cuantia]));
    resumen.push(fila(["Ítems regulares", e.total_items]));
    resumen.push(fila(["Ítems Catálogo Electrónico", e.total_items_catalogo ?? 0]));
    resumen.push(fila(["Ítems Ínfima Cuantía", e.total_items_infima]));
  }
  resumen.push(fila(["TOTAL procesos + catálogo (USD)", respuesta.total_general]));
  resumen.push(fila(["TOTAL Catálogo Electrónico (USD)", respuesta.total_catalogo ?? 0]));
  resumen.push(fila(["TOTAL Ínfima Cuantía (USD)", respuesta.total_infima_cuantia]));
  resumen.push(
    fila([
      "TOTAL ejecutado (USD)",
      respuesta.total_general + respuesta.total_infima_cuantia,
    ]),
  );
  const c = respuesta.cumplimiento;
  if (c) {
    resumen.push(fila(["Cumplimiento: planificado (USD)", c.planificado ?? ""]));
    resumen.push(fila(["Cumplimiento: ejecutado (USD)", c.ejecutado]));
    resumen.push(
      fila([
        "Cumplimiento: porcentaje",
        c.porcentaje_cumplimiento === null || c.porcentaje_cumplimiento === undefined
          ? ""
          : Math.round(c.porcentaje_cumplimiento * 100) / 100,
      ]),
    );
  }
  if (m) {
    resumen.push(fila(["Años consultados", m.anios_consultados.join(", ")]));
    resumen.push(fila(["Páginas barridas", m.paginas_barridas]));
    resumen.push(fila(["Procesos encontrados", m.procesos_encontrados]));
    resumen.push(fila(["Procesos consultados", m.procesos_consultados]));
    resumen.push(fila(["Procesos con error", m.procesos_con_error]));
    resumen.push(fila(["Contratos leídos", m.contratos_leidos]));
    resumen.push(fila(["Duración (s)", Math.round(m.duracion_ms / 100) / 10]));
    for (const aviso of m.advertencias) {
      resumen.push(fila(["Advertencia", aviso]));
    }
  }

  const items: string[] = [
    fila([
      "Ente",
      "Apartado",
      "Código del proceso",
      "Nro",
      "CPC",
      "Tipo de compra",
      "Procedimiento",
      "Catálogo electrónico",
      "Descripción",
      "Objeto del proceso",
      "Tipo de producto",
      "Cantidad",
      "Unidad",
      "Costo unitario (USD)",
      "Valor total (USD)",
      "Período",
    ]),
  ];
  for (const e of respuesta.entidades) {
    for (const item of e.items) items.push(filaItem(e.ente, "Regular", item));
    for (const item of e.items_catalogo ?? []) {
      items.push(filaItem(e.ente, "Catálogo Electrónico", item));
    }
    for (const item of e.items_infima_cuantia) {
      items.push(filaItem(e.ente, "Ínfima Cuantía", item));
    }
  }

  // Un objeto repetido sale UNA vez, con la división por código de proceso
  // y lo gastado en cada uno.
  const porObjeto: string[] = [
    fila([
      "Objeto de contratación",
      "Proceso",
      "Procedimiento",
      "Apartado",
      "Valor (USD)",
      "Total del objeto (USD)",
    ]),
  ];
  const objetos = new Map<
    string,
    { total: number; filas: { proceso: string; procedimiento: string; apartado: string; valor: number }[] }
  >();
  for (const e of respuesta.entidades) {
    const apartados: [string, PacItemEjecutado[]][] = [
      ["Regular", e.items],
      ["Catálogo Electrónico", e.items_catalogo ?? []],
      ["Ínfima Cuantía", e.items_infima_cuantia],
    ];
    for (const [apartado, items] of apartados) {
      for (const item of items) {
        const clave = (item.objeto_proceso ?? "Sin objeto").trim();
        const grupo = objetos.get(clave) ?? { total: 0, filas: [] };
        const valor = item.valor_total ?? 0;
        grupo.total += valor;
        grupo.filas.push({
          proceso: item.codigo_proceso ?? "",
          procedimiento: item.procedimiento ?? "",
          apartado,
          valor,
        });
        objetos.set(clave, grupo);
      }
    }
  }
  for (const [objeto, grupo] of objetos) {
    const divisiones = [...grupo.filas].sort((a, b) => b.valor - a.valor);
    for (const d of divisiones) {
      porObjeto.push(
        fila([objeto, d.proceso, d.procedimiento, d.apartado, d.valor, grupo.total]),
      );
    }
  }

  const certificaciones: string[] = [
    fila(["Proceso", "Título", "URL"]),
    ...(respuesta.certificaciones ?? []).map((c) =>
      fila([c.proceso, c.titulo, c.url]),
    ),
  ];

  return (
    '<?xml version="1.0" encoding="UTF-8"?>\n' +
    '<?mso-application progid="Excel.Sheet"?>\n' +
    '<Workbook xmlns="urn:schemas-microsoft-com:office:spreadsheet" ' +
    'xmlns:ss="urn:schemas-microsoft-com:office:spreadsheet">' +
    hoja("Resumen", resumen) +
    hoja("Por objeto", porObjeto) +
    hoja("Ítems", items) +
    hoja("Certificaciones", certificaciones) +
    "</Workbook>\n"
  );
}

/** Nombre de archivo sugerido para el Excel del PAC. */
export function nombreExcelPac(anio: string): string {
  const limpio = anio.replace(/[^0-9A-Za-z-]+/g, "").trim();
  return `PAC-ejecutado-${limpio === "" ? "actual" : limpio}.xls`;
}
