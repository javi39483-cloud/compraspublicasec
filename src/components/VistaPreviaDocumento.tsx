import { useEffect, useRef, useState } from "react";
import {
  aCommandError,
  abrirEnlace,
  analizarDocumentoRemoto,
  leerIaRemota,
  previsualizarDocumento,
} from "../lib/api";
import type { AnalisisIA, CommandError, VistaPrevia } from "../lib/types";
import { AnalisisPanel } from "./AnalisisPanel";
import { CLASE_BOTON_PRIMARIO, CLASE_BOTON_SECUNDARIO } from "./clases";
import { StateBanner } from "./StateBanner";

export interface DocumentoPrevisualizable {
  nombre: string;
  categoria?: string | null;
  url: string;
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

  const abierto = doc !== null;
  const nombreDoc = doc?.nombre ?? "";
  const urlDoc = doc?.url ?? "";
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

  // El texto va SIEMPRE abierto cuando existe: en visores sin PDF
  // incrustable (WebView2/Android) el contenido sigue disponible.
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
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/50 p-2 sm:p-4"
    >
      <div className="flex max-h-[94vh] w-full max-w-4xl flex-col rounded-xl bg-white p-4 shadow-xl sm:p-5">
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
              {urlPdf !== null ? (
                <>
                  <iframe
                    src={urlPdf}
                    title={nombreDoc}
                    style={{ minHeight: "55vh" }}
                    className="h-[62vh] w-full rounded-md border border-slate-200"
                  />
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
                <p className="text-sm text-slate-600">
                  Este archivo no tiene vista previa legible aquí.
                  Descárgalo para verlo.
                </p>
              )}
              {vista.texto_truncado && vista.pdf_base64 == null ? (
                <p className="text-xs text-slate-500">
                  Vista previa recortada: descarga el documento para verlo
                  completo.
                </p>
              ) : null}
            </div>
          ) : null}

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
      </div>
    </div>
  );
}
