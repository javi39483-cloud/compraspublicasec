import { useEffect, useRef, useState } from "react";
import {
  aCommandError,
  abrirEnlace,
  createCard,
  getProcess,
  urlProcesoEnPortal,
} from "../lib/api";
import {
  codigoProcesoVisible,
  cuentaRegresiva,
  etiquetaMetodo,
  etiquetaTipoProceso,
  formatearFecha,
  formatearFechaHora,
  formatearUSD,
} from "../lib/format";
import type {
  CommandError,
  ProcesoResumen,
  RecordOutcome,
} from "../lib/types";
import { StateBanner } from "./StateBanner";

interface ContractDetailProps {
  proceso: ProcesoResumen;
  onCerrar: () => void;
}

/** Panel de detalle de un proceso seleccionado (columna derecha). */
export function ContractDetail({ proceso, onCerrar }: ContractDetailProps) {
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

  const regresiva =
    detalle?.fecha_fin != null
      ? cuentaRegresiva(detalle.fecha_fin, Date.now())
      : null;

  const campos: ReadonlyArray<{ etiqueta: string; valor: string }> = [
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
    ...(detalle?.estado != null && detalle.estado !== ""
      ? [{ etiqueta: "Estado", valor: detalle.estado }]
      : proceso.estado != null && proceso.estado !== ""
        ? [{ etiqueta: "Estado", valor: proceso.estado }]
        : []),
    {
      etiqueta: "Monto",
      valor: formatearUSD(detalle?.monto_usd ?? proceso.monto_usd),
    },
    {
      etiqueta: "Fecha de cierre",
      valor:
        detalle?.fecha_fin != null
          ? `${formatearFecha(detalle.fecha_fin)}${regresiva ? ` · ${regresiva}` : ""}`
          : "—",
    },
  ];

  return (
    <aside
      aria-label="Detalle del proceso"
      className="flex w-[420px] shrink-0 flex-col overflow-y-auto border-l border-slate-200 bg-white"
    >
      <div className="flex items-start gap-3 border-b border-slate-200 px-5 py-4">
        <h2 className="min-w-0 flex-1 text-base font-semibold text-slate-900">
          {detalle?.titulo ??
            proceso.titulo ??
            codigoProcesoVisible(proceso.ocid)}
        </h2>
        <button
          type="button"
          onClick={onCerrar}
          disabled={guardando}
          aria-label="Cerrar detalle"
          className="shrink-0 rounded-md border border-slate-300 px-2 py-1 text-xs font-medium text-slate-700 hover:bg-slate-50 disabled:cursor-not-allowed disabled:opacity-50"
        >
          Cerrar
        </button>
      </div>

      <div className="flex flex-col gap-4 px-5 py-4">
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
            <div className="flex flex-wrap gap-2">
              {(detalle.metodo ?? proceso.metodo) != null ? (
                <span className="rounded-full bg-slate-100 px-2.5 py-1 text-xs font-medium text-slate-700">
                  {etiquetaMetodo(detalle.metodo ?? proceso.metodo)}
                </span>
              ) : null}
              {detalle.estado != null && detalle.estado !== "" ? (
                <span className="rounded-full bg-emerald-50 px-2.5 py-1 text-xs font-medium text-emerald-800">
                  {detalle.estado}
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

            <dl className="flex flex-col gap-3">
              {campos.map((campo) => (
                <div key={campo.etiqueta}>
                  <dt className="text-xs font-medium tracking-wide text-slate-500 uppercase">
                    {campo.etiqueta}
                  </dt>
                  <dd className="mt-0.5 text-sm break-words text-slate-900">
                    {campo.valor}
                  </dd>
                </div>
              ))}
            </dl>

            <div className="flex flex-col gap-1.5 border-t border-slate-200 pt-4">
              <button
                type="button"
                disabled={abriendoPortal}
                onClick={() => void abrirPortal()}
                className="self-start rounded-md bg-emerald-800 px-4 py-2 text-sm font-semibold text-white hover:bg-emerald-700 disabled:cursor-not-allowed disabled:opacity-50"
              >
                Abrir proceso en el portal
              </button>
              <p className="text-xs text-slate-600">
                Se abre la ficha del proceso en la plataforma de datos abiertos
                del SERCOP.
              </p>
              {errorEnlace !== null ? (
                <StateBanner tipo="error" mensaje={errorEnlace} />
              ) : null}
            </div>

            {detalle.items.length > 0 ? (
              <div className="border-t border-slate-200 pt-4">
                <table className="w-full text-sm">
                  <caption className="pb-2 text-left text-xs font-medium tracking-wide text-slate-500 uppercase">
                    Ítems
                  </caption>
                  <thead>
                    <tr className="border-b border-slate-200 text-left text-xs text-slate-500">
                      <th scope="col" className="py-1.5 pr-2 font-medium">
                        Código CPC
                      </th>
                      <th scope="col" className="py-1.5 pr-2 font-medium">
                        Descripción
                      </th>
                      <th scope="col" className="py-1.5 pr-2 text-right font-medium">
                        Cantidad
                      </th>
                      <th scope="col" className="py-1.5 text-right font-medium">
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
                        <td className="py-1.5 pr-2 whitespace-nowrap text-slate-700">
                          {item.codigo_cpc ?? "—"}
                        </td>
                        <td className="py-1.5 pr-2 text-slate-900">
                          {item.descripcion ?? "—"}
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
            ) : null}

            <div className="border-t border-slate-200 pt-4">
              <h3 className="text-xs font-medium tracking-wide text-slate-500 uppercase">
                Documentos del proceso
              </h3>
              {(detalle.documentos ?? []).length > 0 ? (
                <>
                  {errorEnlace !== null ? (
                    <div className="mt-2">
                      <StateBanner tipo="error" mensaje={errorEnlace} />
                    </div>
                  ) : null}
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
                </>
              ) : (
                <p className="mt-2 text-sm text-slate-600">
                  Este proceso no incluye documentos en los datos abiertos. En
                  la ficha del portal encontrarás los documentos anexados del
                  proceso en el SOCE.
                </p>
              )}
            </div>

            <div className="flex flex-col gap-2 border-t border-slate-200 pt-4">
              <button
                type="button"
                disabled={guardando || yaGuardado}
                onClick={() => void guardarEnPipeline()}
                className="self-start rounded-md bg-slate-900 px-4 py-2 text-sm font-semibold text-white hover:bg-slate-700 disabled:cursor-not-allowed disabled:opacity-50"
              >
                {yaGuardado
                  ? "Guardado en el pipeline"
                  : guardando
                    ? "Guardando…"
                    : "Guardar en pipeline"}
              </button>
              {feedback !== null ? (
                <StateBanner tipo="exito" mensaje={feedback} />
              ) : null}
              {errorGuardar !== null ? (
                <StateBanner tipo="error" mensaje={errorGuardar.mensaje} />
              ) : null}
            </div>
          </>
        ) : null}
      </div>
    </aside>
  );
}
