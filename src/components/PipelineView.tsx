import {
  useEffect,
  useState,
  type DragEvent,
  type FormEvent,
} from "react";
import {
  aCommandError,
  attachFile,
  deleteAttachment,
  listAttachments,
  listCards,
  moveCard,
  openAttachment,
  seleccionarArchivoAdjunto,
  updateCard,
} from "../lib/api";
import {
  codigoProcesoVisible,
  formatearTamano,
  formatearUSD,
} from "../lib/format";
import type {
  Attachment,
  CommandError,
  PipelineCard,
  ProcesoResumen,
} from "../lib/types";
import { CLASE_BOTON_PRIMARIO, CLASE_BOTON_SECUNDARIO } from "./clases";
import { ContractDetail } from "./ContractDetail";
import { StateBanner, type TipoBanner } from "./StateBanner";
import { useTauriCommand } from "../lib/useTauriCommand";

const COLUMNAS: readonly { id: string; titulo: string }[] = [
  { id: "interesado", titulo: "Interesado" },
  { id: "preparando", titulo: "Preparando" },
  { id: "enviada", titulo: "Enviada" },
  { id: "ganado", titulo: "Ganado" },
  { id: "perdido", titulo: "Perdido" },
];

const FOCO =
  "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-emerald-700";
const MENSAJE_RECARGA_FALLIDA =
  "La acción se aplicó, pero no se pudo refrescar la lista.";

interface AvisoModal {
  tipo: TipoBanner;
  mensaje: string;
}

interface PipelineViewProps {
  /** Navega a Revisar con el proceso (ficha completa → Analizar con IA). */
  onAnalizarProceso?: (ocid: string) => void;
}

/** Resumen sintético desde una tarjeta (el detalle real se pide por OCID). */
function resumenDesdeTarjeta(card: PipelineCard): ProcesoResumen {
  return {
    ocid: card.ocid,
    titulo: card.titulo,
    entidad: null,
    metodo: null,
    tipo_proceso: null,
    estado: null,
    monto_usd: card.monto_usd,
    fecha_fin: null,
    cpc_codes: [],
    productos: [],
    proveedor: null,
    fecha: null,
    provincia: null,
    canton: null,
  };
}

/**
 * Vista «Oportunidades»: Kanban de 5 columnas con HTML5 drag & drop y modal de
 * edición/adjuntos por tarjeta. Todos los textos (remotos o del usuario)
 * se renderizan como texto React, nunca HTML. El modal se cierra solo con
 * Cancelar/Guardar (sin cierre al clic en el fondo: evita perder la
 * edición en curso por accidente). Desde el modal, «Ver ficha completa»
 * abre la ficha del proceso a ancho completo en lugar del tablero.
 */
