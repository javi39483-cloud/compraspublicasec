import { useEffect, useRef, useState, type FormEvent } from "react";
import { useTauriCommand } from "../lib/useTauriCommand";
import {
  aCommandError,
  addCpc,
  checkAlerts,
  getCpcSettings,
  listAlerts,
  listCpcs,
  markAlertRead,
  markAllAlertsRead,
  notificarNovedades,
  removeCpc,
  setCpcSettings,
} from "../lib/api";
import { codigoProcesoVisible, formatearFechaHora } from "../lib/format";
import type {
  Alert,
  CommandError,
  CpcSettings,
  OutcomeRevision,
} from "../lib/types";
import {
  CLASE_BOTON_PRIMARIO,
  CLASE_BOTON_SECUNDARIO,
} from "./clases";
import { StateBanner, type TipoBanner } from "./StateBanner";

interface Aviso {
  tipo: TipoBanner;
  mensaje: string;
}

const INTERVALOS_BASE: readonly { valor: number; etiqueta: string }[] = [
  { valor: 30, etiqueta: "30 minutos" },
  { valor: 60, etiqueta: "60 minutos" },
  { valor: 120, etiqueta: "120 minutos" },
  { valor: 240, etiqueta: "240 minutos" },
  { valor: 720, etiqueta: "12 horas" },
];

/**
 * ¿Toca revisar automáticamente al abrir? Sí si nunca se revisó, si la
 * marca guardada no se puede interpretar como fecha, o si ya pasó el
 * intervalo configurado desde la última revisión.
 */
function necesitaRevision(s: CpcSettings): boolean {
  if (s.ultima_revision === null) return true;
  const marca = Date.parse(s.ultima_revision);
  if (Number.isNaN(marca)) return true;
  return Date.now() - marca > s.intervalo_minutos * 60_000;
}

/**
 * Vista «Mis CPC y alertas»: CRUD de CPC del usuario, ajustes de revisión,
 * revisión manual/automática de novedades y lista de alertas locales.
 * Todos los textos remotos se renderizan como texto (nunca HTML).
 */
