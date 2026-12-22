/**
 * Agrupa documentos consecutivos que son volúmenes de un mismo archivo
 * dividido y los ordena por número de volumen (el portal lista las partes
 * desordenadas). Formatos reconocidos:
 * - Nuevo: `archivo.part01.rar`, `archivo.part02.rar`… (también `.zip`)
 * - Antiguo RAR: `archivo.rar`, `archivo.r00`, `archivo.r01`…
 * - Antiguo ZIP dividido: `archivo.zip`, `archivo.z00`…
 * - Genérico: `archivo.001`, `archivo.002`…
 * - Histórico (USHAY/pliegos): cualquier nombre con `partN` (p. ej.
 *   `part0.ushay`), como antes.
 * Solo se agrupan los consecutivos con la misma base, igual que antes.
 */
interface InfoVolumen {
  base: string;
  indice: number;
}

function infoVolumen(nombre: string): InfoVolumen | null {
  let m = /^(.*?)\.part\s*(\d+)\.(?:rar|zip)$/i.exec(nombre);
  if (m !== null) return { base: m[1].toLowerCase(), indice: Number(m[2]) };
  m = /^(.*)\.r(\d\d)$/i.exec(nombre);
  if (m !== null) return { base: m[1].toLowerCase(), indice: Number(m[2]) + 2 };
  m = /^(.*)\.z(\d\d)$/i.exec(nombre);
  if (m !== null) return { base: m[1].toLowerCase(), indice: Number(m[2]) + 2 };
  m = /^(.*)\.(\d{3})$/i.exec(nombre);
  if (m !== null) return { base: m[1].toLowerCase(), indice: Number(m[2]) };
  m = /^(.*)\.(?:rar|zip)$/i.exec(nombre);
  if (m !== null) return { base: m[1].toLowerCase(), indice: 1 };
  m = /^(.*?part)\s*(\d+)/i.exec(nombre);
  if (m !== null) return { base: m[1].toLowerCase(), indice: Number(m[2]) };
  return null;
}

/** Agrupa los volúmenes consecutivos de cada archivo dividido, ordenados
 * por índice de volumen dentro de cada grupo. Los documentos simples
 * quedan en grupos de uno, en su orden original. */
export function agruparDocumentosPartes<T extends { nombre: string }>(
  docs: T[],
): T[][] {
  const grupos: T[][] = [];
  let baseAnterior: string | null = null;
  for (const doc of docs) {
    const info = infoVolumen(doc.nombre);
    const base = info !== null ? info.base : null;
    if (base !== null && base === baseAnterior) {
      grupos[grupos.length - 1].push(doc);
    } else {
      grupos.push([doc]);
    }
    baseAnterior = base;
  }
  return grupos.map((grupo) =>
    [...grupo].sort(
      (a, b) =>
        (infoVolumen(a.nombre)?.indice ?? 0) -
        (infoVolumen(b.nombre)?.indice ?? 0),
    ),
  );
}