export function PipelineView({ onAnalizarProceso }: PipelineViewProps) {
  const [cards, setCards] = useState<PipelineCard[]>([]);
  const [cargando, setCargando] = useState(true);
  const [error, setError] = useState<CommandError | null>(null);
  const [dragOverCol, setDragOverCol] = useState<string | null>(null);
  const [arrastrandoId, setArrastrandoId] = useState<number | null>(null);
  const [moviendoId, setMoviendoId] = useState<number | null>(null);
  const [tarjetaSeleccionada, setTarjetaSeleccionada] =
    useState<PipelineCard | null>(null);
  const [procesoSeleccionado, setProcesoSeleccionado] =
    useState<ProcesoResumen | null>(null);
  const { ejecutar } = useTauriCommand();

  async function cargar(): Promise<void> {
    try {
      const resultado = await ejecutar(listCards());
      if (resultado !== null) setCards(resultado);
    } catch (e) {
      setError(
        aCommandError(
          e,
          "No se pudieron cargar tus oportunidades. Inténtalo de nuevo.",
        ),
      );
    } finally {
      setCargando(false);
    }
  }

  useEffect(() => {
    void cargar();
    // Solo al montar: las demás cargas son acciones explícitas.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /**
   * Mueve una tarjeta por drag & drop (el select de columna del modal es
   * la alternativa con teclado y viaja con Guardar vía updateCard). Un
   * solo vuelo a la vez; ante error se recarga desde el backend (verdad
   * del backend) bajo el banner.
   */
  async function desplazarTarjeta(
    card: PipelineCard,
    columna: string,
  ): Promise<void> {
    if (card.columna === columna || moviendoId !== null) return;
    try {
      const actualizada = await ejecutar(moveCard(card.id, columna));
      if (actualizada !== null) {
        setCards((prev) =>
          prev.map((c) => (c.id === actualizada.id ? actualizada : c)),
        );
      }
    } catch (e) {
      setError(
        aCommandError(e, "No se pudo mover la tarjeta. Inténtalo de nuevo."),
      );
      try {
        setCards(await listCards());
      } catch {
        // El banner de error ya está visible; las tarjetas quedan como
        // estaban y «Reintentar» vuelve a cargar.
      }
    } finally {
      setMoviendoId(null);
    }
  }

  function soltar(e: DragEvent<HTMLElement>, columna: string): void {
    e.preventDefault();
    setDragOverCol(null);
    const textoId = e.dataTransfer.getData("text/plain");
    const id = textoId === "" ? null : Number(textoId);
    const origen =
      (id !== null && !Number.isNaN(id)
        ? cards.find((c) => c.id === id)
        : undefined) ??
      (arrastrandoId !== null
        ? cards.find((c) => c.id === arrastrandoId)
        : undefined);
    setArrastrandoId(null);
    if (origen !== undefined) {
      void desplazarTarjeta(origen, columna);
    }
  }

  if (procesoSeleccionado !== null) {
    return (
      <ContractDetail
        proceso={procesoSeleccionado}
        onCerrar={() => setProcesoSeleccionado(null)}
        onAnalizarProceso={onAnalizarProceso}
      />
    );
  }

  return (
    <section className="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <div className="px-6 pt-5">
        <h2 className="text-xl font-semibold text-slate-900">Oportunidades</h2>
        <p className="mt-1 text-sm text-slate-600">
          Tus procesos guardados, por estado. Arrastra una tarjeta a otra
          columna para moverla, o ábrela para editarla y adjuntar archivos
          locales.
        </p>
      </div>

      <div className="flex flex-col gap-3 px-6 pt-4">
        {error !== null ? (
          <StateBanner
            tipo="error"
            mensaje={error.mensaje}
            accionLabel="Reintentar"
            onAccion={() => void cargar()}
            accionDeshabilitada={cargando || moviendoId !== null}
          />
        ) : null}
        {cargando ? (
          <p role="status" className="text-sm text-slate-600">
            Cargando…
          </p>
        ) : null}
      </div>

      <div className="flex-1 overflow-x-auto px-6 py-4">
        <div className="grid min-w-[900px] grid-cols-5 gap-3">
          {COLUMNAS.map((col) => {
            const deColumna = cards.filter((c) => c.columna === col.id);
            const resaltada = dragOverCol === col.id;
            return (
              <section
                key={col.id}
                aria-label={col.titulo}
                onDragOver={(e) => {
                  e.preventDefault();
                  e.dataTransfer.dropEffect = "move";
                  setDragOverCol(col.id);
                }}
                onDragLeave={() => {
                  setDragOverCol((actual) =>
                    actual === col.id ? null : actual,
                  );
                }}
                onDrop={(e) => soltar(e, col.id)}
                className={`flex min-h-40 flex-col rounded-lg border p-2 ${
                  resaltada
                    ? "border-emerald-600 bg-emerald-50"
                    : "border-slate-200 bg-slate-50"
                }`}
              >
                <div className="flex items-center justify-between px-1 py-1">
                  <h3 className="text-xs font-semibold tracking-wide text-slate-700 uppercase">
                    {col.titulo}
                  </h3>
                  <span className="rounded-full bg-white px-2 py-0.5 text-xs font-medium text-slate-600">
                    {deColumna.length}
                  </span>
                </div>

                <div className="flex flex-col gap-2">
                  {cargando ? (
                    <div className="h-20 animate-pulse rounded-lg bg-slate-200" />
                  ) : deColumna.length === 0 ? (
                    <p className="px-1 py-2 text-xs text-slate-400">
                      Sin tarjetas
                    </p>
                  ) : (
                    deColumna.map((card) => (
                      <TarjetaKanban
                        key={card.id}
                        card={card}
                        moviendo={moviendoId === card.id}
                        hayMovimiento={moviendoId !== null}
                        arrastrando={arrastrandoId === card.id}
                        onDragStart={(e) => {
                          setArrastrandoId(card.id);
                          e.dataTransfer.setData(
                            "text/plain",
                            String(card.id),
                          );
                          e.dataTransfer.effectAllowed = "move";
                        }}
                        onDragEnd={() => setArrastrandoId(null)}
                        onAbrir={() => setTarjetaSeleccionada(card)}
                      />
                    ))
                  )}
                </div>
              </section>
            );
          })}
        </div>
      </div>

      {tarjetaSeleccionada !== null ? (
        <PipelineCardModal
          key={tarjetaSeleccionada.id}
          tarjeta={tarjetaSeleccionada}
          onClose={() => setTarjetaSeleccionada(null)}
          onVerFicha={() => {
            setProcesoSeleccionado(resumenDesdeTarjeta(tarjetaSeleccionada));
            setTarjetaSeleccionada(null);
          }}
          onSaved={(actualizada) => {
            setCards((prev) =>
              prev.map((c) =>
                c.id === actualizada.id ? actualizada : c,
              ),
            );
            setTarjetaSeleccionada(null);
          }}
          ejecutar={ejecutar}
        />
      ) : null}
    </section>
  );
}

interface TarjetaKanbanProps {
  card: PipelineCard;
  moviendo: boolean;
  hayMovimiento: boolean;
  arrastrando: boolean;
  onDragStart: (e: DragEvent<HTMLElement>) => void;
  onDragEnd: () => void;
  onAbrir: () => void;
}

function TarjetaKanban({
  card,
  moviendo,
  hayMovimiento,
  arrastrando,
  onDragStart,
  onDragEnd,
  onAbrir,
}: TarjetaKanbanProps) {
  return (
    <article
      draggable={!hayMovimiento}
      onDragStart={onDragStart}
      onDragEnd={onDragEnd}
      className={`rounded-lg border border-slate-200 bg-white p-3 shadow-sm ${
        moviendo ? "cursor-wait opacity-60" : "cursor-grab"
      } ${arrastrando ? "opacity-60" : ""}`}
    >
      <button
        type="button"
        onClick={onAbrir}
        className={`block w-full text-left ${FOCO}`}
      >
        <span className="line-clamp-2 text-sm font-medium text-slate-900">
          {card.titulo}
        </span>
      </button>
      <p
        title={card.ocid}
        className="mt-1 truncate font-mono text-xs text-slate-500"
      >
        {codigoProcesoVisible(card.ocid)}
      </p>
      {card.monto_usd !== null ? (
        <p className="mt-1 text-sm font-semibold text-slate-800">
          {formatearUSD(card.monto_usd)}
        </p>
      ) : null}
      {card.responsable.trim() !== "" ? (
        <p className="mt-1 truncate text-xs text-slate-600">
          Responsable: {card.responsable}
        </p>
      ) : null}
      {card.notas.trim() !== "" ? (
        <p className="mt-1 line-clamp-2 text-xs text-slate-500">
          {card.notas}
        </p>
      ) : null}
      {moviendo ? (
        <p role="status" className="mt-1 text-xs text-slate-500">
          Moviendo…
        </p>
      ) : null}
    </article>
  );
}

interface ModalProps {
  tarjeta: PipelineCard;
  onClose: () => void;
  onSaved: (actualizada: PipelineCard) => void;
  /** Cierra el modal y abre la ficha completa del proceso. */
  onVerFicha: () => void;
  ejecutar: (comando: Promise<any>) => Promise<any | null>;
}

/**
 * Modal de una tarjeta: edición (título, monto, columna, responsable,
 * notas) + adjuntos locales (adjuntar con selector, abrir, quitar con
 * confirmación). Se cierra con Cancelar/Guardar, nunca con clic en el
 * fondo.
 */
function PipelineCardModal({
  tarjeta,
  onClose,
  onSaved,
  onVerFicha,
  ejecutar,
}: ModalProps) {
  const [titulo, setTitulo] = useState(tarjeta.titulo);
  const [montoTexto, setMontoTexto] = useState(
    tarjeta.monto_usd === null ? "" : String(tarjeta.monto_usd),
  );
  const [columna, setColumna] = useState(tarjeta.columna);
  const [responsable, setResponsable] = useState(tarjeta.responsable);
  const [notas, setNotas] = useState(tarjeta.notas);
  const [guardando, setGuardando] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [adjuntos, setAdjuntos] = useState<Attachment[]>([]);
  const [cargandoAdjuntos, setCargandoAdjuntos] = useState(false);
  const [errorAdjuntos, setErrorAdjuntos] = useState<string | null>(null);
  const [avisoAdjuntos, setAvisoAdjuntos] = useState<AvisoModal | null>(null);
  const [adjuntando, setAdjuntando] = useState(false);
  const [abriendoId, setAbriendoId] = useState<number | null>(null);
  const [quitandoId, setQuitandoId] = useState<number | null>(null);
  const [confirmandoQuitarId, setConfirmandoQuitarId] = useState<
    number | null
  >(null);

  async function cargarAdjuntos(): Promise<boolean> {
    setCargandoAdjuntos(true);
    try {
      setAdjuntos(await listAttachments(tarjeta.id));
      setErrorAdjuntos(null);
      return true;
    } catch (e) {
      setErrorAdjuntos(
        aCommandError(
          e,
          "No se pudieron cargar los archivos adjuntos. Inténtalo de nuevo.",
        ).mensaje,
      );
      return false;
    } finally {
      setCargandoAdjuntos(false);
    }
  }

  useEffect(() => {
    void cargarAdjuntos();
    // Solo al abrir el modal: las recargas posteriores son explícitas.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /**
   * Recarga de adjuntos tras una mutación ya aplicada: si falla, avisa sin
   * culpar a la mutación. Devuelve true si la lista quedó refrescada.
   */
  async function recargarAdjuntosTrasMutacion(): Promise<boolean> {
    try {
      setAdjuntos(await listAttachments(tarjeta.id));
      setErrorAdjuntos(null);
      return true;
    } catch {
      setAvisoAdjuntos({
        tipo: "aviso",
        mensaje: MENSAJE_RECARGA_FALLIDA,
      });
      return false;
    }
  }

  async function guardar(e: FormEvent<HTMLFormElement>): Promise<void> {
    e.preventDefault();
    if (titulo.trim() === "") {
      setError("El título no puede estar vacío.");
      return;
    }
    const textoMonto = montoTexto.trim();
    let montoUsd: number | null = null;
    if (textoMonto !== "") {
      const parsed = Number(textoMonto);
      if (!Number.isFinite(parsed) || parsed < 0) {
        setError(
          "El monto debe ser un número mayor o igual a 0, o déjalo vacío.",
        );
        return;
      }
      montoUsd = parsed;
    }
    try {
      const actualizada = await ejecutar(updateCard({
        id: tarjeta.id,
        // El tipo compartido exige ocid; el comando update_card no lo
        // acepta y el wrapper no lo envía (el OCID es de solo lectura).
        ocid: tarjeta.ocid,
        titulo,
        montoUsd,
        columna,
        notas,
        responsable,
      }));
      if (actualizada !== null) onSaved(actualizada);
    } catch (err) {
      setError(
        aCommandError(err, "No se pudo guardar la tarjeta. Inténtalo de nuevo.")
          .mensaje,
      );
    } finally {
      setGuardando(false);
    }
  }

  async function adjuntar(): Promise<void> {
    if (adjuntando) return;
    let ruta: string | null;
    try {
      ruta = await seleccionarArchivoAdjunto();
    } catch (e) {
      setErrorAdjuntos(
        aCommandError(e, "No se pudo abrir el selector de archivos.").mensaje,
      );
      return;
    }
    if (ruta === null) return; // Cancelado en el selector: silencio.
    try {
      await ejecutar(attachFile(tarjeta.id, ruta));
      if (await recargarAdjuntosTrasMutacion()) {
        setAvisoAdjuntos({
          tipo: "exito",
          mensaje: "Archivo adjunto guardado.",
        });
      }
    } catch (e) {
      setErrorAdjuntos(
        aCommandError(e, "No se pudo adjuntar el archivo. Inténtalo de nuevo.")
          .mensaje,
      );
    } finally {
      setAdjuntando(false);
    }
  }

  async function abrir(id: number): Promise<void> {
    if (abriendoId !== null) return;
    try {
      await ejecutar(openAttachment(id));
    } catch (e) {
      setErrorAdjuntos(
        aCommandError(e, "No se pudo abrir el archivo. Inténtalo de nuevo.")
          .mensaje,
      );
    } finally {
      setAbriendoId(null);
    }
  }

  async function quitar(id: number): Promise<void> {
    if (quitandoId !== null) return;
    try {
      await ejecutar(deleteAttachment(id));
      setConfirmandoQuitarId(null);
      await recargarAdjuntosTrasMutacion();
    } catch (e) {
      setErrorAdjuntos(
        aCommandError(
          e,
          "No se pudo quitar el archivo adjunto. Inténtalo de nuevo.",
        ).mensaje,
      );
    } finally {
      setQuitandoId(null);
    }
  }

  const claseEtiqueta = "block text-xs font-medium text-slate-600";
  const claseInput = `mt-1 w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 disabled:cursor-not-allowed disabled:bg-slate-100 ${FOCO}`;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="titulo-modal-tarjeta"
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/50 p-4"
    >
      <div className="max-h-[90vh] w-full max-w-lg overflow-y-auto rounded-xl bg-white p-5 shadow-xl">
        <h3
          id="titulo-modal-tarjeta"
          className="text-lg font-semibold text-slate-900"
        >
          Tarjeta de oportunidad
        </h3>

        {error !== null ? (
          <div className="mt-3">
            <StateBanner tipo="error" mensaje={error} />
          </div>
        ) : null}

        <form onSubmit={(e) => void guardar(e)} className="mt-4">
          <div className="flex flex-col gap-3">
            <div>
              <label htmlFor="pipeline-ocid" className={claseEtiqueta}>
                Código del proceso (OCID)
              </label>
              <input
                id="pipeline-ocid"
                type="text"
                value={codigoProcesoVisible(tarjeta.ocid)}
                title={tarjeta.ocid}
                readOnly
                className={`${claseInput} font-mono`}
              />
            </div>
            <div>
              <label htmlFor="pipeline-titulo" className={claseEtiqueta}>
                Título
              </label>
              <input
                id="pipeline-titulo"
                type="text"
                required
                value={titulo}
                disabled={guardando}
                onChange={(e) => setTitulo(e.currentTarget.value)}
                className={claseInput}
              />
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label htmlFor="pipeline-monto" className={claseEtiqueta}>
                  Monto (USD)
                </label>
                <input
                  id="pipeline-monto"
                  type="text"
                  inputMode="decimal"
                  value={montoTexto}
                  disabled={guardando}
                  onChange={(e) => setMontoTexto(e.currentTarget.value)}
                  className={claseInput}
                />
              </div>
              <div>
                <label htmlFor="pipeline-columna" className={claseEtiqueta}>
                  Columna
                </label>
                <select
                  id="pipeline-columna"
                  value={columna}
                  disabled={guardando}
                  onChange={(e) => setColumna(e.currentTarget.value)}
                  className={claseInput}
                >
                  {COLUMNAS.map((col) => (
                    <option key={col.id} value={col.id}>
                      {col.titulo}
                    </option>
                  ))}
                </select>
              </div>
            </div>
            <div>
              <label htmlFor="pipeline-responsable" className={claseEtiqueta}>
                Responsable
              </label>
              <input
                id="pipeline-responsable"
                type="text"
                value={responsable}
                disabled={guardando}
                onChange={(e) => setResponsable(e.currentTarget.value)}
                className={claseInput}
              />
            </div>
            <div>
              <label htmlFor="pipeline-notas" className={claseEtiqueta}>
                Notas
              </label>
              <textarea
                id="pipeline-notas"
                rows={3}
                value={notas}
                disabled={guardando}
                onChange={(e) => setNotas(e.currentTarget.value)}
                className={claseInput}
              />
            </div>
          </div>

          <div className="mt-5 border-t border-slate-200 pt-4">
            <div className="flex items-center justify-between gap-3">
              <h4 className="text-sm font-semibold text-slate-900">
                Archivos adjuntos
              </h4>
              <button
                type="button"
                disabled={adjuntando || cargandoAdjuntos}
                onClick={() => void adjuntar()}
                className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
              >
                {adjuntando ? "Adjuntando…" : "Adjuntar archivo"}
              </button>
            </div>

            <div className="mt-3 flex flex-col gap-2">
              {errorAdjuntos !== null ? (
                <StateBanner tipo="error" mensaje={errorAdjuntos} />
              ) : null}
              {avisoAdjuntos !== null ? (
                <StateBanner
                  tipo={avisoAdjuntos.tipo}
                  mensaje={avisoAdjuntos.mensaje}
                />
              ) : null}
            </div>

            {cargandoAdjuntos ? (
              <p role="status" className="mt-3 text-sm text-slate-600">
                Cargando archivos…
              </p>
            ) : adjuntos.length === 0 ? (
              <p className="mt-3 text-sm text-slate-500">
                Sin archivos adjuntos.
              </p>
            ) : (
              <ul className="mt-2 divide-y divide-slate-100">
                {adjuntos.map((adj) => (
                  <li
                    key={adj.id}
                    className="flex flex-wrap items-center gap-2 py-2"
                  >
                    <span
                      title={adj.nombre_local}
                      className="min-w-0 flex-1 truncate text-sm text-slate-800"
                    >
                      {adj.nombre_local}
                    </span>
                    <span className="text-xs whitespace-nowrap text-slate-500">
                      {formatearTamano(adj.tamano)}
                    </span>
                    {confirmandoQuitarId === adj.id ? (
                      <>
                        <span className="text-xs text-slate-600">
                          ¿Quitar el archivo?
                        </span>
                        <button
                          type="button"
                          disabled={quitandoId === adj.id}
                          onClick={() => void quitar(adj.id)}
                          className={`text-xs font-semibold text-red-700 hover:underline disabled:cursor-not-allowed disabled:opacity-50 ${FOCO}`}
                        >
                          Sí
                        </button>
                        <button
                          type="button"
                          disabled={quitandoId === adj.id}
                          onClick={() => setConfirmandoQuitarId(null)}
                          className={`text-xs font-medium text-slate-600 hover:underline disabled:cursor-not-allowed disabled:opacity-50 ${FOCO}`}
                        >
                          No
                        </button>
                      </>
                    ) : (
                      <>
                        <button
                          type="button"
                          disabled={abriendoId === adj.id}
                          onClick={() => void abrir(adj.id)}
                          className={`text-xs font-semibold text-emerald-800 hover:underline disabled:cursor-not-allowed disabled:opacity-50 ${FOCO}`}
                        >
                          Abrir
                        </button>
                        <button
                          type="button"
                          disabled={quitandoId === adj.id}
                          onClick={() => setConfirmandoQuitarId(adj.id)}
                          className={`text-xs font-medium text-red-700 hover:underline disabled:cursor-not-allowed disabled:opacity-50 ${FOCO}`}
                        >
                          Quitar
                        </button>
                      </>
                    )}
                  </li>
                ))}
              </ul>
            )}
          </div>

          <div className="mt-5 flex justify-end gap-2">
            <button
              type="button"
              disabled={guardando}
              onClick={onVerFicha}
              className={`${CLASE_BOTON_SECUNDARIO} mr-auto ${FOCO}`}
            >
              Ver ficha completa
            </button>
            <button
              type="button"
              disabled={guardando}
              onClick={onClose}
              className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
            >
              Cancelar
            </button>
            <button
              type="submit"
              disabled={guardando}
              className={`${CLASE_BOTON_PRIMARIO} ${FOCO}`}
            >
              {guardando ? "Guardando…" : "Guardar"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
