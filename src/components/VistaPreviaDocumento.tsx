import { useEffect, useRef, useState } from "react";
import {
  aCommandError,
  abrirEnlace,
  analizarDocumentoRemoto,
  elegirRutaGuardadoDocumento,
  explorarArchivo,
  extraerEntradaArchivo,
  guardarDocumentoSoce,
  leerIaRemota,
  previsualizarDocumento,
} from "../lib/api";
import type {
  AnalisisIA,
  CommandError,
  EntradaArchivo,
  EntradaExtraida,
  VistaPrevia,
} from "../lib/types";
import { formatearTamano } from "../lib/format";
import { AnalisisPanel } from "./AnalisisPanel";
import { PdfCanvas } from "./PdfCanvas";
import { CLASE_BOTON_PRIMARIO, CLASE_BOTON_SECUNDARIO } from "./clases";
import { StateBanner } from "./StateBanner";

export interface DocumentoPrevisualizable {
  nombre: string;
  categoria?: string | null;
  url: string;
  /** URLs adicionales del mismo documento dividido en partes (part0…partN). */
  urls?: string[];
}

interface VistaPreviaDocumentoProps {
  doc: DocumentoPrevisualizable | null;
  onCerrar: () => void;
  onDescargar: (url: string) => void;
  /** Código del proceso para contrastar el análisis (opcional). */
  codigoProceso?: string | null;
}

/** base64 → Blob URL para el `<object>` de PDF (se revoca al cerrar). */
function blobUrlDesdeBase64(base64: string, tipo: string): string | null {
  try {
    const binario = atob(base64);
    const bytes = new Uint8Array(binario.length);
    for (let i = 0; i < binario.length; i++) {
      bytes[i] = binario.charCodeAt(i);
    }
    return URL.createObjectURL(new Blob([bytes], { type: tipo }));
  } catch {
    return null;
  }
}

/**
 * Modal de vista previa de un documento del SOCE: pide el texto/binario
 * al backend (descarga acotada en el host oficial) y lo muestra como PDF
 * incrustado (cuando hay base64), imagen o texto extraído. Incluye el
 * análisis remoto del mismo documento (IA local/remota según Ajustes)
 * con su panel de resultados.
 */
