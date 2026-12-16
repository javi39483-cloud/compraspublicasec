import { useEffect, useRef, useState } from "react";
import {
  aCommandError,
  abrirEnlace,
  createCard,
  documentosProceso,
  getProcess,
  SOCE_INGRESO,
  urlProcesoEnPortal,
  urlSercopInfo,
  urlSercopPreguntas,
  urlSercopTab,
} from "../lib/api";
import {
  codigoProcesoVisible,
  etiquetaCategoria,
  etiquetaEstadoContrato,
  etiquetaMetodo,
  etiquetaRol,
  etiquetaTipoProceso,
  formatearFecha,
  formatearFechaHora,
  formatearFechaHoraCorta,
  formatearUSD,
} from "../lib/format";
import type {
  CommandError,
  DocumentoSorce,
  ProcesoResumen,
  RecordOutcome,
} from "../lib/types";
import { CLASE_BOTON_SECUNDARIO } from "./clases";
import { StateBanner } from "./StateBanner";

interface ContractDetailProps {
  proceso: ProcesoResumen;
  onCerrar: () => void;
  /** Si se provee, muestra «Analizar con IA» y navega a Revisar con el código. */
  onAnalizarProceso?: (ocid: string) => void;
}

interface Campo {
  etiqueta: string;
  valor: string;
}

const CLASE_TITULO_SECCION =
  "text-sm font-semibold tracking-wide text-slate-800 uppercase";
const CLASE_ETIQUETA_CAMPO =
  "text-xs font-medium tracking-wide text-slate-500 uppercase";
const CLASE_VALOR_CAMPO = "mt-0.5 text-sm break-words text-slate-900";
const CLASE_TH =
  "border-b border-slate-200 py-1.5 pr-2 text-left text-xs text-slate-500 font-medium";

/** Insignia de extensión del archivo SOCE (mayúsculas); «Archivo» si no trae. */
function insigniaExtension(nombre: string): string {
  const match = /\.([^./\s]+)$/.exec(nombre.trim());
  const ext = match?.[1] ?? "";
  return ext !== "" && ext.length <= 8 ? ext.toUpperCase() : "Archivo";
}

/** «Provincia · Cantón» uniendo solo las partes presentes; "" si ninguna. */
function ubicacion(
  provincia: string | null | undefined,
  canton: string | null | undefined,
): string {
  return [provincia, canton]
    .filter((v) => v != null && v.trim() !== "")
    .join(" · ");
}

/**
 * Ficha completa de un proceso: página a ancho completo que reemplaza a
 * la lista (datos del proceso, cronograma, ítems, adjudicación,
 * participantes, contratos y documentos). La carga/guarda/portal sigue
 * el mismo contrato que el panel anterior.
 */