export function CpcAlertsView() {
  const [cpcs, setCpcs] = useState<string[]>([]);
  const [alerts, setAlerts] = useState<Alert[]>([]);
  const [settings, setSettings] = useState<CpcSettings | null>(null);
  const [nuevoCpc, setNuevoCpc] = useState("");
  const [cargandoLista, setCargandoLista] = useState(false);
  const [revisando, setRevisando] = useState(false);
  const [guardandoAjustes, setGuardandoAjustes] = useState(false);
  const [error, setError] = useState<CommandError | string | null>(null);
  const [aviso, setAviso] = useState<Aviso | null>(null);
  const [ultimaRevision, setUltimaRevision] =
    useState<OutcomeRevision | null>(null);
  const [intervaloSel, setIntervaloSel] = useState(60);
  const [maxPaginasInput, setMaxPaginasInput] = useState("3");
  // Vuelos en curso por acción CRUD: deshabilitan sus propios botones
  // mientras la mutación (y su recarga) están en curso.
  const [agregandoCpc, setAgregandoCpc] = useState(false);
  const [cpcEliminando, setCpcEliminando] = useState<string | null>(null);
  const [alertaMarcando, setAlertaMarcando] = useState<number | null>(null);
  const [marcandoTodas, setMarcandoTodas] = useState(false);
  // Guardia de un solo disparo para el efecto de montaje (StrictMode lo
  // ejecutaría dos veces en desarrollo).
  const autoRef = useRef(false);

  function aplicarSettings(s: CpcSettings): void {
    setSettings(s);
    setIntervaloSel(s.intervalo_minutos);
    setMaxPaginasInput(String(s.max_paginas));
  }

  /** Ejecuta una revisión (manual o automática) y refleja su outcome. */
  async function ejecutarRevision(): Promise<void> {
    setRevisando(true);
    setError(null);
    setAviso(null);
    try {
      // Usar hook para el comando principal de revisión
      const outcome = await ejecutar(checkAlerts());
      setUltimaRevision(outcome);
      let recargaFallo = false;
      try {
        const [alertsRes, settingsRes] = await Promise.all([
          listAlerts(),
          getCpcSettings(),
        ]);
        setAlerts(alertsRes);
        aplicarSettings(settingsRes);
      } catch (e) {
        recargaFallo = true;
        setError(
          aCommandError(
            e,
            "La revisión terminó, pero no se pudieron recargar las novedades.",
          ),
        );
      }

      // Aviso según el outcome (la notificación al SO va siempre que haya
      // novedades, aunque la recarga haya fallado). Si la recarga falló ya
      // hay banner de error: NO se muestra también el aviso de outcome.
      // Outcome puede ser null si el comando falló; manejar null para TS.
      let avisoOutcome: Aviso = {
        tipo: "info",
        mensaje: "Sin novedades nuevas por ahora.",
      };
      if (outcome !== null) {
        // Outcome es válido, mostrar aviso según el resultado
        if (outcome.motivo === "sin_cpc") {
          avisoOutcome = {
            tipo: "info",
            mensaje: "Agrega tus códigos CPC para activar las alertas.",
          };
        } else if (outcome.detenido_por !== null) {
          // Parcial: manda el aviso de detención; si algo se encontró, igual
          // se notifica al SO.
          if (outcome.nuevas > 0) void notificarNovedades(outcome.nuevas);
          avisoOutcome = {
            tipo: "aviso",
            mensaje:
              "Revisión parcial: el SERCOP limitó o falló durante la revisión (se guardó lo encontrado hasta ahí). Intenta más tarde.",
          };
        } else if (outcome.nuevas > 0) {
          avisoOutcome = {
            tipo: "exito",
            mensaje: `${outcome.nuevas} ${outcome.nuevas === 1 ? "contrato nuevo coincide" : "contratos nuevos coinciden"} con tus CPC.`,
          };
          void notificarNovedades(outcome.nuevas);
        }
        // El else del info ya está cubierto por la inicialización arriba
      }
      // Si outcome es null, usamos el aviso por defecto (error del hook ya se muestra)
      if (!recargaFallo) {
        setAviso(avisoOutcome);
      }
    } catch (e) {
      // Fallback: si el hook falló, mostrar error genérico
      setError(
        aCommandError(e, "No se pudo revisar las novedades. Inténtalo de nuevo."),
      );
    } finally {
      setRevisando(false);
    }
  }

  /**
   * Carga inicial (CPC + alertas + ajustes) y, si corresponde, dispara la
   * revisión automática. También es la acción de «Reintentar» ante un
   * error de carga.
   */
  async function cargarInicial(): Promise<void> {
    setCargandoLista(true);
    setError(null);
    let cpcsRes: string[] = [];
    let settingsRes: CpcSettings | null = null;
    try {
      const [c, a, s] = await Promise.all([
        listCpcs(),
        listAlerts(),
        getCpcSettings(),
      ]);
      cpcsRes = c;
      settingsRes = s;
      setCpcs(c);
      setAlerts(a);
      aplicarSettings(s);
    } catch (e) {
      setError(
        aCommandError(
          e,
          "No se pudieron cargar tus CPC y alertas. Inténtalo de nuevo.",
        ),
      );
      return;
    } finally {
      setCargandoLista(false);
    }

    if (cpcsRes.length > 0 && settingsRes !== null && necesitaRevision(settingsRes)) {
      await ejecutarRevision();
    }
  }

  useEffect(() => {
    if (autoRef.current) return;
    autoRef.current = true;
    void cargarInicial();
    // Solo al montar: las siguientes cargas son acciones explícitas.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /**
   * Recarga tras una mutación YA aplicada: si la recarga falla, el aviso no
   * culpa a la mutación (que sí ocurrió), solo avisa que la lista quedó
   * sin refrescar. Devuelve true si la recarga aplicó.
   */
  async function recargarTrasMutacion<T>(
    recargar: () => Promise<T>,
    aplicar: (valor: T) => void,
  ): Promise<boolean> {
    // Usar hook para manejar loading/error del comando de recarga
    const resultado = await ejecutar(recargar());
    if (resultado !== null) {
      aplicar(resultado);
      return true;
    }
    // Hook ya mostró error; aviso adicional si la recarga de lista falló
    setAviso({
      tipo: "aviso",
      mensaje: "La acción se aplicó, pero no se pudo refrescar la lista.",
    });
    return false;
  }

  const { ejecutar } = useTauriCommand();

  async function agregarCpc(e: FormEvent<HTMLFormElement>): Promise<void> {
    e.preventDefault();
    const limpio = nuevoCpc.trim();
    if (!/^(?:\d{5}|\d{9})$/.test(limpio)) {
      setError("El CPC debe tener 5 o 9 dígitos.");
      return;
    }
    setError(null);
    setAgregandoCpc(true);
    try {
      // Usar hook para manejar loading/error del comando Tauri
      // Nuevo patrón: pasar mensaje personalizado opcional al hook
      const resultado = await ejecutar(addCpc(limpio), "No se pudo agregar el CPC. Inténtalo de nuevo.");
      setNuevoCpc("");
      if (resultado !== null) await recargarTrasMutacion(listCpcs, setCpcs);
    } catch (err) {
      // Fallback: si el hook falló (aunque debería capturarse en el try/catch del hook)
      setError(aCommandError(err, "No se pudo agregar el CPC. Inténtalo de nuevo."));
    } finally {
      setAgregandoCpc(false);
    }
  }

  // useTauriCommand llamado al inicio del componente (línea 224)
  // 'ejecutar' está disponible en todo el componente

  async function eliminarCpc(cpc: string): Promise<void> {
    setError(null);
    setCpcEliminando(cpc);
    try {
      const resultado = await ejecutar(removeCpc(cpc));
      if (resultado !== null) await recargarTrasMutacion(listCpcs, setCpcs);
    } catch (err) {
      setError(aCommandError(err, "No se pudo eliminar el CPC. Inténtalo de nuevo."));
    } finally {
      setCpcEliminando(null);
    }
  }

  async function guardarAjustes(): Promise<void> {
    const textoPaginas = maxPaginasInput.trim();
    const maxPaginas = Number(textoPaginas);
    if (
      textoPaginas === "" ||
      !Number.isInteger(maxPaginas) ||
      maxPaginas < 1 ||
      maxPaginas > 10
    ) {
      setError("Revisa el número de páginas por revisión (un entero entre 1 y 10).");
      return;
    }
    setError(null);
    setGuardandoAjustes(true);
    try {
      const res = await ejecutar(setCpcSettings({
        maxPaginas,
        intervaloMinutos: intervaloSel,
      }));
      if (res !== null) {
        aplicarSettings(res);
        setAviso({ tipo: "exito", mensaje: "Ajustes guardados." });
      }
    } catch (err) {
      // Hook ya manejo error, pero añadimos contexto específico
      setError(aCommandError(err, "No se pudieron guardar los ajustes. Inténtalo de nuevo."));
    } finally {
      setGuardandoAjustes(false);
    }
  }

  async function marcarLeida(id: number): Promise<void> {
    setError(null);
    setAlertaMarcando(id);
    try {
      const resultado = await ejecutar(markAlertRead(id));
      if (resultado !== null) await recargarTrasMutacion(listAlerts, setAlerts);
    } catch (err) {
      setError(aCommandError(err, "No se pudo marcar la alerta como leída."));
    } finally {
      setAlertaMarcando(null);
    }
  }

  async function marcarTodasLeidas(): Promise<void> {
    setError(null);
    setMarcandoTodas(true);
    try {
      const resultado = await ejecutar(markAllAlertsRead());
      if (resultado !== null) await recargarTrasMutacion(listAlerts, setAlerts);
    } catch (err) {
      setError(aCommandError(err, "No se pudieron marcar las alertas como leídas."));
    } finally {
      setMarcandoTodas(false);
    }
  }

  const mensajeError =
    error === null ? null : typeof error === "string" ? error : error.mensaje;
  const haySinLeer = alerts.some((a) => !a.leida);
  const ultimaTexto =
    settings?.ultima_revision != null
      ? `Última revisión: ${formatearFechaHora(settings.ultima_revision)}`
      : "Aún no se ha revisado.";

  // Opciones del intervalo: las cinco canónicas + la vigente si el backend
  // guardó un valor fuera de la lista (el select controlado no debe quedar
  // con un valor sin opción).
  const opcionesIntervalo =
    settings !== null &&
    !INTERVALOS_BASE.some((o) => o.valor === settings.intervalo_minutos)
      ? [
          ...INTERVALOS_BASE,
          {
            valor: settings.intervalo_minutos,
            etiqueta: `${settings.intervalo_minutos} minutos`,
          },
        ]
      : INTERVALOS_BASE;

  const claseEtiqueta = "block text-xs font-medium text-slate-600";
  const claseInput =
    "mt-1 rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 disabled:cursor-not-allowed disabled:bg-slate-100";
  const claseBotonPrimario = CLASE_BOTON_PRIMARIO;
  const claseBotonSecundario = CLASE_BOTON_SECUNDARIO;

  return (
    <section className="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <div className="px-6 pt-5">
        <h2 className="text-xl font-semibold text-slate-900">Mis CPC y alertas</h2>
        <p className="mt-1 text-sm text-slate-600">
          Sigue códigos CPC y revisa si aparecen contratos nuevos que coincidan.
          Los procesos de ínfima cuantía nunca generan avisos.
        </p>
      </div>

      <div className="flex flex-col gap-3 px-6 pt-4">
        {cargandoLista ? (
          <p role="status" className="text-sm text-slate-600">
            Cargando…
          </p>
        ) : null}

        {mensajeError !== null ? (
          <StateBanner
            tipo="error"
            mensaje={mensajeError}
            accionLabel="Reintentar"
            onAccion={() => void cargarInicial()}
            accionDeshabilitada={cargandoLista || revisando}
          />
        ) : null}

        {aviso !== null ? (
          <StateBanner tipo={aviso.tipo} mensaje={aviso.mensaje} />
        ) : null}
      </div>

      <div className="px-6 pt-5">
        <h3 className="text-base font-semibold text-slate-900">Mis códigos CPC</h3>
        <form
          onSubmit={(e) => void agregarCpc(e)}
          className="mt-3 flex flex-wrap items-end gap-2"
        >
          <div>
            <label htmlFor="nuevo-cpc" className={claseEtiqueta}>
              Nuevo código CPC
            </label>
            <input
              id="nuevo-cpc"
              type="text"
              inputMode="numeric"
              maxLength={9}
              value={nuevoCpc}
              disabled={cargandoLista || revisando || agregandoCpc}
              onChange={(e) => setNuevoCpc(e.currentTarget.value)}
              className={`${claseInput} w-44 font-mono`}
            />
          </div>
          <button
            type="submit"
            disabled={cargandoLista || revisando || agregandoCpc}
            className={claseBotonPrimario}
          >
            Agregar
          </button>
        </form>
        <p className="mt-1 text-xs text-slate-500">
          5 dígitos = categoría completa; 9 dígitos = un producto específico.
        </p>

        {cpcs.length === 0 && !cargandoLista ? (
          <div className="mt-3">
            <StateBanner
              tipo="info"
              mensaje="Agrega tus códigos CPC para recibir avisos de contratos que coincidan."
            />
          </div>
        ) : (
          <ul className="mt-3 flex flex-wrap gap-2">
            {cpcs.map((cpc) => (
              <li
                key={cpc}
                className="flex items-center gap-2 rounded-full border border-slate-300 bg-slate-50 py-1 pr-2 pl-3"
              >
                <span className="font-mono text-sm text-slate-900">{cpc}</span>
                <button
                  type="button"
                  aria-label={`Eliminar CPC ${cpc}`}
                  disabled={revisando || cargandoLista || cpcEliminando !== null}
                  onClick={() => void eliminarCpc(cpc)}
                  className="text-xs font-medium text-slate-600 hover:text-slate-900 disabled:cursor-not-allowed disabled:opacity-50"
                >
                  Eliminar
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>

      <div className="px-6 pt-6">
        <h3 className="text-base font-semibold text-slate-900">
          Revisión de novedades
        </h3>
        <div className="mt-3 flex flex-wrap items-end gap-3">
          <div>
            <label htmlFor="intervalo-revision" className={claseEtiqueta}>
              Revisar automáticamente cada
            </label>
            <select
              id="intervalo-revision"
              value={intervaloSel}
              disabled={cargandoLista || revisando || guardandoAjustes}
              onChange={(e) => setIntervaloSel(Number(e.currentTarget.value))}
              className={claseInput}
            >
              {opcionesIntervalo.map((o) => (
                <option key={o.valor} value={o.valor}>
                  {o.etiqueta}
                </option>
              ))}
            </select>
          </div>
          <div>
            <label htmlFor="max-paginas" className={claseEtiqueta}>
              Páginas por revisión
            </label>
            <input
              id="max-paginas"
              type="number"
              min={1}
              max={10}
              step={1}
              value={maxPaginasInput}
              disabled={cargandoLista || revisando || guardandoAjustes}
              onChange={(e) => setMaxPaginasInput(e.currentTarget.value)}
              className={`${claseInput} w-24`}
            />
          </div>
          <button
            type="button"
            disabled={
              guardandoAjustes || revisando || cargandoLista || settings === null
            }
            onClick={() => void guardarAjustes()}
            className={claseBotonSecundario}
          >
            Guardar ajustes
          </button>
          <button
            type="button"
            disabled={
              revisando || cargandoLista || cpcs.length === 0 || settings === null
            }
            onClick={() => void ejecutarRevision()}
            className={claseBotonPrimario}
          >
            Revisar novedades ahora
          </button>
        </div>
        <p className="mt-2 text-sm text-slate-600">{ultimaTexto}</p>
        {ultimaRevision !== null ? (
          <p className="mt-1 text-xs text-slate-500">
            Revisión: {ultimaRevision.revisados} procesos examinados,{" "}
            {ultimaRevision.nuevas}{" "}
            {ultimaRevision.nuevas === 1 ? "alerta nueva" : "alertas nuevas"}
            {ultimaRevision.detenido_por === "RATE_LIMIT"
              ? " — detenida por límite del SERCOP (429), se reintentará en la próxima revisión"
              : ultimaRevision.detenido_por !== null
                ? ` — detenida (${ultimaRevision.detenido_por})`
                : ""}
            .
          </p>
        ) : null}
        {revisando ? (
          <p role="status" className="mt-1 text-sm text-slate-600">
            Revisando contratos en el SERCOP… Si el SERCOP limita las
            solicitudes, la revisión se detiene y se guarda lo encontrado.
          </p>
        ) : null}
      </div>

      <div className="px-6 py-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h3 className="text-base font-semibold text-slate-900">Novedades</h3>
          <button
            type="button"
            disabled={
              !haySinLeer ||
              revisando ||
              cargandoLista ||
              marcandoTodas ||
              alertaMarcando !== null
            }
            onClick={() => void marcarTodasLeidas()}
            className={claseBotonSecundario}
          >
            Marcar todas leídas
          </button>
        </div>

        {alerts.length === 0 && !cargandoLista ? (
          <div className="mt-3">
            <StateBanner
              tipo="info"
              mensaje={
                cpcs.length > 0
                  ? "Todavía no hay novedades. Pulsa «Revisar novedades ahora»."
                  : "Todavía no hay novedades."
              }
            />
          </div>
        ) : (
          <ul className="mt-3 divide-y divide-slate-100 overflow-hidden rounded-lg border border-slate-200">
            {alerts.map((alert) => (
              <li
                key={alert.id}
                className="flex flex-wrap items-center gap-3 px-4 py-3"
              >
                {!alert.leida ? (
                  <span
                    role="img"
                    aria-label="sin leer"
                    className="h-2 w-2 shrink-0 rounded-full bg-emerald-500"
                  />
                ) : null}
                <span
                  title={alert.ocid}
                  className={`min-w-0 flex-1 truncate font-mono text-xs ${
                    alert.leida
                      ? "text-slate-700"
                      : "font-semibold text-slate-900"
                  }`}
                >
                  {codigoProcesoVisible(alert.ocid)}
                </span>
                <span className="rounded bg-slate-100 px-2 py-0.5 font-mono text-xs text-slate-800">
                  {alert.cpc}
                </span>
                <span className="text-xs text-slate-500">
                  {formatearFechaHora(alert.creada_en)}
                </span>
                {!alert.leida ? (
                  <button
                    type="button"
                    disabled={
                      revisando || alertaMarcando !== null || marcandoTodas
                    }
                    onClick={() => void marcarLeida(alert.id)}
                    className="text-xs font-medium text-emerald-800 hover:underline disabled:cursor-not-allowed disabled:opacity-50"
                  >
                    Marcar leída
                  </button>
                ) : null}
              </li>
            ))}
          </ul>
        )}
      </div>
    </section>
  );
}
