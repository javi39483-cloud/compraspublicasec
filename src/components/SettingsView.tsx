import { useEffect, useRef, useState } from "react";
import {
  aCommandError,
  exportBackup,
  getCpcSettings,
  getInfoLocal,
  guardarIaRemota,
  iaRemotaPresenteIncompleta,
  importBackup,
  leerIaRemota,
  PRESETS_IA,
  probarIaRemota,
  reiniciarApp,
  seleccionarArchivoRespaldo,
  seleccionarDestinoRespaldo,
  setCpcSettings,
} from "../lib/api";
import { formatearFechaHora, formatearTamano } from "../lib/format";
import type {
  CommandError,
  CpcSettings,
  InfoLocal,
} from "../lib/types";
import { CLASE_BOTON_PRIMARIO, CLASE_BOTON_SECUNDARIO } from "./clases";
import { StateBanner, type TipoBanner } from "./StateBanner";

interface Aviso {
  tipo: TipoBanner;
  mensaje: string;
}

// Mismas opciones canónicas de intervalo que «Mis CPC y alertas».
const INTERVALOS_BASE: readonly { valor: number; etiqueta: string }[] = [
  { valor: 30, etiqueta: "30 minutos" },
  { valor: 60, etiqueta: "60 minutos" },
  { valor: 120, etiqueta: "120 minutos" },
  { valor: 240, etiqueta: "240 minutos" },
  { valor: 720, etiqueta: "12 horas" },
];

/** Nombre sugerido del respaldo: `compraspublicasec-respaldo-aaaammdd-hhmm.zip` (hora local). */
function nombreSugeridoRespaldo(): string {
  const ahora = new Date();
  const dos = (n: number): string => String(n).padStart(2, "0");
  const fecha = `${ahora.getFullYear()}${dos(ahora.getMonth() + 1)}${dos(ahora.getDate())}`;
  const hora = `${dos(ahora.getHours())}${dos(ahora.getMinutes())}`;
  return `compraspublicasec-respaldo-${fecha}-${hora}.zip`;
}

/**
 * Vista «Ajustes»: datos locales (carpeta, BD, conteos y tamaños), ajustes de
 * revisión automática (compartidos con «Mis CPC y alertas») y respaldo ZIP
 * (exportar; importar deja el respaldo listo para aplicarse al reiniciar).
 * Todos los textos se renderizan como texto React (nunca HTML).
 */