export function ContractDetail({
  proceso,
  onCerrar,
  onAnalizarProceso,
}: ContractDetailProps) {
  const [outcome, setOutcome] = useState<RecordOutcome | null>(null);
  const [cargando, setCargando] = useState(true);
  const [error, setError] = useState<CommandError | null>(null);
  const [intento, setIntento] = useState(0);
  const [guardando, setGuardando] = useState(false);
  // OCIDs ya guardados en esta sesión de panel: persiste al cambiar de
  // proceso (el efecto por-ocid NO lo resetea) para no duplicar tarjetas.
  const [guardados, setGuardados] = useState<ReadonlySet<string>>(
    () => new Set<string>(),
  );
  const [feedback, setFeedback] = useState<string | null>(null);
  const [errorGuardar, setErrorGuardar] = useState<CommandError | null>(null);
  const [errorEnlace, setErrorEnlace] = useState<string | null>(null);
  // Documentos anexos públicos del SOCE (null = aún no cargados para este
  // proceso); se piden cuando el detalle ya está disponible.
  const [docsSorce, setDocsSorce] = useState<DocumentoSorce[] | null>(null);
  const [cargandoDocsSorce, setCargandoDocsSorce] = useState(false);
  const [errorDocsSorce, setErrorDocsSorce] = useState<string | null>(null);
  const [abriendoPortal, setAbriendoPortal] = useState(false);
  const [abriendoDocUrl, setAbriendoDocUrl] = useState<string | null>(null);
  // Espejo del ocid visible, sincronizado en efecto: una continuación
  // asíncrona de un guardado solo muestra feedback si sigue en ese ocid.
  const ocidActualRef = useRef(proceso.ocid);
  useEffect(() => {
    ocidActualRef.current = proceso.ocid;
  }, [proceso.ocid]);

  // Carga el detalle del proceso seleccionado; ignora respuestas rezagadas
  // si el usuario cambia de selección antes de que llegue el dato.
  useEffect(() => {
    let cancelado = false;
    setCargando(true);
    setError(null);
    setOutcome(null);
    setFeedback(null);
    setErrorGuardar(null);
    setErrorEnlace(null);
    setDocsSorce(null);
    setCargandoDocsSorce(false);
    setErrorDocsSorce(null);
    setAbriendoDocUrl(null);
    getProcess(proceso.ocid)
      .then((out) => {
        if (cancelado) return;
        setOutcome(out);
        setCargando(false);
      })
      .catch((e: unknown) => {
        if (cancelado) return;
        setError(
          aCommandError(
            e,
            "No se pudo completar la operación. Inténtalo de nuevo.",
          ),
        );
        setCargando(false);
      });
    return () => {
      cancelado = true;
    };
  }, [proceso.ocid, intento]);

  const detalle = outcome?.detalle ?? null;
  const codigoProceso = detalle?.codigo_proceso ?? null;
  const yaGuardado = guardados.has(proceso.ocid);

  // Documentos anexos públicos del SOCE: se piden con el código del
  // detalle ya cargado (o el visible del OCID mientras tanto) y se
  // ignoran respuestas rezagadas si cambia el proceso/selección.
  useEffect(() => {
    if (detalle === null) return;
    const codigo = detalle.codigo_proceso ?? codigoProcesoVisible(proceso.ocid);
    let cancelado = false;
    setDocsSorce(null);
    setErrorDocsSorce(null);
    setCargandoDocsSorce(true);
    documentosProceso(codigo)
      .then((docs) => {
        if (cancelado) return;
        setDocsSorce(docs);
        setCargandoDocsSorce(false);
      })
      .catch(() => {
        if (cancelado) return;
        setDocsSorce(null);
        setErrorDocsSorce(
          "No se pudieron listar los documentos del SOCE ahora (puede requerir sesión). Ábrelos con el botón inferior.",
        );
        setCargandoDocsSorce(false);
      });
    return () => {
      cancelado = true;
    };
  }, [detalle, proceso.ocid]);

  async function guardarEnPipeline(): Promise<void> {
    if (detalle === null) return;
    const ocidObjetivo = proceso.ocid;
    setGuardando(true);
    setFeedback(null);
    setErrorGuardar(null);
    try {
      await createCard({
        ocid: detalle.ocid,
        titulo:
          detalle.titulo ?? proceso.titulo ?? codigoProcesoVisible(detalle.ocid),
        montoUsd: detalle.monto_usd ?? proceso.monto_usd,
        columna: "interesado",
        notas: "",
        responsable: "",
      });
      // El guardado siempre se atribuye al ocid capturado, aunque el
      // usuario ya haya cambiado de proceso; el feedback visible solo
      // aparece si sigue viendo ese mismo proceso.
      setGuardados((prev) => new Set(prev).add(ocidObjetivo));
      if (ocidActualRef.current === ocidObjetivo) {
        setFeedback("Guardado en tu pipeline (columna Interesado).");
      }
    } catch (e) {
      if (ocidActualRef.current === ocidObjetivo) {
        setErrorGuardar(
          aCommandError(
            e,
            "No se pudo completar la operación. Inténtalo de nuevo.",
          ),
        );
      }
    } finally {
      setGuardando(false);
    }
  }

  async function abrirPortal(): Promise<void> {
    if (abriendoPortal) return;
    setAbriendoPortal(true);
    try {
      await abrirEnlace(urlProcesoEnPortal(detalle?.ocid ?? proceso.ocid));
      setErrorEnlace(null);
    } catch {
      setErrorEnlace(
        "No se pudo abrir el enlace. Abre el portal desde tu navegador.",
      );
    } finally {
      setAbriendoPortal(false);
    }
  }

  // Enlaces directos al SOCE (www.compraspublicas.gob.ec): comparten el
  // mismo guarda en vuelo (`abriendoPortal`) y el banner `errorEnlace`
  // del botón del portal de datos abiertos.
  async function abrirEnlaceSercop(url: string): Promise<void> {
    if (abriendoPortal) return;
    setAbriendoPortal(true);
    try {
      await abrirEnlace(url);
      setErrorEnlace(null);
    } catch {
      setErrorEnlace(
        "No se pudo abrir el enlace en SERCOP. Ábrelo desde tu navegador.",
      );
    } finally {
      setAbriendoPortal(false);
    }
  }

  async function abrirDocumento(url: string): Promise<void> {
    if (abriendoDocUrl !== null) return;
    setAbriendoDocUrl(url);
    try {
      await abrirEnlace(url);
      setErrorEnlace(null);
    } catch {
      setErrorEnlace(
        "No se pudo abrir el enlace. Abre el documento desde tu navegador.",
      );
    } finally {
      setAbriendoDocUrl(null);
    }
  }

  // Código corto para las URLs públicas del SOCE (detalle o el visible
  // derivado del OCID mientras el detalle aún no llega).
  const codigoSercop =
    detalle?.codigo_proceso ?? codigoProcesoVisible(proceso.ocid);
  const montoPrincipal =
    detalle?.monto_adjudicado ?? detalle?.monto_usd ?? proceso.monto_usd;
  const estadoCrudo =
    detalle?.estado != null && detalle.estado.trim() !== ""
      ? detalle.estado.trim()
      : proceso.estado != null && proceso.estado.trim() !== ""
        ? proceso.estado.trim()
        : null;
  const ubicacionEntidad = ubicacion(
    detalle?.provincia_entidad,
    detalle?.canton_entidad,
  );

  const camposDatos: Campo[] = [
    {
      etiqueta: "Código del proceso",
      valor: codigoProceso ?? codigoProcesoVisible(proceso.ocid),
    },
    {
      etiqueta: "Entidad",
      valor: detalle?.entidad ?? proceso.entidad ?? "—",
    },
    ...(detalle?.entidad_ruc != null && detalle.entidad_ruc !== ""
      ? [{ etiqueta: "RUC de la entidad", valor: detalle.entidad_ruc }]
      : []),
    ...(detalle?.direccion_entidad != null && detalle.direccion_entidad !== ""
      ? [{ etiqueta: "Dirección", valor: detalle.direccion_entidad }]
      : []),
    ...(ubicacionEntidad !== ""
      ? [{ etiqueta: "Provincia · Cantón", valor: ubicacionEntidad }]
      : []),
    {
      etiqueta: "Tipo de proceso",
      valor: etiquetaTipoProceso({
        tipo_proceso: detalle?.tipo_proceso ?? proceso.tipo_proceso,
        metodo: detalle?.metodo ?? proceso.metodo,
      }),
    },
    {
      etiqueta: "Método",
      valor: etiquetaMetodo(detalle?.metodo ?? proceso.metodo),
    },
    ...(detalle?.categoria_principal != null &&
    detalle.categoria_principal !== ""
      ? [
          {
            etiqueta: "Categoría",
            valor: etiquetaCategoria(detalle.categoria_principal),
          },
        ]
      : []),
    ...(estadoCrudo !== null ? [{ etiqueta: "Estado", valor: estadoCrudo }] : []),
    ...(detalle?.presupuesto_referencial != null
      ? [
          {
            etiqueta: "Presupuesto referencial",
            valor: formatearUSD(detalle.presupuesto_referencial),
          },
        ]
      : []),
    ...(detalle?.monto_adjudicado != null
      ? [
          {
            etiqueta: "Monto adjudicado",
            valor: formatearUSD(detalle.monto_adjudicado),
          },
        ]
      : []),
    ...(detalle?.proveedor_adjudicado != null &&
    detalle.proveedor_adjudicado !== ""
      ? [
          {
            etiqueta: "Proveedor adjudicado",
            valor: detalle.proveedor_adjudicado,
          },
        ]
      : []),
    ...(detalle?.proveedor_ruc != null && detalle.proveedor_ruc !== ""
      ? [{ etiqueta: "RUC del proveedor", valor: detalle.proveedor_ruc }]
      : []),
    ...(detalle?.numero_oferentes != null
      ? [
          {
            etiqueta: "Número de oferentes",
            valor: String(detalle.numero_oferentes),
          },
        ]
      : []),
  ];

  // Cronograma: hitos del registro oficial en orden, solo los presentes
  // con fecha legible, ordenados por instante (orden estable). «Límite
  // entrega ofertas» usa SOLO `fecha_ofertas_hasta` (nunca el respaldo
  // `fecha_fin`, que podría ser la fecha de preguntas).
  const hitosCrudos: { etiqueta: string; iso: string | null | undefined }[] = [
    { etiqueta: "Publicación", iso: detalle?.fecha_publicacion },
    { etiqueta: "Límite preguntas", iso: detalle?.fecha_preguntas_hasta },
    { etiqueta: "Límite respuestas", iso: detalle?.fecha_respuestas_hasta },
    { etiqueta: "Límite entrega ofertas", iso: detalle?.fecha_ofertas_hasta },
    { etiqueta: "Inicio puja", iso: detalle?.subasta_inicio },
    { etiqueta: "Final puja", iso: detalle?.subasta_fin },
    {
      etiqueta: "Adjudicación estimada",
      iso: detalle?.fecha_adjudicacion_estimada,
    },
    { etiqueta: "Adjudicación", iso: detalle?.fecha_adjudicacion },
    {
      etiqueta: "Firma de contrato",
      iso: detalle?.contratos?.[0]?.fecha_firma,
    },
  ];
  const cronograma = hitosCrudos
    .filter(
      (h): h is { etiqueta: string; iso: string } =>
        h.iso != null && h.iso !== "",
    )
    .map((h) => ({ ...h, ts: new Date(h.iso).getTime() }))
    .filter((h) => !Number.isNaN(h.ts))
    .sort((a, b) => a.ts - b.ts);
  const ahoraMs = Date.now();
  const indiceProximoHito = cronograma.findIndex((h) => h.ts > ahoraMs);

  // Reporte de precios (mini-línea): solo si hay monto adjudicado y TODOS
  // los ítems traen cantidad y precio unitario, con total referencial > 0.
  const reportePrecios: string | null = ((): string | null => {
    if (detalle?.monto_adjudicado == null || detalle.items.length === 0) {
      return null;
    }
    let totalReferencial = 0;
    for (const item of detalle.items) {
      if (item.cantidad == null || item.precio_unitario == null) return null;
      totalReferencial += item.cantidad * item.precio_unitario;
    }
    if (!(totalReferencial > 0)) return null;
    const adjudicado = detalle.monto_adjudicado;
    const pct = ((adjudicado - totalReferencial) / totalReferencial) * 100;
    const pctTexto = `${pct >= 0 ? "+" : "-"}${Math.abs(pct).toFixed(1)}%`;
    return `Precio referencial total: ${formatearUSD(totalReferencial)} · Adjudicado: ${formatearUSD(adjudicado)} · Diferencia: ${pctTexto}`;
  })();

  const camposAdjudicacion: Campo[] = [
    ...(detalle?.proveedor_adjudicado != null &&
    detalle.proveedor_adjudicado !== ""
      ? [
          {
            etiqueta: "Proveedor adjudicado",
            valor:
              detalle.proveedor_ruc != null && detalle.proveedor_ruc !== ""
                ? `${detalle.proveedor_adjudicado}\nRUC ${detalle.proveedor_ruc}`
                : detalle.proveedor_adjudicado,
          },
        ]
      : []),
    ...(detalle?.monto_adjudicado != null
      ? [
          {
            etiqueta: "Monto adjudicado",
            valor: formatearUSD(detalle.monto_adjudicado),
          },
        ]
      : []),
    ...(detalle?.fecha_adjudicacion != null &&
    detalle.fecha_adjudicacion !== ""
      ? [
          {
            etiqueta: "Fecha de adjudicación",
            valor: formatearFechaHora(detalle.fecha_adjudicacion),
          },
        ]
      : []),
  ];

  // Última subida SOCE (máximo lexicográfico: las fechas vienen
  // normalizadas `AAAA-MM-DDTHH:mm:ss` desde el backend).
  const ultimaCargaSorce: string | null =
    docsSorce === null
      ? null
      : docsSorce.reduce<string | null>(
          (maxima, doc) =>
            doc.fecha != null && doc.fecha !== "" && (maxima === null || doc.fecha > maxima)
              ? doc.fecha
              : maxima,
          null,
        );
  const cargandoSorce =
    cargandoDocsSorce || (docsSorce === null && errorDocsSorce === null);

  // Botones de respaldo al SOCE (sesión): ingreso al portal y pestaña
  // pública de documentos anexos del proceso.
  const botonesSoce = (
    <div className="mt-2 flex flex-wrap gap-2">
      <button
        type="button"
        disabled={abriendoDocUrl === SOCE_INGRESO}
        onClick={() => void abrirDocumento(SOCE_INGRESO)}
        className={CLASE_BOTON_SECUNDARIO}
      >
        {abriendoDocUrl === SOCE_INGRESO ? "Abriendo…" : "Ingresar al SOCE"}
      </button>
      <button
        type="button"
        disabled={abriendoDocUrl === urlSercopTab(codigoSercop)}
        onClick={() => void abrirDocumento(urlSercopTab(codigoSercop))}
        className={CLASE_BOTON_SECUNDARIO}
      >
        {abriendoDocUrl === urlSercopTab(codigoSercop)
          ? "Abriendo…"
          : "Abrir documentos anexos en el SOCE"}
      </button>
    </div>
  );

  return (
    <section
      aria-label="Detalle del proceso"
      className="flex min-h-0 flex-1 flex-col overflow-y-auto bg-white"
    >
      <div className="border-b border-slate-200 px-6 py-5">
        <button
          type="button"
          onClick={onCerrar}
          disabled={guardando}
          className="text-sm font-medium text-emerald-800 hover:underline disabled:cursor-not-allowed disabled:opacity-50"
        >
          ← Volver a resultados
        </button>

        <div className="mt-3 flex flex-wrap items-start justify-between gap-4">
          <div className="min-w-0 flex-1">
            <h2 className="text-2xl font-semibold break-words text-slate-900">
              {detalle?.titulo ??
                proceso.titulo ??
                codigoProcesoVisible(proceso.ocid)}
            </h2>
            <div className="mt-2 flex flex-wrap items-center gap-2">
              <span
                title={detalle?.ocid ?? proceso.ocid}
                className="rounded bg-slate-100 px-2 py-0.5 font-mono text-xs text-slate-700"
              >
                {codigoProceso ?? codigoProcesoVisible(proceso.ocid)}
              </span>
              <span className="rounded-full bg-slate-100 px-2.5 py-1 text-xs font-medium text-slate-700">
                {etiquetaTipoProceso({
                  tipo_proceso: detalle?.tipo_proceso ?? proceso.tipo_proceso,
                  metodo: detalle?.metodo ?? proceso.metodo,
                })}
              </span>
              {(detalle?.metodo ?? proceso.metodo) != null ? (
                <span className="rounded-full bg-slate-100 px-2.5 py-1 text-xs font-medium text-slate-700">
                  {etiquetaMetodo(detalle?.metodo ?? proceso.metodo)}
                </span>
              ) : null}
              {estadoCrudo !== null ? (
                <span className="rounded-full bg-emerald-50 px-2.5 py-1 text-xs font-medium text-emerald-800">
                  {estadoCrudo}
                </span>
              ) : null}
              {outcome?.obsoleto ? (
                <span className="rounded-full bg-amber-100 px-2.5 py-1 text-xs font-medium text-amber-900">
                  Datos guardados
                  {outcome.guardada_en != null
                    ? ` · ${formatearFechaHora(outcome.guardada_en)}`
                    : ""}
                </span>
              ) : null}
            </div>
          </div>
          <div className="text-right">
            <p className="text-xs font-medium tracking-wide text-slate-500 uppercase">
              Monto
            </p>
            <p className="text-2xl font-semibold text-slate-900">
              {formatearUSD(montoPrincipal)}
            </p>
          </div>
        </div>

        <div className="mt-4 flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={abriendoPortal}
            onClick={() => void abrirPortal()}
            className="rounded-md bg-emerald-800 px-4 py-2 text-sm font-semibold text-white hover:bg-emerald-700 disabled:cursor-not-allowed disabled:opacity-50"
          >
            Abrir proceso en el portal
          </button>
          <button
            type="button"
            disabled={abriendoPortal}
            onClick={() => void abrirEnlaceSercop(urlSercopTab(codigoSercop))}
            className={CLASE_BOTON_SECUNDARIO}
          >
            Ver en SERCOP
          </button>
          <button
            type="button"
            disabled={guardando || yaGuardado || detalle === null}
            onClick={() => void guardarEnPipeline()}
            className="rounded-md bg-slate-900 px-4 py-2 text-sm font-semibold text-white hover:bg-slate-700 disabled:cursor-not-allowed disabled:opacity-50"
          >
            {yaGuardado
              ? "Guardado en el pipeline"
              : guardando
                ? "Guardando…"
                : "Guardar en pipeline"}
          </button>
          {onAnalizarProceso != null ? (
            <button
              type="button"
              onClick={() =>
                onAnalizarProceso(detalle?.ocid ?? proceso.ocid)
              }
              className={CLASE_BOTON_SECUNDARIO}
            >
              Analizar con IA
            </button>
          ) : null}
        </div>
        <p className="mt-2 text-xs text-slate-600">
          Se abre la ficha del proceso en la plataforma de datos abiertos
          del SERCOP.
        </p>
        {errorEnlace !== null ? (
          <div className="mt-2">
            <StateBanner tipo="error" mensaje={errorEnlace} />
          </div>
        ) : null}
        {feedback !== null ? (
          <div className="mt-2">
            <StateBanner tipo="exito" mensaje={feedback} />
          </div>
        ) : null}
        {errorGuardar !== null ? (
          <div className="mt-2">
            <StateBanner tipo="error" mensaje={errorGuardar.mensaje} />
          </div>
        ) : null}
      </div>

      <div className="flex flex-col gap-8 px-6 py-6">
        {cargando ? (
          <div aria-busy="true" className="flex flex-col gap-3">
            <p className="text-sm text-slate-600">Cargando detalle…</p>
            <div className="h-4 w-3/4 animate-pulse rounded bg-slate-200" />
            <div className="h-4 w-1/2 animate-pulse rounded bg-slate-200" />
            <div className="h-4 w-2/3 animate-pulse rounded bg-slate-200" />
          </div>
        ) : error !== null ? (
          <StateBanner
            tipo="error"
            mensaje={error.mensaje}
            accionLabel="Reintentar"
            onAccion={() => setIntento((n) => n + 1)}
          />
        ) : detalle !== null ? (
          <>
            <section aria-label="Datos del proceso">
              <h3 className={CLASE_TITULO_SECCION}>Datos del proceso</h3>
              <dl className="mt-3 grid gap-x-6 gap-y-3 sm:grid-cols-2">
                {camposDatos.map((campo) => (
                  <div key={campo.etiqueta}>
                    <dt className={CLASE_ETIQUETA_CAMPO}>{campo.etiqueta}</dt>
                    <dd className={`${CLASE_VALOR_CAMPO} whitespace-pre-line`}>
                      {campo.valor}
                    </dd>
                  </div>
                ))}
              </dl>
              <button
                type="button"
                disabled={abriendoPortal}
                onClick={() =>
                  void abrirEnlaceSercop(urlSercopInfo(codigoSercop))
                }
                className={`${CLASE_BOTON_SECUNDARIO} mt-3`}
              >
                Ver datos del pliego en SERCOP
              </button>
            </section>

            {cronograma.length > 0 ? (
              <section aria-label="Cronograma">
                <h3 className={CLASE_TITULO_SECCION}>Cronograma</h3>
                <ol className="mt-3 flex flex-col">
                  {cronograma.map((hito, i) => {
                    const esPasado = hito.ts <= ahoraMs;
                    const esProximo = i === indiceProximoHito;
                    return (
                      <li
                        key={`${hito.etiqueta}-${i}`}
                        className="flex items-center gap-3 py-1.5"
                      >
                        <span
                          aria-hidden="true"
                          className={
                            esPasado
                              ? "flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-emerald-600 text-[10px] font-bold text-white"
                              : esProximo
                                ? "flex h-5 w-5 shrink-0 items-center justify-center rounded-full border-2 border-emerald-600 bg-white ring-2 ring-emerald-200"
                                : "flex h-5 w-5 shrink-0 items-center justify-center rounded-full border border-slate-300 bg-white"
                          }
                        >
                          {esPasado ? "✓" : ""}
                        </span>
                        <span className="w-40 shrink-0 font-mono text-xs text-slate-600">
                          {formatearFechaHoraCorta(hito.iso)}
                        </span>
                        <span
                          className={
                            esProximo
                              ? "text-sm font-semibold text-slate-900"
                              : "text-sm text-slate-700"
                          }
                        >
                          {hito.etiqueta}
                        </span>
                        {esProximo ? (
                          <span className="rounded-full bg-emerald-50 px-2 py-0.5 text-xs font-medium text-emerald-800">
                            Próximo hito
                          </span>
                        ) : null}
                      </li>
                    );
                  })}
                </ol>
                <button
                  type="button"
                  disabled={abriendoPortal}
                  onClick={() =>
                    void abrirEnlaceSercop(urlSercopPreguntas(codigoSercop))
                  }
                  className={`${CLASE_BOTON_SECUNDARIO} mt-3`}
                >
                  Ir a preguntas y respuestas (SOCE)
                </button>
              </section>
            ) : null}

            {detalle.items.length > 0 ? (
              <section aria-label="Ítems del proceso">
                <h3 className={CLASE_TITULO_SECCION}>Ítems del proceso</h3>
                <div className="mt-3 overflow-x-auto">
                  <table className="w-full text-sm">
                    <thead>
                      <tr>
                        <th scope="col" className={CLASE_TH}>
                          Descripción
                        </th>
                        <th scope="col" className={CLASE_TH}>
                          CPC
                        </th>
                        <th
                          scope="col"
                          className={`${CLASE_TH} text-right`}
                        >
                          Cantidad
                        </th>
                        <th
                          scope="col"
                          className={`${CLASE_TH} pr-0 text-right`}
                        >
                          Precio unitario
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {detalle.items.map((item, i) => (
                        <tr
                          key={`${item.codigo_cpc ?? "item"}-${i}`}
                          className="border-b border-slate-100 align-top"
                        >
                          <td className="py-1.5 pr-2 text-slate-900">
                            {item.descripcion ?? "—"}
                          </td>
                          <td className="py-1.5 pr-2 whitespace-nowrap text-slate-700">
                            {item.codigo_cpc ?? "—"}
                          </td>
                          <td className="py-1.5 pr-2 text-right whitespace-nowrap text-slate-700">
                            {item.cantidad === null
                              ? "—"
                              : item.cantidad.toLocaleString("en-US")}
                          </td>
                          <td className="py-1.5 text-right whitespace-nowrap text-slate-700">
                            {formatearUSD(item.precio_unitario)}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </section>
            ) : null}

            {camposAdjudicacion.length > 0 ? (
              <section aria-label="Adjudicación">
                <h3 className={CLASE_TITULO_SECCION}>Adjudicación</h3>
                <dl className="mt-3 grid gap-x-6 gap-y-3 sm:grid-cols-2">
                  {camposAdjudicacion.map((campo) => (
                    <div key={campo.etiqueta}>
                      <dt className={CLASE_ETIQUETA_CAMPO}>{campo.etiqueta}</dt>
                      <dd className={`${CLASE_VALOR_CAMPO} whitespace-pre-line`}>
                        {campo.valor}
                      </dd>
                    </div>
                  ))}
                </dl>
                {reportePrecios !== null ? (
                  <p className="mt-3 text-sm text-slate-700">
                    {reportePrecios}
                  </p>
                ) : null}
              </section>
            ) : null}

            {(detalle.participantes ?? []).length > 0 ? (
              <section aria-label="Participantes">
                <h3 className={CLASE_TITULO_SECCION}>Participantes</h3>
                <div className="mt-3 overflow-x-auto">
                  <table className="w-full text-sm">
                    <thead>
                      <tr>
                        <th scope="col" className={CLASE_TH}>
                          Nombre
                        </th>
                        <th scope="col" className={CLASE_TH}>
                          Roles
                        </th>
                        <th scope="col" className={CLASE_TH}>
                          RUC
                        </th>
                        <th scope="col" className={`${CLASE_TH} pr-0`}>
                          Provincia · Cantón
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {(detalle.participantes ?? []).map((p, i) => (
                        <tr
                          key={`${p.nombre}-${i}`}
                          className="border-b border-slate-100 align-top"
                        >
                          <td className="py-1.5 pr-2 text-slate-900">
                            {p.nombre}
                          </td>
                          <td className="py-1.5 pr-2 whitespace-nowrap text-slate-700">
                            {p.roles.map((r) => etiquetaRol(r)).join(", ")}
                          </td>
                          <td className="py-1.5 pr-2 whitespace-nowrap text-slate-700">
                            {p.ruc ?? "—"}
                          </td>
                          <td className="py-1.5 whitespace-nowrap text-slate-700">
                            {ubicacion(p.provincia, p.canton) || "—"}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </section>
            ) : null}

            {(detalle.contratos ?? []).length > 0 ? (
              <section aria-label="Contratos">
                <h3 className={CLASE_TITULO_SECCION}>Contratos</h3>
                <div className="mt-3 overflow-x-auto">
                  <table className="w-full text-sm">
                    <thead>
                      <tr>
                        <th scope="col" className={CLASE_TH}>
                          Estado
                        </th>
                        <th scope="col" className={`${CLASE_TH} text-right`}>
                          Monto
                        </th>
                        <th scope="col" className={CLASE_TH}>
                          Firma
                        </th>
                        <th scope="col" className={`${CLASE_TH} pr-0`}>
                          Vigencia
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {(detalle.contratos ?? []).map((c, i) => {
                        const vigenciaPartes: string[] = [];
                        if (c.inicio != null && c.inicio !== "") {
                          vigenciaPartes.push(formatearFecha(c.inicio));
                        }
                        if (c.fin != null && c.fin !== "") {
                          vigenciaPartes.push(formatearFecha(c.fin));
                        }
                        const vigencia =
                          vigenciaPartes.join(" – ") ||
                          (c.duracion_dias != null
                            ? `${c.duracion_dias} días`
                            : "—");
                        return (
                          <tr
                            key={`${c.id ?? "contrato"}-${i}`}
                            className="border-b border-slate-100 align-top"
                          >
                            <td className="py-1.5 pr-2 text-slate-900">
                              {etiquetaEstadoContrato(c.estado)}
                            </td>
                            <td className="py-1.5 pr-2 text-right whitespace-nowrap text-slate-700">
                              {formatearUSD(c.monto)}
                            </td>
                            <td className="py-1.5 pr-2 whitespace-nowrap text-slate-700">
                              {c.fecha_firma != null && c.fecha_firma !== ""
                                ? formatearFecha(c.fecha_firma)
                                : "—"}
                            </td>
                            <td className="py-1.5 whitespace-nowrap text-slate-700">
                              {vigencia}
                              {c.duracion_dias != null &&
                              vigenciaPartes.length > 0
                                ? ` · ${c.duracion_dias} días`
                                : ""}
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              </section>
            ) : null}

            <section aria-label="Documentos del proceso">
              <h3 className={CLASE_TITULO_SECCION}>
                Documentos del proceso
              </h3>
              {errorEnlace !== null ? (
                <div className="mt-2">
                  <StateBanner tipo="error" mensaje={errorEnlace} />
                </div>
              ) : null}
              {(detalle.documentos ?? []).length > 0 ? (
                  <ul className="mt-2 flex flex-col divide-y divide-slate-100">
                    {(detalle.documentos ?? []).map((doc) => (
                      <li
                        key={doc.url}
                        className="flex flex-wrap items-center gap-2 py-2"
                      >
                        <span
                          title={doc.url}
                          className="min-w-0 flex-1 truncate text-sm text-slate-800"
                        >
                          {doc.titulo}
                        </span>
                        {doc.formato !== null && doc.formato !== "" ? (
                          <span className="text-xs text-slate-500">
                            {doc.formato}
                          </span>
                        ) : null}
                        {doc.fecha !== null && doc.fecha !== "" ? (
                          <span className="text-xs text-slate-500">
                            {formatearFecha(doc.fecha)}
                          </span>
                        ) : null}
                        <button
                          type="button"
                          disabled={abriendoDocUrl === doc.url}
                          onClick={() => void abrirDocumento(doc.url)}
                          className="text-xs font-semibold text-emerald-800 hover:underline disabled:cursor-not-allowed disabled:opacity-50"
                        >
                          {abriendoDocUrl === doc.url
                            ? "Abriendo…"
                            : "Descargar"}
                        </button>
                      </li>
                    ))}
                  </ul>
              ) : null}

              <div className="mt-4">
                <h4 className="text-sm font-medium text-slate-700">
                  Documentos anexos (SOCE)
                  {docsSorce !== null ? ` (${docsSorce.length})` : ""}
                </h4>
                {ultimaCargaSorce !== null ? (
                  <p className="mt-1 text-xs text-slate-500">
                    Última carga: {formatearFecha(ultimaCargaSorce)}
                  </p>
                ) : null}
                {cargandoSorce ? (
                  <p
                    aria-busy="true"
                    className="mt-2 text-sm text-slate-600"
                  >
                    Cargando documentos anexos del SOCE…
                  </p>
                ) : errorDocsSorce !== null ? (
                  <>
                    <p className="mt-2 text-sm text-slate-600">
                      {errorDocsSorce}
                    </p>
                    {botonesSoce}
                  </>
                ) : docsSorce !== null && docsSorce.length === 0 ? (
                  <>
                    <p className="mt-2 text-sm text-slate-600">
                      El SOCE no muestra documentos anexos públicos para
                      este proceso. Los anexos (pliegos, términos) pueden
                      requerir sesión SOCE: usa los botones.
                    </p>
                    {botonesSoce}
                  </>
                ) : docsSorce !== null ? (
                  <ul className="mt-2 flex flex-col divide-y divide-slate-100">
                    {docsSorce.map((doc) => {
                      const partesMeta = [
                        doc.categoria,
                        doc.fecha !== null && doc.fecha !== ""
                          ? formatearFecha(doc.fecha)
                          : null,
                        doc.subido_por,
                      ].filter(
                        (v): v is string => v != null && v.trim() !== "",
                      );
                      const meta = partesMeta.join(" · ");
                      return (
                        <li
                          key={doc.url}
                          className="flex flex-wrap items-center gap-2 py-2"
                        >
                          <span
                            aria-hidden="true"
                            className="rounded bg-slate-100 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-slate-600"
                          >
                            {insigniaExtension(doc.nombre)}
                          </span>
                          <span
                            title={doc.url}
                            className="min-w-0 flex-1"
                          >
                            <span className="block truncate text-sm text-slate-800">
                              {doc.nombre}
                            </span>
                            {meta !== "" ? (
                              <span className="block text-xs text-slate-500">
                                {meta}
                              </span>
                            ) : null}
                          </span>
                          <button
                            type="button"
                            disabled={abriendoDocUrl === doc.url}
                            onClick={() => void abrirDocumento(doc.url)}
                            className="text-xs font-semibold text-emerald-800 hover:underline disabled:cursor-not-allowed disabled:opacity-50"
                          >
                            {abriendoDocUrl === doc.url
                              ? "Abriendo…"
                              : "Descargar"}
                          </button>
                        </li>
                      );
                    })}
                  </ul>
                ) : null}
              </div>
            </section>
          </>
        ) : null}
      </div>
    </section>
  );
}
