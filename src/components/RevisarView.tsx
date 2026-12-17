import { useEffect, useState } from "react";
import {
  aCommandError,
  agregarDocumentosAnalisis,
  agregarDocumentosLegales,
  analizarDocumento,
  cotejarDocumentos,
  detectarIA,
  eliminarDocumentoAnalisis,
  eliminarDocumentoLegal,
  iaRemotaPresenteIncompleta,
  leerIaRemota,
  listarDocumentosAnalisis,
  listarDocumentosLegales,
  seleccionarDocumentosAnalisis,
  seleccionarDocumentosRevision,
  verTextoDocumento,
} from "../lib/api";
import { formatearFechaHora, formatearTamano } from "../lib/format";
import { sugerirTipoDocumento } from "../lib/searchFilters";
import type {
  AnalisisIA,
  CommandError,
  DocEntrada,
  InfoIA,
  TipoDocumento,
} from "../lib/types";
import { AnalisisPanel } from "./AnalisisPanel";
import { CLASE_BOTON_PRIMARIO, CLASE_BOTON_SECUNDARIO } from "./clases";
import { StateBanner, type TipoBanner } from "./StateBanner";

const FOCO =
  "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-emerald-700";
const MENSAJE_RECARGA_FALLIDA =
  "La acción se aplicó, pero no se pudo refrescar la lista.";

interface Aviso {
  tipo: TipoBanner;
  mensaje: string;
}

/** Modelo por defecto: el primer Qwen de la lista, o el primero que haya. */
function modeloPorDefecto(modelos: string[]): string {
  const qwen = modelos.find((m) => m.toLowerCase().includes("qwen"));
  return qwen ?? modelos[0] ?? "";
}

/**
 * Vista «Documentos»: documentos del usuario (copias locales bajo
 * `app_data/analisis/`) con texto extraído en esta PC y análisis opcional
 * con un modelo Qwen local vía Ollama (loopback). Sin Ollama se muestra
 * el aviso honesto y se puede seguir leyendo el texto extraído; el
 * análisis degrada a un resumen básico extractivo (sin IA ni citas).
 * La sección «Cotejar documentos» contrasta el pliego contra el Informe
 * de Necesidad, el Estudio de Mercado, las Especificaciones Técnicas y
 * los Términos de Referencia elegidos en disco (sin persistir).
 * La base legal local es opcional: sin ella el análisis no cita normas.
 *
 * Todos los textos del usuario/modelo se renderizan como texto React,
 * nunca HTML.
 */

const TIPOS_COTEJO: TipoDocumento[] = [
  "Pliego",
  "Informe de Necesidad",
  "Estudio de Mercado",
  "Especificaciones Técnicas",
  "Términos de Referencia",
  "Otro",
];

const TIPOS_REFERENCIA_COTEJO: TipoDocumento[] = [
  "Informe de Necesidad",
  "Estudio de Mercado",
  "Especificaciones Técnicas",
  "Términos de Referencia",
];

interface EntradaCotejo {
  ruta: string;
  nombre: string;
  tipo: TipoDocumento;
}

function nombreDeRuta(ruta: string): string {
  const partes = ruta.split(/[\\/]/);
  return partes[partes.length - 1] || ruta;
}
interface RevisarViewProps {
  /** Código de proceso precargado (desde «Analizar con IA» de la ficha). */
  initialCodigoProceso?: string;
}