export function VistaPreviaDocumento({
  doc,
  onCerrar,
  onDescargar,
  codigoProceso,
}: VistaPreviaDocumentoProps) {
  const [vista, setVista] = useState<VistaPrevia | null>(null);
  const [cargandoVista, setCargandoVista] = useState(false);
  const [errorVista, setErrorVista] = useState<CommandError | null>(null);
  const [analisis, setAnalisis] = useState<AnalisisIA | null>(null);
  const [analizando, setAnalizando] = useState(false);
  const [errorAnalisis, setErrorAnalisis] = useState<CommandError | null>(
    null,
  );
  const [urlPdf, setUrlPdf] = useState<string | null>(null);
  const seqRef = useRef(0);
  // Explorador del archivo comprimido (RAR/ZIP/USHAY) del documento.
  const [entradas, setEntradas] = useState<EntradaArchivo[] | null>(null);
  const [explorando, setExplorando] = useState(false);
  const [errorExplorador, setErrorExplorador] = useState<CommandError | null>(
    null,
  );
  const [entradaSel, setEntradaSel] = useState<string | null>(null);
  const [entradaExtraida, setEntradaExtraida] =
    useState<EntradaExtraida | null>(null);
  const [cargandoEntrada, setCargandoEntrada] = useState(false);
  const [guardando, setGuardando] = useState(false);
  const [avisoGuardado, setAvisoGuardado] = useState<string | null>(null);

  const abierto = doc !== null;
  const nombreDoc = doc?.nombre ?? "";
  const urlDoc = doc?.url ?? "";
  // Partes del mismo documento (part0…partN): se unen en el backend.
  const urlsDoc =
    doc?.urls !== undefined && doc.urls.length > 0
      ? doc.urls
      : urlDoc === ""
        ? []
        : [urlDoc];
  const categoriaDoc = doc?.categoria ?? null;

  useEffect(() => {
    if (!abierto) {
      setVista(null);
      setErrorVista(null);
      setAnalisis(null);
      setErrorAnalisis(null);
      return;
    }
    const seq = ++seqRef.current;
    setCargandoVista(true);
    setErrorVista(null);
    setAnalisis(null);
    setErrorAnalisis(null);
    setEntradas(null);
    setErrorExplorador(null);
    setEntradaSel(null);
    setEntradaExtraida(null);
    setAvisoGuardado(null);
    previsualizarDocumento(urlDoc, nombreDoc)
      .then((v) => {
        if (seq !== seqRef.current) return;
        setVista(v);
      })
      .catch((e: unknown) => {
        if (seq !== seqRef.current) return;
        setVista(null);
        setErrorVista(
          aCommandError(
            e,
            "No se pudo cargar la vista previa. Descarga el documento para verlo.",
          ),
        );
      })
      .finally(() => {
        if (seq === seqRef.current) setCargandoVista(false);
      });
  }, [abierto, urlDoc, nombreDoc, seqRef]);

  // Blob del PDF: se crea al llegar la vista y se revoca al cambiar/cerrar.
  useEffect(() => {
    if (vista?.pdf_base64 == null) {
      setUrlPdf(null);
      return;
    }
    const creada = blobUrlDesdeBase64(vista.pdf_base64, "application/pdf");
    setUrlPdf(creada);
    return () => {
      if (creada !== null) URL.revokeObjectURL(creada);
    };
  }, [vista]);

  if (!abierto) return null;

  async function abrirEnNavegador(): Promise<void> {
    try {
      await abrirEnlace(urlDoc);
    } catch {
      setErrorVista({
        codigo: "ERROR",
        mensaje:
          "No se pudo abrir el documento en el navegador. Ábrelo desde tu navegador con el botón Descargar.",
      });
    }
  }

  /** Guarda el documento en disco con un nombre localizable (código +
   * título) en vez de dejar que el navegador lo baje como número. */
  async function guardarEnDisco(): Promise<void> {
    if (guardando) return;
    try {
      const limpio = (t: string) =>
        t.replace(/[\\/:*?"<>|]+/g, "-").replace(/\s+/g, " ").trim();
      const sugerido = [codigoProceso ?? null, limpio(nombreDoc)]
        .filter((v) => v !== null && v !== "")
        .join(" - ");
      const destino = await elegirRutaGuardadoDocumento(sugerido);
      if (destino === null) return; // Cancelado en el selector.
      setGuardando(true);
      setAvisoGuardado(null);
      const rutaFinal = await guardarDocumentoSoce(urlDoc, destino);
      setAvisoGuardado(`Guardado en: ${rutaFinal}`);
    } catch (e) {
      setErrorVista(aCommandError(e, "No se pudo guardar el documento."));
    } finally {
      setGuardando(false);
    }
  }

  async function analizar(): Promise<void> {
    if (analizando) return;
    setAnalizando(true);
    setErrorAnalisis(null);
    try {
      const resultado = await analizarDocumentoRemoto(
        urlDoc,
        nombreDoc,
        codigoProceso ?? undefined,
        undefined,
        leerIaRemota(),
      );
      setAnalisis(resultado);
    } catch (e) {
      setAnalisis(null);
      setErrorAnalisis(
        aCommandError(
          e,
          "No se pudo analizar el documento. Inténtalo de nuevo.",
        ),
      );
    } finally {
      setAnalizando(false);
    }
  }

  /** Lista el contenido del archivo comprimido (RAR/ZIP/USHAY) del documento. */
  async function explorar(): Promise<void> {
    if (explorando) return;
    setExplorando(true);
    setErrorExplorador(null);
    try {
      setEntradas(await explorarArchivo(urlsDoc));
    } catch (e) {
      setEntradas(null);
      setErrorExplorador(
        aCommandError(e, "No se pudo leer el contenido del archivo."),
      );
    } finally {
      setExplorando(false);
    }
  }

  /** Extrae una entrada del archivo y la prepara para previsualizar. */
  async function abrirEntrada(nombre: string): Promise<void> {
    if (cargandoEntrada) return;
    setEntradaSel(nombre);
    setEntradaExtraida(null);
    setCargandoEntrada(true);
    try {
      setEntradaExtraida(await extraerEntradaArchivo(urlsDoc, nombre));
    } catch (e) {
      setEntradaExtraida({
        nombre,
        texto: `⚠ ${aCommandError(e, "No se pudo previsualizar esa entrada.").mensaje}`,
        pdf_base64: null,
        imagen_data_url: null,
      });
    } finally {
      setCargandoEntrada(false);
    }
  }

  // El texto va SIEMPRE abierto cuando existe: en visores sin PDF
  // incrustable (WebView2/Android) el contenido sigue disponible.
  // Android WebView no renderiza PDF: ahí se omite el <iframe> (quedaría
  // en blanco) y se muestra el texto extraído.
  const puedePdfIncrustado = !/Android/i.test(navigator.userAgent);
  const textoBloque =
    vista?.texto != null && vista.texto !== "" ? (
      <details open>
        <summary className="cursor-pointer text-sm font-medium text-slate-700">
          Texto extraído
          {vista.texto_truncado ? " (recortado)" : ""}
        </summary>
        <pre className="mt-2 max-h-[45vh] overflow-auto rounded-md bg-slate-50 p-3 text-xs leading-relaxed whitespace-pre-wrap text-slate-800">
          {vista.texto}
        </pre>
      </details>
    ) : null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={`Vista previa de ${nombreDoc}`}
      className="modal-seguro fixed inset-0 z-50 flex items-end justify-center bg-slate-950/50 sm:items-center sm:p-4"
    >
      <div className="flex h-full w-full flex-col bg-white p-4 shadow-xl sm:h-auto sm:max-h-[94vh] sm:max-w-4xl sm:rounded-xl sm:p-5">
        <div className="flex items-center justify-between gap-3">
          <div className="min-w-0">
            <h3 className="truncate text-base font-semibold text-slate-900">
              {nombreDoc}
            </h3>
            {categoriaDoc !== null && categoriaDoc !== "" ? (
              <p className="text-xs text-slate-500">{categoriaDoc}</p>
            ) : null}
          </div>
          <button
            type="button"
            onClick={onCerrar}
            className={`${CLASE_BOTON_SECUNDARIO} shrink-0`}
          >
            Cerrar
          </button>
        </div>

        <div className="mt-3 min-h-0 flex-1 overflow-auto">
          {cargandoVista ? (
            <p role="status" className="text-sm text-slate-600">
              Cargando vista previa…
            </p>
          ) : errorVista !== null ? (
            <div className="flex flex-col gap-3">
              <StateBanner tipo="error" mensaje={errorVista.mensaje} />
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  onClick={() => onDescargar(urlDoc)}
                  className={`${CLASE_BOTON_SECUNDARIO} self-start`}
                >
                  Descargar documento
                </button>
                <button
                  type="button"
                  onClick={() => void abrirEnNavegador()}
                  className={`${CLASE_BOTON_SECUNDARIO} self-start`}
                >
                  Abrir en el navegador
                </button>
              </div>
            </div>
          ) : vista !== null ? (
            <div className="flex flex-col gap-3">
              {urlPdf !== null && puedePdfIncrustado ? (
                <>
                  <iframe
                    src={urlPdf}
                    title={nombreDoc}
                    style={{ minHeight: "55vh" }}
                    className="h-[62vh] w-full rounded-md border border-slate-200"
                  />
                  {textoBloque}
                </>
              ) : vista.pdf_base64 != null ? (
                <>
                  {/* Android WebView no incrusta PDF: se renderiza con pdf.js
                      para que también se vea el documento, no solo el texto. */}
                  <PdfCanvas base64={vista.pdf_base64} nombre={nombreDoc} />
                  {textoBloque}
                </>
              ) : vista.imagen_data_url != null ? (
                <img
                  src={vista.imagen_data_url}
                  alt={nombreDoc}
                  className="max-h-[65vh] w-auto max-w-full rounded-md border border-slate-200 object-contain"
                />
              ) : vista.texto != null && vista.texto !== "" ? (
                textoBloque
              ) : (
                <div className="flex flex-col gap-3">
                  <p className="text-sm text-slate-600">
                    {vista.pdf_base64 != null
                      ? "En Android no se puede incrustar el PDF dentro de la app."
                      : "Este archivo no tiene vista previa legible aquí."}{" "}
                    Ábrelo en el navegador o descárgalo para verlo.
                  </p>
                  <div className="flex flex-wrap gap-2">
                    <button
                      type="button"
                      onClick={() => void abrirEnNavegador()}
                      className={CLASE_BOTON_PRIMARIO}
                    >
                      Abrir en el navegador
                    </button>
                    <button
                      type="button"
                      onClick={() => onDescargar(urlDoc)}
                      className={CLASE_BOTON_SECUNDARIO}
                    >
                      Descargar
                    </button>
                  </div>
                </div>
              )}
              {vista.texto_truncado && vista.pdf_base64 == null ? (
                <p className="text-xs text-slate-500">
                  Vista previa recortada: descarga el documento para verlo
                  completo.
                </p>
              ) : null}
            </div>
          ) : null}

          {/* Explorador del archivo comprimido (RAR/ZIP/USHAY): lista las
              entradas internas y previsualiza cada una. */}
          <div className="mt-4 rounded-lg border border-slate-200 p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h4 className="text-sm font-semibold text-slate-900">
                Contenido del archivo (RAR/ZIP/USHAY)
              </h4>
              <button
                type="button"
                disabled={explorando}
                onClick={() => void explorar()}
                className={`${CLASE_BOTON_SECUNDARIO} ${explorando ? "opacity-50" : ""}`}
              >
                {explorando ? "Leyendo…" : "Ver archivos"}
              </button>
            </div>
            {errorExplorador !== null ? (
              <p className="mt-2 text-sm text-red-800">
                {errorExplorador.mensaje}
              </p>
            ) : null}
            {entradas !== null ? (
              entradas.length === 0 ? (
                <p className="mt-2 text-sm text-slate-600">
                  El archivo no tiene entradas legibles.
                </p>
              ) : (
                <ul className="mt-2 max-h-[35vh] divide-y divide-slate-100 overflow-auto rounded-md border border-slate-200">
                  {entradas.map((e, i) => (
                    <li key={`${i}-${e.nombre}`} className="px-2 py-1">
                      <button
                        type="button"
                        onClick={() => void abrirEntrada(e.nombre)}
                        className="w-full text-left text-xs hover:underline"
                      >
                        <span className="font-medium text-slate-800">
                          {e.nombre}
                        </span>
                        <span className="ml-2 text-slate-500">
                          {formatearTamano(e.tamano)}
                        </span>
                      </button>
                      {entradaSel === e.nombre ? (
                        cargandoEntrada ? (
                          <p className="my-1 text-xs text-slate-500">
                            Cargando…
                          </p>
                        ) : entradaExtraida !== null ? (
                          <div className="my-1">
                            {entradaExtraida.pdf_base64 !== null ? (
                              <PdfCanvas
                                base64={entradaExtraida.pdf_base64}
                                nombre={e.nombre}
                              />
                            ) : entradaExtraida.imagen_data_url !== null ? (
                              <img
                                src={entradaExtraida.imagen_data_url}
                                alt={e.nombre}
                                className="max-h-[40vh] rounded-md border border-slate-200"
                              />
                            ) : entradaExtraida.texto !== null ? (
                              <pre className="max-h-[40vh] overflow-auto rounded bg-slate-50 p-2 text-xs whitespace-pre-wrap text-slate-800">
                                {entradaExtraida.texto}
                              </pre>
                            ) : (
                              <p className="text-xs text-slate-500">
                                Esta entrada no se puede previsualizar.
                              </p>
                            )}
                          </div>
                        ) : null
                      ) : null}
                    </li>
                  ))}
                </ul>
              )
            ) : null}
          </div>

          {analisis !== null ? (
            <div className="mt-4 rounded-lg border border-emerald-200 bg-white p-4 shadow-sm">
              <h4 className="text-base font-semibold text-slate-900">
                Análisis del documento
              </h4>
              <AnalisisPanel analisis={analisis} />
            </div>
          ) : null}
          {errorAnalisis !== null ? (
            <div className="mt-3">
              <StateBanner tipo="error" mensaje={errorAnalisis.mensaje} />
            </div>
          ) : null}
        </div>

        <div className="mt-4 flex flex-wrap gap-2 border-t border-slate-200 pt-3">
          <button
            type="button"
            disabled={guardando}
            onClick={() => void guardarEnDisco()}
            className={CLASE_BOTON_SECUNDARIO}
          >
            {guardando ? "Guardando…" : "Guardar como…"}
          </button>
          <button
            type="button"
            onClick={() => onDescargar(urlDoc)}
            className={CLASE_BOTON_SECUNDARIO}
          >
            Descargar
          </button>
          <button
            type="button"
            onClick={() => void abrirEnNavegador()}
            className={CLASE_BOTON_SECUNDARIO}
          >
            Abrir en el navegador
          </button>
          <button
            type="button"
            disabled={analizando || cargandoVista}
            onClick={() => void analizar()}
            className={CLASE_BOTON_PRIMARIO}
          >
            {analizando ? "Analizando…" : "Analizar documento"}
          </button>
        </div>
        {avisoGuardado !== null ? (
          <p className="mt-2 text-xs text-emerald-800">{avisoGuardado}</p>
        ) : null}
      </div>
    </div>
  );
}
