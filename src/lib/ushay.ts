/**
 * Utilidades del formato .ushay (ZIP del pliego SOCE): el backend extrae
 * cada entrada interna como una sección `== nombre ==` seguida de su texto.
 */

/** Una sección/documento interno de un .ushay. */
export interface SeccionUshay {
  nombre: string;
  contenido: string;
}

/**
 * Divide el texto extraído de un .ushay en sus secciones internas. Si no
 * hay marcadores devuelve una sola sección con todo el texto. El texto
 * previo al primer marcador se conserva como «(encabezado)». Puro.
 */
export function seccionesUshay(texto: string): SeccionUshay[] {
  const marcador = /^==\s*(.+?)\s*==$/;
  const secciones: SeccionUshay[] = [];
  let actual: SeccionUshay = { nombre: "(encabezado)", contenido: "" };
  for (const linea of texto.split(/\r?\n/)) {
    const m = marcador.exec(linea.trim());
    if (m) {
      if (actual.contenido.trim() !== "" || actual.nombre !== "(encabezado)") {
        secciones.push(actual);
      }
      actual = { nombre: m[1], contenido: "" };
    } else {
      actual.contenido += `${linea}\n`;
    }
  }
  if (actual.contenido.trim() !== "" || actual.nombre !== "(encabezado)") {
    secciones.push(actual);
  }
  if (secciones.length === 0) {
    return [{ nombre: "(documento)", contenido: texto.trim() }];
  }
  if (secciones.length === 1 && secciones[0].nombre === "(encabezado)") {
    // Sin marcadores: todo el texto es el documento.
    return [{ nombre: "(documento)", contenido: secciones[0].contenido.trim() }];
  }
  return secciones.map((s) => ({
    nombre: s.nombre,
    contenido: s.contenido.trim(),
  }));
}

/** ¿El texto tiene varias secciones internas (típico de un .ushay)? */
export function esUshayConSecciones(secciones: readonly SeccionUshay[]): boolean {
  return (
    secciones.length > 1 ||
    (secciones.length === 1 && secciones[0].nombre !== "(documento)")
  );
}