export function RevisarView({ initialCodigoProceso }: RevisarViewProps) {
  const [documentos, setDocumentos] = useState<DocEntrada[]>([]);
  const [legales, setLegales] = useState<DocEntrada[]>([]);
  const [cargando, setCargando] = useState(true);
  const [error, setError] = useState<CommandError | null>(null);
  const [aviso, setAviso] = useState<Aviso | null>(null);

  const [infoIA, setInfoIA] = useState<InfoIA | null>(null);
  const [cargandoIA, setCargandoIA] = useState(false);
  const [modeloSel, setModeloSel] = useState("");
  const [codigoProceso, setCodigoProceso] = useState(
    initialCodigoProceso ?? "",
  );

  const [agregandoDoc, setAgregandoDoc] = useState(false);
  const [agregandoLegal, setAgregandoLegal] = useState(false);
  const [analizandoId, setAnalizandoId] = useState<string | null>(null);
  const [analisis, setAnalisis] = useState<AnalisisIA | null>(null);
  const [analisisNombre, setAnalisisNombre] = useState("");
  const [analisisDocId, setAnalisisDocId] = useState<string | null>(null);

  const [confirmandoId, setConfirmandoId] = useState<string | null>(null);
  const [confirmandoLegalId, setConfirmandoLegalId] = useState<string | null>(
    null,
  );

  const [textoNombre, setTextoNombre] = useState<string | null>(null);
  const [textoContenido, setTextoContenido] = useState("");
  const [cargandoTexto, setCargandoTexto] = useState(false);

  // Cotejo multi-documento (rutas en disco; no se copian ni persisten).
  const [cotejoDocs, setCotejoDocs] = useState<EntradaCotejo[]>([]);
  const [agregandoCotejo, setAgregandoCotejo] = useState(false);
  const [cotejando, setCotejando] = useState(false);
  const [resultadoCotejo, setResultadoCotejo] = useState<AnalisisIA | null>(
    null,
  );
  const [errorCotejo, setErrorCotejo] = useState<CommandError | null>(null);

  async function cargarDocumentos(): Promise<void> {
    setCargando(true);
    setError(null);
    try {
      const [docs, legs] = await Promise.all([
        listarDocumentosAnalisis(),
        listarDocumentosLegales(),
      ]);
      setDocumentos(docs);
      setLegales(legs);
    } catch (e) {
      setError(
        aCommandError(
          e,
          "No se pudieron cargar tus documentos. Inténtalo de nuevo.",
        ),
      );
    } finally {
      setCargando(false);
    }
  }

  async function cargarIA(): Promise<void> {
    setCargandoIA(true);
    try {
      const info = await detectarIA();
      setInfoIA(info);
      if (info.disponible) {
        setModeloSel((prev) =>
          prev !== "" && info.modelos.includes(prev)
            ? prev
            : modeloPorDefecto(info.modelos),
        );
      } else {
        setModeloSel("");
      }
    } catch (e) {
      setError(
        aCommandError(
          e,
          "No se pudo detectar la IA local. Puedes seguir leyendo el texto de tus documentos.",
        ),
      );
    } finally {
      setCargandoIA(false);
    }
  }

  useEffect(() => {
    void cargarDocumentos();
    void cargarIA();
    // Solo al montar: las demás cargas son acciones explícitas.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /** Recarga tras una mutación ya aplicada; si falla, avisa sin culparla. */
  async function recargarTrasMutacion(
    recargar: () => Promise<DocEntrada[]>,
    aplicar: (valor: DocEntrada[]) => void,
  ): Promise<boolean> {
    try {
      aplicar(await recargar());
      return true;
    } catch {
      setAviso({ tipo: "aviso", mensaje: MENSAJE_RECARGA_FALLIDA });
      return false;
    }
  }

  async function agregar(esLegal: boolean): Promise<void> {
    if (esLegal ? agregandoLegal : agregandoDoc) return;
    let rutas: string[];
    try {
      rutas = await seleccionarDocumentosAnalisis();
    } catch (e) {
      setError(
        aCommandError(e, "No se pudo abrir el selector de archivos."),
      );
      return;
    }
    if (rutas.length === 0) return; // Cancelado en el selector: silencio.
    if (esLegal) {
      setAgregandoLegal(true);
    } else {
      setAgregandoDoc(true);
    }
    setError(null);
    setAviso(null);
    try {
      const agregados = esLegal
        ? await agregarDocumentosLegales(rutas)
        : await agregarDocumentosAnalisis(rutas);
      const ok = esLegal
        ? await recargarTrasMutacion(listarDocumentosLegales, setLegales)
        : await recargarTrasMutacion(listarDocumentosAnalisis, setDocumentos);
      if (ok) {
        setAviso({
          tipo: "exito",
          mensaje:
            agregados.length === 1
              ? "1 documento agregado."
              : `${agregados.length} documentos agregados.`,
        });
      }
    } catch (e) {
      setError(
        aCommandError(
          e,
          esLegal
            ? "No se pudieron agregar los documentos normativos. Inténtalo de nuevo."
            : "No se pudieron agregar los documentos. Inténtalo de nuevo.",
        ),
      );
    } finally {
      if (esLegal) {
        setAgregandoLegal(false);
      } else {
        setAgregandoDoc(false);
      }
    }
  }

  async function analizar(doc: DocEntrada): Promise<void> {
    if (analizandoId !== null) return;
    setAnalizandoId(doc.id);
    setError(null);
    setAviso(null);
    try {
      const resultado = await analizarDocumento(
        doc.id,
        modeloSel === "" ? undefined : modeloSel,
        codigoProceso.trim() || undefined,
        leerIaRemota(),
      );
      setAnalisis(resultado);
      setAnalisisNombre(doc.nombre_original);
      setAnalisisDocId(doc.id);
      await recargarTrasMutacion(listarDocumentosAnalisis, setDocumentos);
    } catch (e) {
      setError(
        aCommandError(e, "No se pudo analizar el documento. Inténtalo de nuevo."),
      );
    } finally {
      setAnalizandoId(null);
    }
  }

  async function verTexto(doc: DocEntrada): Promise<void> {
    setTextoNombre(doc.nombre_original);
    setTextoContenido("");
    setCargandoTexto(true);
    setError(null);
    try {
      setTextoContenido(await verTextoDocumento(doc.id));
    } catch (e) {
      setError(
        aCommandError(e, "No se pudo cargar el texto del documento."),
      );
    } finally {
      setCargandoTexto(false);
    }
  }

  async function agregarCotejo(): Promise<void> {
    if (agregandoCotejo) return;
    let rutas: string[];
    try {
      rutas = await seleccionarDocumentosRevision();
    } catch (e) {
      setErrorCotejo(
        aCommandError(e, "No se pudo abrir el selector de archivos."),
      );
      return;
    }
    if (rutas.length === 0) return; // Cancelado en el selector: silencio.
    setAgregandoCotejo(true);
    setErrorCotejo(null);
    try {
      setCotejoDocs((prev) => {
        const vistas = new Set(prev.map((d) => d.ruta));
        const nuevos = rutas
          .filter((ruta) => !vistas.has(ruta))
          .map((ruta) => {
            const nombre = nombreDeRuta(ruta);
            return { ruta, nombre, tipo: sugerirTipoDocumento(nombre) };
          });
        return [...prev, ...nuevos];
      });
      setResultadoCotejo(null);
    } finally {
      setAgregandoCotejo(false);
    }
  }

  function cambiarTipoCotejo(ruta: string, tipo: TipoDocumento): void {
    setCotejoDocs((prev) =>
      prev.map((d) => (d.ruta === ruta ? { ...d, tipo } : d)),
    );
    setResultadoCotejo(null);
  }

  function quitarCotejo(ruta: string): void {
    setCotejoDocs((prev) => prev.filter((d) => d.ruta !== ruta));
    setResultadoCotejo(null);
  }

  async function cotejar(): Promise<void> {
    if (cotejando || !cotejoHabilitado) return;
    setCotejando(true);
    setErrorCotejo(null);
    try {
      const resultado = await cotejarDocumentos(
        cotejoDocs.map((d) => ({ ruta: d.ruta, tipo: d.tipo })),
        modeloSel === "" ? undefined : modeloSel,
        leerIaRemota(),
      );
      setResultadoCotejo(resultado);
    } catch (e) {
      setErrorCotejo(
        aCommandError(e, "No se pudo cotejar los documentos. Inténtalo de nuevo."),
      );
    } finally {
      setCotejando(false);
    }
  }

  async function eliminarDoc(doc: DocEntrada): Promise<void> {
    setError(null);
    setAviso(null);
    try {
      await eliminarDocumentoAnalisis(doc.id);
      setConfirmandoId(null);
      if (analisisDocId === doc.id) {
        setAnalisis(null);
        setAnalisisNombre("");
        setAnalisisDocId(null);
      }
      await recargarTrasMutacion(listarDocumentosAnalisis, setDocumentos);
    } catch (e) {
      setError(
        aCommandError(e, "No se pudo eliminar el documento. Inténtalo de nuevo."),
      );
    }
  }

  async function eliminarLegal(doc: DocEntrada): Promise<void> {
    setError(null);
    setAviso(null);
    try {
      await eliminarDocumentoLegal(doc.id);
      setConfirmandoLegalId(null);
      await recargarTrasMutacion(listarDocumentosLegales, setLegales);
    } catch (e) {
      setError(
        aCommandError(
          e,
          "No se pudo eliminar el documento normativo. Inténtalo de nuevo.",
        ),
      );
    }
  }

  const modeloMostrado =
    infoIA !== null && infoIA.modelos.includes(modeloSel)
      ? modeloSel
      : modeloPorDefecto(infoIA?.modelos ?? []);
  const iaRemotaActual = leerIaRemota();

  const hayPliegoCotejo = cotejoDocs.some((d) => d.tipo === "Pliego");
  const hayReferenciaCotejo = cotejoDocs.some((d) =>
    TIPOS_REFERENCIA_COTEJO.includes(d.tipo),
  );
  const cotejoHabilitado =
    cotejoDocs.length >= 2 && hayPliegoCotejo && hayReferenciaCotejo;
  const motivoCotejo =
    cotejoDocs.length === 0
      ? "Agrega al menos el pliego y un documento de referencia para cotejarlos."
      : !hayPliegoCotejo
        ? "Falta marcar al menos un documento como Pliego."
        : !hayReferenciaCotejo
          ? "Falta al menos un documento de referencia (Informe de Necesidad, Estudio de Mercado, Especificaciones Técnicas o Términos de Referencia)."
          : null;

  return (
    <section className="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <div className="px-6 pt-5">
        <h2 className="text-xl font-semibold text-slate-900">Documentos</h2>
        <p className="mt-1 text-sm text-slate-600">
          Revisa documentos del proceso localmente con IA (Qwen en tu PC vía
          Ollama) y coteja el pliego contra el Informe de Necesidad, el
          Estudio de Mercado, las Especificaciones Técnicas y los Términos
          de Referencia. Nada sale de tu equipo.
        </p>
      </div>

      <div className="flex flex-col gap-3 px-6 pt-4">
        {error !== null ? (
          <StateBanner
            tipo="error"
            mensaje={error.mensaje}
            accionLabel="Reintentar"
            onAccion={() => void cargarDocumentos()}
            accionDeshabilitada={cargando}
          />
        ) : null}
        {aviso !== null ? (
          <StateBanner tipo={aviso.tipo} mensaje={aviso.mensaje} />
        ) : null}
        {cargando ? (
          <p role="status" className="text-sm text-slate-600">
            Cargando…
          </p>
        ) : null}
      </div>

      {/* Estado de la IA local */}
      <div className="px-6 pt-4">
        <div className="rounded-lg border border-slate-200 bg-slate-50 p-4">
          <h3 className="text-base font-semibold text-slate-900">
            IA local (Ollama)
          </h3>
          {cargandoIA ? (
            <p role="status" className="mt-2 text-sm text-slate-600">
              Detectando IA local…
            </p>
          ) : infoIA !== null && infoIA.disponible ? (
            <div className="mt-2 flex flex-col gap-3">
              <StateBanner
                tipo="exito"
                mensaje={`Modelo local detectado: ${modeloMostrado}. ${infoIA.detalle}.`}
              />
              {infoIA.modelos.length > 0 ? (
                <div className="flex flex-wrap items-end gap-2">
                  <div>
                    <label
                      htmlFor="modelo-ia"
                      className="block text-xs font-medium text-slate-600"
                    >
                      Modelo para el análisis
                    </label>
                    <select
                      id="modelo-ia"
                      value={modeloMostrado}
                      onChange={(e) => setModeloSel(e.currentTarget.value)}
                      className="mt-1 rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900"
                    >
                      {infoIA.modelos.map((m) => (
                        <option key={m} value={m}>
                          {m}
                        </option>
                      ))}
                    </select>
                  </div>
                  <button
                    type="button"
                    disabled={cargandoIA}
                    onClick={() => void cargarIA()}
                    className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
                  >
                    Volver a detectar
                  </button>
                </div>
              ) : null}
            </div>
          ) : infoIA !== null ? (
            <div className="mt-2">
              <StateBanner
                tipo="aviso"
                mensaje="No se detectó Ollama en esta PC (127.0.0.1:11434). Instala Ollama (ollama.com) y descarga un modelo Qwen, p. ej. `ollama pull qwen3:4b`. Mientras tanto puedes ver y extraer el texto de tus documentos."
                accionLabel="Volver a detectar"
                onAccion={() => void cargarIA()}
                accionDeshabilitada={cargandoIA}
              />
            </div>
          ) : (
            <div className="mt-2">
              <button
                type="button"
                disabled={cargandoIA}
                onClick={() => void cargarIA()}
                className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
              >
                Detectar IA local
              </button>
            </div>
          )}

          <div className="mt-4 border-t border-slate-200 pt-3">
            <label
              htmlFor="codigo-proceso-analisis"
              className="block text-xs font-medium text-slate-600"
            >
              Código del proceso (opcional)
            </label>
            <input
              id="codigo-proceso-analisis"
              type="text"
              placeholder="Ej.: SIE-GADCM-2025-005-21126"
              value={codigoProceso}
              disabled={analizandoId !== null}
              onChange={(e) => setCodigoProceso(e.currentTarget.value)}
              className="mt-1 w-full max-w-md rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 disabled:cursor-not-allowed disabled:bg-slate-100"
            />
            <p className="mt-1 text-xs text-slate-500">
              Si lo indicas, el análisis contrastará el documento con la
              entidad, montos e ítems oficiales de ese proceso.
            </p>
            {iaRemotaActual !== null ? (
              <p className="mt-1 text-xs text-slate-500">
                Se usará tu API remota ({iaRemotaActual.modelo}); el campo
                de modelo local se ignora.
              </p>
            ) : iaRemotaPresenteIncompleta() ? (
              <p className="mt-1 text-xs text-slate-500">
                Configuración de API incompleta: revisa URL, clave y modelo
                en Ajustes.
              </p>
            ) : null}
          </div>
        </div>
      </div>

      {/* Mis documentos */}
      <div className="px-6 pt-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h3 className="text-base font-semibold text-slate-900">
            Mis documentos
          </h3>
          <button
            type="button"
            disabled={agregandoDoc || cargando}
            onClick={() => void agregar(false)}
            className={`${CLASE_BOTON_PRIMARIO} ${FOCO}`}
          >
            {agregandoDoc ? "Agregando…" : "Agregar documentos"}
          </button>
        </div>

        {analizandoId !== null ? (
          <p role="status" className="mt-2 text-sm text-slate-600">
            Analizando con la IA local… puede tardar unos minutos en
            documentos largos.
          </p>
        ) : null}

        {cargando ? null : documentos.length === 0 ? (
          <div className="mt-3">
            <StateBanner
              tipo="info"
              mensaje="Todavía no hay documentos. Agrega el pliego o los TDR (PDF, DOCX, XLSX o TXT) descargados del proceso para extraer su texto y analizarlo."
            />
          </div>
        ) : (
          <ul className="mt-3 divide-y divide-slate-100 overflow-hidden rounded-lg border border-slate-200">
            {documentos.map((doc) => (
              <li
                key={doc.id}
                className="flex flex-wrap items-center gap-3 px-4 py-3"
              >
                <div className="min-w-0 flex-1">
                  <span
                    title={doc.nombre_original}
                    className="block truncate text-sm font-medium text-slate-800"
                  >
                    {doc.nombre_original}
                  </span>
                  <span className="mt-0.5 block text-xs text-slate-500">
                    {formatearTamano(doc.tamano)} ·{" "}
                    {formatearFechaHora(doc.agregado_en)}
                    {doc.texto_chars > 0 ? (
                      <> · {doc.texto_chars} caracteres de texto</>
                    ) : (
                      <>
                        {" "}
                        ·{" "}
                        <span className="font-medium text-amber-700">
                          Sin texto extraíble
                        </span>
                      </>
                    )}
                    {doc.tiene_analisis ? (
                      <>
                        {" "}
                        ·{" "}
                        <span className="rounded bg-emerald-100 px-1.5 py-0.5 font-medium text-emerald-900">
                          Con análisis
                        </span>
                      </>
                    ) : null}
                  </span>
                </div>
                <button
                  type="button"
                  disabled={analizandoId === doc.id || cargando}
                  onClick={() => void analizar(doc)}
                  className={`${CLASE_BOTON_PRIMARIO} ${FOCO}`}
                >
                  {analizandoId === doc.id ? "Analizando…" : "Analizar con IA"}
                </button>
                <button
                  type="button"
                  disabled={cargandoTexto}
                  onClick={() => void verTexto(doc)}
                  className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
                >
                  Ver texto
                </button>
                {confirmandoId === doc.id ? (
                  <>
                    <span className="text-xs text-slate-600">
                      ¿Eliminar el documento?
                    </span>
                    <button
                      type="button"
                      onClick={() => void eliminarDoc(doc)}
                      className={`text-xs font-semibold text-red-700 hover:underline ${FOCO}`}
                    >
                      Sí
                    </button>
                    <button
                      type="button"
                      onClick={() => setConfirmandoId(null)}
                      className={`text-xs font-medium text-slate-600 hover:underline ${FOCO}`}
                    >
                      No
                    </button>
                  </>
                ) : (
                  <button
                    type="button"
                    onClick={() => setConfirmandoId(doc.id)}
                    className={`text-xs font-medium text-red-700 hover:underline ${FOCO}`}
                  >
                    Eliminar
                  </button>
                )}
              </li>
            ))}
          </ul>
        )}
      </div>

      {/* Resultado del análisis */}
      {analisis !== null ? (
        <div className="px-6 pt-5">
          <div className="rounded-lg border border-emerald-200 bg-white p-4 shadow-sm">
            <h3 className="text-base font-semibold text-slate-900">
              Análisis: {analisisNombre}
            </h3>
            <AnalisisPanel analisis={analisis} />
          </div>
        </div>
      ) : null}

      {/* Cotejo multi-documento */}
      <div className="px-6 pt-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h3 className="text-base font-semibold text-slate-900">
            Cotejar documentos
          </h3>
          <button
            type="button"
            disabled={agregandoCotejo || cargando}
            onClick={() => void agregarCotejo()}
            className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
          >
            {agregandoCotejo ? "Agregando…" : "Agregar documentos"}
          </button>
        </div>
        <p className="mt-1 text-sm text-slate-600">
          Elige el pliego y los documentos de referencia desde tu disco para
          contrastarlos (presupuesto, plazos, objeto, especificaciones y
          requisitos). Los archivos no se copian ni se modifican.
        </p>

        {errorCotejo !== null ? (
          <div className="mt-3">
            <StateBanner tipo="error" mensaje={errorCotejo.mensaje} />
          </div>
        ) : null}

        {cotejoDocs.length > 0 ? (
          <ul className="mt-3 divide-y divide-slate-100 overflow-hidden rounded-lg border border-slate-200">
            {cotejoDocs.map((doc) => (
              <li
                key={doc.ruta}
                className="flex flex-wrap items-center gap-3 px-4 py-3"
              >
                <span
                  title={doc.nombre}
                  className="min-w-0 flex-1 truncate text-sm font-medium text-slate-800"
                >
                  {doc.nombre}
                </span>
                <label className="sr-only" htmlFor={`tipo-cotejo-${doc.ruta}`}>
                  Tipo de {doc.nombre}
                </label>
                <select
                  id={`tipo-cotejo-${doc.ruta}`}
                  value={doc.tipo}
                  disabled={cotejando}
                  onChange={(e) =>
                    cambiarTipoCotejo(
                      doc.ruta,
                      e.currentTarget.value as TipoDocumento,
                    )
                  }
                  className="rounded-md border border-slate-300 px-2 py-1.5 text-sm text-slate-900 disabled:cursor-not-allowed disabled:bg-slate-100"
                >
                  {TIPOS_COTEJO.map((t) => (
                    <option key={t} value={t}>
                      {t}
                    </option>
                  ))}
                </select>
                <button
                  type="button"
                  disabled={cotejando}
                  aria-label={`Quitar ${doc.nombre} de la lista`}
                  onClick={() => quitarCotejo(doc.ruta)}
                  className={`text-xs font-medium text-red-700 hover:underline disabled:cursor-not-allowed disabled:opacity-50 ${FOCO}`}
                >
                  Quitar
                </button>
              </li>
            ))}
          </ul>
        ) : null}

        <div className="mt-3 flex flex-wrap items-center gap-3">
          <button
            type="button"
            disabled={!cotejoHabilitado || cotejando}
            onClick={() => void cotejar()}
            className={`${CLASE_BOTON_PRIMARIO} ${FOCO}`}
          >
            {cotejando ? "Cotejando…" : "Cotejar documentos"}
          </button>
          {motivoCotejo !== null ? (
            <span className="text-xs text-slate-500">{motivoCotejo}</span>
          ) : null}
        </div>

        {cotejando ? (
          <p role="status" className="mt-2 text-sm text-slate-600">
            Cotejando documentos… puede tardar unos minutos en documentos
            largos.
          </p>
        ) : null}

        {resultadoCotejo !== null ? (
          <div className="mt-4 rounded-lg border border-emerald-200 bg-white p-4 shadow-sm">
            <h3 className="text-base font-semibold text-slate-900">
              Cotejo de documentos
            </h3>
            <AnalisisPanel analisis={resultadoCotejo} />
          </div>
        ) : null}
      </div>

      {/* Base legal opcional */}
      <div className="px-6 py-5">
        <div className="rounded-lg border border-slate-200 bg-slate-50 p-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h3 className="text-base font-semibold text-slate-900">
              Base legal (opcional)
            </h3>
            <button
              type="button"
              disabled={agregandoLegal || cargando}
              onClick={() => void agregar(true)}
              className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
            >
              {agregandoLegal ? "Agregando…" : "Agregar documentos normativos"}
            </button>
          </div>
          <p className="mt-1 text-sm text-slate-600">
            Documentos normativos para citar en el análisis (ley, reglamento,
            pronunciamientos SERCOP en PDF/DOCX/XLSX/TXT).
          </p>

          {cargando ? null : legales.length === 0 ? (
            <p className="mt-3 text-sm text-slate-500">
              Sin base legal cargada: el análisis funcionará sin citas
              legales. Agrega aquí la normativa que quieras citar.
            </p>
          ) : (
            <>
              <p className="mt-3 text-xs text-slate-500">
                {legales.length}{" "}
                {legales.length === 1
                  ? "documento normativo cargado"
                  : "documentos normativos cargados"}
                .
              </p>
              <ul className="mt-2 divide-y divide-slate-200 overflow-hidden rounded-lg border border-slate-200 bg-white">
                {legales.map((doc) => (
                  <li
                    key={doc.id}
                    className="flex flex-wrap items-center gap-3 px-4 py-2.5"
                  >
                    <span
                      title={doc.nombre_original}
                      className="min-w-0 flex-1 truncate text-sm text-slate-800"
                    >
                      {doc.nombre_original}
                    </span>
                    <span className="text-xs whitespace-nowrap text-slate-500">
                      {formatearTamano(doc.tamano)}
                    </span>
                    {confirmandoLegalId === doc.id ? (
                      <>
                        <span className="text-xs text-slate-600">
                          ¿Eliminar?
                        </span>
                        <button
                          type="button"
                          onClick={() => void eliminarLegal(doc)}
                          className={`text-xs font-semibold text-red-700 hover:underline ${FOCO}`}
                        >
                          Sí
                        </button>
                        <button
                          type="button"
                          onClick={() => setConfirmandoLegalId(null)}
                          className={`text-xs font-medium text-slate-600 hover:underline ${FOCO}`}
                        >
                          No
                        </button>
                      </>
                    ) : (
                      <button
                        type="button"
                        onClick={() => setConfirmandoLegalId(doc.id)}
                        className={`text-xs font-medium text-red-700 hover:underline ${FOCO}`}
                      >
                        Eliminar
                      </button>
                    )}
                  </li>
                ))}
              </ul>
            </>
          )}

          <p className="mt-3 text-xs text-slate-500">
            Los respaldos ZIP de la app no incluyen estos documentos ni tus
            análisis; están solo en esta PC.
          </p>
        </div>
      </div>

      {/* Modal: texto extraído */}
      {textoNombre !== null ? (
        <div
          role="dialog"
          aria-modal="true"
          aria-label={`Texto de ${textoNombre}`}
          className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/50 p-4"
        >
          <div className="flex max-h-[90vh] w-full max-w-3xl flex-col rounded-xl bg-white p-5 shadow-xl">
            <div className="flex items-center justify-between gap-3">
              <h3 className="min-w-0 truncate text-lg font-semibold text-slate-900">
                {textoNombre}
              </h3>
              <button
                type="button"
                onClick={() => setTextoNombre(null)}
                className={`${CLASE_BOTON_SECUNDARIO} shrink-0 ${FOCO}`}
              >
                Cerrar
              </button>
            </div>
            {cargandoTexto ? (
              <p role="status" className="mt-3 text-sm text-slate-600">
                Cargando texto…
              </p>
            ) : (
              <pre className="mt-3 min-h-0 flex-1 overflow-auto rounded-md bg-slate-50 p-3 text-xs leading-relaxed whitespace-pre-wrap text-slate-800">
                {textoContenido === "" ? "(sin texto)" : textoContenido}
              </pre>
            )}
          </div>
        </div>
      ) : null}
    </section>
  );
}