export function SettingsView() {
  const [info, setInfo] = useState<InfoLocal | null>(null);
  const [settings, setSettings] = useState<CpcSettings | null>(null);
  const [intervaloSel, setIntervaloSel] = useState(60);
  const [maxPaginasInput, setMaxPaginasInput] = useState("3");
  const [cargando, setCargando] = useState(false);
  const [guardandoAjustes, setGuardandoAjustes] = useState(false);
  const [respaldoOcupado, setRespaldoOcupado] = useState(false);
  const [validadoPendiente, setValidadoPendiente] = useState(false);
  const [error, setError] = useState<CommandError | string | null>(null);
  const [aviso, setAviso] = useState<Aviso | null>(null);
  // Configuración de IA remota (solo en este equipo).
  const [presetIa, setPresetIa] = useState("personalizado");
  const [iaBase, setIaBase] = useState("");
  const [iaClave, setIaClave] = useState("");
  const [iaModelo, setIaModelo] = useState("");
  const [iaGuardada, setIaGuardada] = useState(false);
  const [probandoIa, setProbandoIa] = useState(false);
  const [avisoIa, setAvisoIa] = useState<Aviso | null>(null);
  const [errorIa, setErrorIa] = useState<string | null>(null);
  // Guardia de un solo disparo para el efecto de montaje (StrictMode lo
  // ejecutaría dos veces en desarrollo).
  const autoRef = useRef(false);

  function aplicarSettings(s: CpcSettings): void {
    setSettings(s);
    setIntervaloSel(s.intervalo_minutos);
    setMaxPaginasInput(String(s.max_paginas));
  }

  /** Carga info local + ajustes. También es la acción de «Reintentar». */
  async function cargarInicial(): Promise<void> {
    setCargando(true);
    setError(null);
    try {
      const [infoRes, settingsRes] = await Promise.all([
        getInfoLocal(),
        getCpcSettings(),
      ]);
      setInfo(infoRes);
      aplicarSettings(settingsRes);
    } catch (e) {
      setError(
        aCommandError(e, "No se pudieron cargar los ajustes. Inténtalo de nuevo."),
      );
    } finally {
      setCargando(false);
    }
  }

  useEffect(() => {
    if (autoRef.current) return;
    autoRef.current = true;
    void cargarInicial();
    // Solo al montar: las siguientes cargas son acciones explícitas.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Carga la configuración de IA remota guardada (solo al montar).
  useEffect(() => {
    const guardada = leerIaRemota();
    if (guardada !== null) {
      setIaBase(guardada.base_url);
      setIaClave(guardada.api_key);
      setIaModelo(guardada.modelo);
      setIaGuardada(true);
    }
  }, []);

  function elegirPresetIa(id: string): void {
    setPresetIa(id);
    const preset = PRESETS_IA.find((p) => p.id === id);
    if (preset !== undefined && preset.id !== "personalizado") {
      setIaBase(preset.baseUrl);
      setIaModelo(preset.modeloSugerido);
    }
  }

  function configIaActual() {
    return {
      base_url: iaBase.trim(),
      api_key: iaClave.trim(),
      modelo: iaModelo.trim(),
    };
  }

  function guardarConfigIa(): void {
    const cfg = configIaActual();
    if (cfg.base_url === "" || cfg.api_key === "" || cfg.modelo === "") {
      setErrorIa("Completa la URL base, la clave y el modelo.");
      setAvisoIa(null);
      return;
    }
    guardarIaRemota(cfg);
    setIaGuardada(true);
    setErrorIa(null);
    setAvisoIa({
      tipo: "exito",
      mensaje: "Configuración de IA remota guardada en este equipo.",
    });
  }

  function quitarConfigIa(): void {
    guardarIaRemota(null);
    setIaBase("");
    setIaClave("");
    setIaModelo("");
    setPresetIa("personalizado");
    setIaGuardada(false);
    setErrorIa(null);
    setAvisoIa({ tipo: "info", mensaje: "Configuración de IA remota eliminada." });
  }

  async function probarConfigIa(): Promise<void> {
    if (probandoIa) return;
    setProbandoIa(true);
    setErrorIa(null);
    setAvisoIa(null);
    try {
      const mensaje = await probarIaRemota(configIaActual());
      setAvisoIa({ tipo: "exito", mensaje });
    } catch (err) {
      setErrorIa(
        aCommandError(
          err,
          "No se pudo contactar la API de IA configurada. Revisa la clave, la URL y el modelo en Ajustes.",
        ).mensaje,
      );
    } finally {
      setProbandoIa(false);
    }
  }

  async function guardarAjustes(): Promise<void> {
    // Misma validación local que «Mis CPC y alertas»: vacío, no entero o
    // fuera de 1..10 → error local SIN llamar al backend.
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
    setGuardandoAjustes(true);
    setError(null);
    try {
      const res = await setCpcSettings({
        maxPaginas,
        intervaloMinutos: intervaloSel,
      });
      aplicarSettings(res);
      setAviso({ tipo: "exito", mensaje: "Ajustes guardados." });
    } catch (err) {
      setError(
        aCommandError(err, "No se pudieron guardar los ajustes. Inténtalo de nuevo."),
      );
    } finally {
      setGuardandoAjustes(false);
    }
  }

  async function exportarRespaldo(): Promise<void> {
    setError(null);
    setRespaldoOcupado(true);
    try {
      const destino = await seleccionarDestinoRespaldo(nombreSugeridoRespaldo());
      if (destino === null) return; // Cancelado: silencio.
      const outcome = await exportBackup(destino);
      const incluidos =
        outcome.adjuntos_incluidos === 1
          ? "1 adjunto incluido"
          : `${outcome.adjuntos_incluidos} adjuntos incluidos`;
      setAviso({
        tipo: "exito",
        mensaje:
          outcome.adjuntos_omitidos > 0
            ? `Respaldo guardado: ${incluidos} · ${outcome.adjuntos_omitidos} omitidos (no se pudieron incluir).`
            : `Respaldo guardado: ${incluidos}.`,
      });
    } catch (err) {
      setError(
        aCommandError(err, "No se pudo guardar el respaldo. Inténtalo de nuevo."),
      );
    } finally {
      setRespaldoOcupado(false);
    }
  }

  async function importarRespaldo(): Promise<void> {
    setError(null);
    setRespaldoOcupado(true);
    try {
      const rutaZip = await seleccionarArchivoRespaldo();
      if (rutaZip === null) return; // Cancelado: silencio.
      await importBackup(rutaZip);
      setValidadoPendiente(true);
      setAviso({
        tipo: "exito",
        mensaje:
          "Respaldo válido. Se aplicará al reiniciar la app; tu información actual quedará guardada como copia previa.",
      });
    } catch (err) {
      setError(aCommandError(err, "No se pudo importar el respaldo."));
    } finally {
      setRespaldoOcupado(false);
    }
  }

  async function reiniciarAhora(): Promise<void> {
    try {
      // Nunca retorna si la app reinicia; si retorna o rechaza, se avisa.
      await reiniciarApp();
      setError("No se pudo reiniciar la app. Ciérrala y ábrela de nuevo.");
    } catch (err) {
      setError(
        aCommandError(err, "No se pudo reiniciar la app. Ciérrala y ábrela de nuevo."),
      );
    }
  }

  const mensajeError =
    error === null ? null : typeof error === "string" ? error : error.mensaje;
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
    "mt-1 rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-emerald-800 disabled:cursor-not-allowed disabled:bg-slate-100";
  const claseFoco =
    "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-emerald-800";
  const claseBotonPrimario = `${CLASE_BOTON_PRIMARIO} ${claseFoco}`;
  const claseBotonSecundario = `${CLASE_BOTON_SECUNDARIO} ${claseFoco}`;
  const claseTarjeta =
    "rounded-lg border border-slate-200 px-5 py-4";
  const claseTituloTarjeta = "text-base font-semibold text-slate-900";

  return (
    <section className="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <div className="px-6 pt-5">
        <h2 className="text-xl font-semibold text-slate-900">Ajustes</h2>
        <p className="mt-1 text-sm text-slate-600">
          Información de esta app en tu computadora, revisión automática y
          respaldo de tus datos.
        </p>
      </div>

      <div className="flex flex-col gap-3 px-6 pt-4">
        {cargando ? (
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
            accionDeshabilitada={cargando || guardandoAjustes || respaldoOcupado}
          />
        ) : null}

        {aviso !== null ? (
          <StateBanner tipo={aviso.tipo} mensaje={aviso.mensaje} />
        ) : null}
      </div>

      <div className="flex flex-col gap-5 px-6 py-5">
        <section aria-labelledby="datos-locales-titulo" className={claseTarjeta}>
          <h3 id="datos-locales-titulo" className={claseTituloTarjeta}>
            Datos locales
          </h3>
          {info === null ? (
            <p className="mt-2 text-sm text-slate-600">
              {cargando ? "Cargando…" : "Sin datos por mostrar."}
            </p>
          ) : (
            <dl className="mt-3 flex flex-col gap-2 text-sm">
              <div>
                <dt className="text-xs font-medium text-slate-600">
                  Carpeta de datos
                </dt>
                <dd className="font-mono text-sm break-all text-slate-900">
                  {info.app_data}
                </dd>
              </div>
              <div>
                <dt className="text-xs font-medium text-slate-600">
                  Base de datos
                </dt>
                <dd className="font-mono text-sm break-all text-slate-900">
                  {info.ruta_bd} ({formatearTamano(info.tamano_bd_bytes)})
                </dd>
              </div>
              <div>
                <dt className="text-xs font-medium text-slate-600">Tarjetas</dt>
                <dd className="text-slate-900">{info.tarjetas}</dd>
              </div>
              <div>
                <dt className="text-xs font-medium text-slate-600">Adjuntos</dt>
                <dd className="text-slate-900">
                  {info.adjuntos} ({formatearTamano(info.tamano_adjuntos_bytes)})
                </dd>
              </div>
            </dl>
          )}
        </section>

        <section
          aria-labelledby="revision-automatica-titulo"
          className={claseTarjeta}
        >
          <h3 id="revision-automatica-titulo" className={claseTituloTarjeta}>
            Revisión automática
          </h3>
          <p className="mt-1 text-sm text-slate-600">
            Estos ajustes se comparten con la vista «Mis CPC y alertas».
          </p>
          <div className="mt-3 flex flex-wrap items-end gap-3">
            <div>
              <label htmlFor="ajustes-intervalo" className={claseEtiqueta}>
                Revisar automáticamente cada
              </label>
              <select
                id="ajustes-intervalo"
                value={intervaloSel}
                disabled={cargando || guardandoAjustes}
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
              <label htmlFor="ajustes-max-paginas" className={claseEtiqueta}>
                Páginas por revisión
              </label>
              <input
                id="ajustes-max-paginas"
                type="number"
                min={1}
                max={10}
                step={1}
                value={maxPaginasInput}
                disabled={cargando || guardandoAjustes}
                onChange={(e) => setMaxPaginasInput(e.currentTarget.value)}
                className={`${claseInput} w-24`}
              />
            </div>
            <button
              type="button"
              disabled={guardandoAjustes || cargando || settings === null}
              onClick={() => void guardarAjustes()}
              className={claseBotonSecundario}
            >
              Guardar ajustes
            </button>
          </div>
          <p className="mt-2 text-sm text-slate-600">{ultimaTexto}</p>
        </section>

        <section
          aria-labelledby="ia-remota-titulo"
          className={claseTarjeta}
        >
          <h3 id="ia-remota-titulo" className={claseTituloTarjeta}>
            Inteligencia artificial (API en la nube)
          </h3>
          <p className="mt-1 text-sm text-slate-600">
            {iaGuardada
              ? `Modo actual: API remota (${iaModelo.trim() || "sin modelo"}).`
              : "Sin API remota: Ollama local / extractivo."}{" "}
            La clave solo se guarda en este equipo (no entra al respaldo);
            al usarla, el texto del documento sale hacia ese proveedor.
            Sin API remota se usa Ollama local o el análisis extractivo.
          </p>
          {iaRemotaPresenteIncompleta() && !iaGuardada ? (
            <div className="mt-3">
              <StateBanner
                tipo="aviso"
                mensaje="Configuración de API incompleta: revisa URL, clave y modelo."
              />
            </div>
          ) : null}
          {errorIa !== null ? (
            <div className="mt-3">
              <StateBanner tipo="error" mensaje={errorIa} />
            </div>
          ) : null}
          {avisoIa !== null ? (
            <div className="mt-3">
              <StateBanner tipo={avisoIa.tipo} mensaje={avisoIa.mensaje} />
            </div>
          ) : null}
          <div className="mt-3 grid gap-3 sm:grid-cols-2">
            <div>
              <label htmlFor="ia-preset" className={claseEtiqueta}>
                Proveedor
              </label>
              <select
                id="ia-preset"
                value={presetIa}
                disabled={probandoIa}
                onChange={(e) => elegirPresetIa(e.currentTarget.value)}
                className={claseInput}
              >
                {PRESETS_IA.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.etiqueta}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label htmlFor="ia-modelo" className={claseEtiqueta}>
                Modelo
              </label>
              <input
                id="ia-modelo"
                type="text"
                value={iaModelo}
                disabled={probandoIa}
                placeholder={
                  PRESETS_IA.find((p) => p.id === presetIa)
                    ?.modeloSugerido || "Ej.: gpt-4o-mini"
                }
                onChange={(e) => setIaModelo(e.currentTarget.value)}
                className={claseInput}
              />
            </div>
            <div className="sm:col-span-2">
              <label htmlFor="ia-base" className={claseEtiqueta}>
                URL base (compatible con OpenAI, https)
              </label>
              <input
                id="ia-base"
                type="text"
                value={iaBase}
                disabled={probandoIa}
                placeholder="https://api.openai.com/v1"
                onChange={(e) => setIaBase(e.currentTarget.value)}
                className={claseInput}
              />
            </div>
            <div className="sm:col-span-2">
              <label htmlFor="ia-clave" className={claseEtiqueta}>
                Clave de API
              </label>
              <input
                id="ia-clave"
                type="password"
                autoComplete="off"
                value={iaClave}
                disabled={probandoIa}
                placeholder="sk-…"
                onChange={(e) => setIaClave(e.currentTarget.value)}
                className={claseInput}
              />
            </div>
          </div>
          <div className="mt-3 flex flex-wrap gap-2">
            <button
              type="button"
              disabled={probandoIa}
              onClick={guardarConfigIa}
              className={claseBotonPrimario}
            >
              Guardar configuración
            </button>
            <button
              type="button"
              disabled={probandoIa}
              onClick={() => void probarConfigIa()}
              className={claseBotonSecundario}
            >
              {probandoIa ? "Probando…" : "Probar conexión"}
            </button>
            <button
              type="button"
              disabled={probandoIa}
              onClick={quitarConfigIa}
              className={claseBotonSecundario}
            >
              Quitar
            </button>
          </div>
        </section>

        <section aria-labelledby="respaldo-titulo" className={claseTarjeta}>
          <h3 id="respaldo-titulo" className={claseTituloTarjeta}>
            Respaldo
          </h3>
          <p className="mt-1 text-sm text-slate-600">
            El respaldo es un archivo ZIP con tu base de datos local y tus
            archivos adjuntos. Restaurar un respaldo reemplaza toda tu
            información actual; la app conserva antes una copia de tu base y
            tus adjuntos actuales, por si necesitas volver atrás.
          </p>
          <div className="mt-3 flex flex-wrap items-center gap-3">
            <button
              type="button"
              disabled={respaldoOcupado}
              onClick={() => void exportarRespaldo()}
              className={claseBotonPrimario}
            >
              {respaldoOcupado ? "Trabajando…" : "Exportar respaldo"}
            </button>
            <button
              type="button"
              disabled={respaldoOcupado}
              onClick={() => void importarRespaldo()}
              className={claseBotonSecundario}
            >
              Importar respaldo…
            </button>
            {validadoPendiente ? (
              <button
                type="button"
                disabled={respaldoOcupado}
                onClick={() => void reiniciarAhora()}
                className={claseBotonPrimario}
              >
                Reiniciar la app ahora
              </button>
            ) : null}
          </div>
          {respaldoOcupado ? (
            <p role="status" className="mt-2 text-sm text-slate-600">
              Trabajando con el respaldo…
            </p>
          ) : null}
        </section>
      </div>
    </section>
  );
}
