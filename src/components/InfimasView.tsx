import { useEffect, useMemo, useRef, useState } from "react";
import {
  aCommandError,
  listFavorites,
  searchProcesses,
  toggleFavorite,
} from "../lib/api";
import {
  TIPOS_PROCESO,
  codigoProcesoVisible,
  etiquetaTipoProceso,
  formatearFecha,
  formatearFechaHora,
  formatearUSD,
} from "../lib/format";
import {
  cantonesDe,
  construirParams,
  filtrarInfimas,
  hayFiltrosCliente,
  isoLocalDiasAtras,
  ordenarInfimas,
  provinciasDe,
  type FiltrosInfimas,
  type OrdenInfimas,
} from "../lib/searchFilters";
import type {
  CommandError,
  Favorite,
  ProcesoResumen,
  SearchOutcome,
  SearchParams,
} from "../lib/types";
import { CLASE_BOTON_PRIMARIO, CLASE_BOTON_SECUNDARIO } from "./clases";
import { ContractDetail } from "./ContractDetail";
import { StateBanner } from "./StateBanner";

const ANO_ACTUAL = new Date().getFullYear();
const ANOS: readonly number[] = Array.from(
  { length: ANO_ACTUAL - 2015 + 1 },
  (_, i) => ANO_ACTUAL - i,
);

type Modo = "todos" | "favoritos";

/** Resumen sintético desde el snapshot de un favorito (el detalle real se pide por OCID). */
function resumenDesdeFavorito(f: Favorite): ProcesoResumen {
  return {
    ocid: f.ocid,
    titulo: f.titulo,
    entidad: f.entidad,
    metodo: null,
    tipo_proceso: f.tipo_proceso,
    proveedor: null,
    fecha: f.fecha,
    provincia: null,
    canton: null,
    monto_usd: f.monto_usd,
    estado: null,
    fecha_fin: null,
    cpc_codes: [],
  };
}

interface InfimasViewProps {
  /** Navega a Revisar con el proceso (ficha completa → Analizar con IA). */
  onAnalizarProceso?: (ocid: string) => void;
}

/**
 * Vista Ínfimas: réplica de la búsqueda de ínfimas de contratación directa
 * con la API oficial de datos abiertos del SERCOP (método `direct` siempre).
 * Tipo/texto/entidad/método/año se consultan al SERCOP; provincia, cantón,
 * fechas, montos y orden se aplican en cliente sobre la página recibida
 * (el payload no ofrece parroquia ni esos filtros del lado servidor).
 * Al seleccionar un proceso, la ficha completa reemplaza a la lista
 * (el estado de filtros vive aquí y sobrevive al volver).
 */
export function InfimasView({ onAnalizarProceso }: InfimasViewProps) {
  const [modo, setModo] = useState<Modo>("todos");

  // Filtros del SERVIDOR (se consultan al SERCOP al buscar/paginar).
  const [ano, setAno] = useState(String(ANO_ACTUAL));
  const [texto, setTexto] = useState("");
  const [entidad, setEntidad] = useState("");
  const [tipoFiltro, setTipoFiltro] = useState("");

  // Filtros del CLIENTE (sobre la página ya recibida).
  const [provincia, setProvincia] = useState("");
  const [canton, setCanton] = useState("");
  const [fechaDesde, setFechaDesde] = useState("");
  const [fechaHasta, setFechaHasta] = useState("");
  const [montoMin, setMontoMin] = useState("");
  const [montoMax, setMontoMax] = useState("");
  const [orden, setOrden] = useState<OrdenInfimas>("recientes");
  const [masFiltrosAbiertos, setMasFiltrosAbiertos] = useState(false);

  const [pagina, setPagina] = useState(1);
  const [resultado, setResultado] = useState<SearchOutcome | null>(null);
  const [cargando, setCargando] = useState(false);
  const [error, setError] = useState<CommandError | null>(null);
  const [errorLocal, setErrorLocal] = useState<string | null>(null);
  const [seleccionado, setSeleccionado] = useState<ProcesoResumen | null>(
    null,
  );
  const [ultimosParams, setUltimosParams] = useState<SearchParams | null>(
    null,
  );
  const seqRef = useRef(0);

  // Favoritos locales (sin cuenta ni red).
  const [favoritos, setFavoritos] = useState<Favorite[]>([]);
  const [errorFav, setErrorFav] = useState<CommandError | null>(null);
  const [alternando, setAlternando] = useState<string | null>(null);
  const favSeqRef = useRef(0);

  const ultimas2SemanasIso = useMemo(
    () => isoLocalDiasAtras(new Date(), 14),
    [],
  );
  const ultimasActivas =
    fechaDesde !== "" && fechaDesde === ultimas2SemanasIso;

  function paramsDesdeEntradas(
    paginaDestino: number,
    cambios?: { texto?: string; entidad?: string; tipo?: string },
  ): SearchParams | null {
    return construirParams(
      {
        ano,
        texto: cambios?.texto ?? texto,
        entidad: cambios?.entidad ?? entidad,
        proveedor: "",
        tipo: cambios?.tipo ?? tipoFiltro,
        metodo: "direct",
      },
      paginaDestino,
    );
  }

  async function buscar(
    paginaDestino: number,
    paramsExplicitos?: SearchParams,
  ): Promise<void> {
    const seq = ++seqRef.current;
    let params: SearchParams;
    if (paramsExplicitos !== undefined) {
      params = paramsExplicitos;
    } else {
      const construidos = paramsDesdeEntradas(paginaDestino);
      if (construidos === null) {
        setErrorLocal("Revisa el año (entre 2015 y el actual).");
        setCargando(false);
        return;
      }
      params = construidos;
    }
    setCargando(true);
    setError(null);
    setErrorLocal(null);
    setUltimosParams(params);
    try {
      const outcome = await searchProcesses(params);
      if (seq !== seqRef.current) return; // respuesta rezagada: no aplica
      setResultado(outcome);
      setPagina(outcome.pagina.pagina);
    } catch (e) {
      if (seq !== seqRef.current) return; // respuesta rezagada: no aplica
      setError(
        aCommandError(e, "No se pudo completar la búsqueda. Inténtalo de nuevo."),
      );
    } finally {
      if (seq === seqRef.current) setCargando(false);
    }
  }

  /**
   * Paginar con los params YA ENVIADOS (mismo patrón que Buscar): editar
   * filtros y luego «Siguiente» no cambia los criterios del servidor.
   */
  function buscarConParamsBase(paginaDestino: number): void {
    if (ultimosParams !== null) {
      void buscar(paginaDestino, { ...ultimosParams, page: paginaDestino });
    } else {
      void buscar(paginaDestino);
    }
  }

  /** Cambio de un filtro del servidor desde su chip: limpia y re-consulta página 1. */
  function buscarConCambioServidor(cambios: {
    texto?: string;
    entidad?: string;
    tipo?: string;
  }): void {
    const params = paramsDesdeEntradas(1, cambios);
    if (params === null) {
      setErrorLocal("Revisa el año (entre 2015 y el actual).");
      return;
    }
    void buscar(1, params);
  }

  async function cargarFavoritos(): Promise<void> {
    const seq = ++favSeqRef.current;
    try {
      const lista = await listFavorites();
      if (seq !== favSeqRef.current) return;
      setFavoritos(lista);
      setErrorFav(null);
    } catch (e) {
      if (seq !== favSeqRef.current) return;
      setErrorFav(
        aCommandError(e, "No se pudieron cargar tus favoritos. Inténtalo de nuevo."),
      );
    }
  }

  // Búsqueda inicial (método directa) + favoritos locales, al montar.
  useEffect(() => {
    void buscar(1);
    void cargarFavoritos();
    // Solo al montar: los controles disparan acciones explícitas.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Al volver a la pestaña Favoritos se recarga la lista local.
  useEffect(() => {
    if (modo === "favoritos") void cargarFavoritos();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [modo]);

  const procesosPagina = resultado?.pagina.procesos ?? [];
  const provincias = provinciasDe(procesosPagina);
  const cantones = cantonesDe(procesosPagina, provincia);
  const filtrosCliente: FiltrosInfimas = {
    provincia,
    canton,
    fechaDesde,
    fechaHasta,
    montoMin,
    montoMax,
  };
  const visibles = ordenarInfimas(
    filtrarInfimas(procesosPagina, filtrosCliente),
    orden,
  );
  const clienteActivo = hayFiltrosCliente(filtrosCliente);
  const total = resultado?.pagina.total ?? null;
  const sinResultadosServidor =
    resultado !== null && procesosPagina.length === 0;
  const sinResultadosCliente =
    resultado !== null && procesosPagina.length > 0 && visibles.length === 0;
  const favSet = new Set(favoritos.map((f) => f.ocid));

  function cambiarProvincia(valor: string): void {
    setProvincia(valor);
    // Cascada: si el cantón vigente no existe en la nueva provincia, se limpia.
    if (canton !== "" && !cantonesDe(procesosPagina, valor).includes(canton)) {
      setCanton("");
    }
  }

  function limpiarCliente(): void {
    setProvincia("");
    setCanton("");
    setFechaDesde("");
    setFechaHasta("");
    setMontoMin("");
    setMontoMax("");
  }

  function limpiarTodo(): void {
    setAno(String(ANO_ACTUAL));
    setTexto("");
    setEntidad("");
    setTipoFiltro("");
    limpiarCliente();
    setOrden("recientes");
    setMasFiltrosAbiertos(false);
    setSeleccionado(null);
    void buscar(1, { year: ANO_ACTUAL, page: 1, metodo: "direct" });
  }

  function reintentar(): void {
    if (ultimosParams !== null) {
      void buscar(ultimosParams.page ?? pagina, ultimosParams);
    } else {
      void buscar(pagina);
    }
  }

  async function alternarFavorito(p: ProcesoResumen): Promise<void> {
    if (alternando !== null) return;
    setAlternando(p.ocid);
    setErrorFav(null);
    try {
      const guardado = await toggleFavorite({
        ocid: p.ocid,
        titulo: p.titulo,
        entidad: p.entidad,
        montoUsd: p.monto_usd,
        fecha: p.fecha,
        tipoProceso: p.tipo_proceso ?? etiquetaTipoProceso(p),
      });
      await cargarFavoritos();
      if (!guardado && seleccionado?.ocid === p.ocid) {
        setSeleccionado(null);
      }
    } catch (e) {
      setErrorFav(
        aCommandError(e, "No se pudo actualizar el favorito. Inténtalo de nuevo."),
      );
    } finally {
      setAlternando(null);
    }
  }

  function alternarUltimas2Semanas(): void {
    setFechaDesde(ultimasActivas ? "" : ultimas2SemanasIso);
  }

  const textoRecortado = texto.trim();
  const entidadRecortada = entidad.trim();
  const minNum = Number(montoMin);
  const maxNum = Number(montoMax);

  interface Chip {
    clave: string;
    etiqueta: string;
    quitar: () => void;
  }
  const chips: Chip[] = [];
  if (textoRecortado !== "") {
    chips.push({
      clave: "texto",
      etiqueta: `Texto: ${textoRecortado}`,
      quitar: () => {
        setTexto("");
        buscarConCambioServidor({ texto: "" });
      },
    });
  }
  if (tipoFiltro !== "") {
    chips.push({
      clave: "tipo",
      etiqueta: `Tipo: ${tipoFiltro}`,
      quitar: () => {
        setTipoFiltro("");
        buscarConCambioServidor({ tipo: "" });
      },
    });
  }
  if (entidadRecortada !== "") {
    chips.push({
      clave: "entidad",
      etiqueta: `Entidad: ${entidadRecortada}`,
      quitar: () => {
        setEntidad("");
        buscarConCambioServidor({ entidad: "" });
      },
    });
  }
  if (provincia !== "") {
    chips.push({
      clave: "provincia",
      etiqueta: `Provincia: ${provincia}`,
      quitar: () => setProvincia(""),
    });
  }
  if (canton !== "") {
    chips.push({
      clave: "canton",
      etiqueta: `Cantón: ${canton}`,
      quitar: () => setCanton(""),
    });
  }
  if (ultimasActivas) {
    chips.push({
      clave: "ultimas",
      etiqueta: "Últimas 2 semanas",
      quitar: () => setFechaDesde(""),
    });
  } else if (fechaDesde !== "") {
    chips.push({
      clave: "fdesde",
      etiqueta: `Desde: ${fechaDesde}`,
      quitar: () => setFechaDesde(""),
    });
  }
  if (fechaHasta !== "") {
    chips.push({
      clave: "fhasta",
      etiqueta: `Hasta: ${fechaHasta}`,
      quitar: () => setFechaHasta(""),
    });
  }
  if (montoMin.trim() !== "" && Number.isFinite(minNum)) {
    chips.push({
      clave: "mmin",
      etiqueta: `Monto mínimo: ${formatearUSD(minNum)}`,
      quitar: () => setMontoMin(""),
    });
  }
  if (montoMax.trim() !== "" && Number.isFinite(maxNum)) {
    chips.push({
      clave: "mmax",
      etiqueta: `Monto máximo: ${formatearUSD(maxNum)}`,
      quitar: () => setMontoMax(""),
    });
  }

  let textoConteo: string | null = null;
  if (resultado !== null) {
    if (clienteActivo) {
      textoConteo =
        total !== null
          ? `${visibles.length} en esta página (de ${total} en total)`
          : `${visibles.length} ínfimas en esta página`;
    } else if (total !== null) {
      textoConteo = `${total} ínfimas`;
    } else {
      textoConteo = `${visibles.length} ínfimas en esta página`;
    }
  }

  function tarjeta(p: ProcesoResumen) {
    const esFav = favSet.has(p.ocid);
    const ubicacion = [p.provincia, p.canton]
      .filter((v) => v !== null && v !== "")
      .join(" · ");
    return (
      <article
        key={p.ocid}
        className={`relative rounded-lg border p-4 ${
          seleccionado?.ocid === p.ocid
            ? "border-emerald-300 bg-emerald-50"
            : "border-slate-200 bg-white"
        }`}
      >
        <button
          type="button"
          disabled={alternando === p.ocid}
          aria-label={esFav ? "Quitar de favoritos" : "Guardar en favoritos"}
          title={esFav ? "Quitar de favoritos" : "Guardar en favoritos"}
          onClick={() => void alternarFavorito(p)}
          className="absolute top-3 right-3 rounded-md p-1 text-2xl leading-none focus-visible:outline-2 focus-visible:outline-emerald-700 disabled:cursor-not-allowed disabled:opacity-50"
        >
          <span
            aria-hidden="true"
            className={esFav ? "text-emerald-600" : "text-slate-300"}
          >
            ★
          </span>
          <span className="sr-only">
            {esFav ? "Quitar de favoritos" : "Guardar en favoritos"}
          </span>
        </button>

        <div className="flex flex-wrap items-start gap-2 pr-10">
          <button
            type="button"
            onClick={() => setSeleccionado(p)}
            className="min-w-0 flex-1 text-left text-base font-semibold text-slate-900 hover:underline focus-visible:outline-2 focus-visible:outline-emerald-700"
          >
            {p.titulo ?? codigoProcesoVisible(p.ocid)}
          </button>
        </div>
        <p className="mt-1.5">
          <span className="rounded bg-slate-100 px-1.5 py-0.5 font-mono text-xs text-slate-700">
            {codigoProcesoVisible(p.ocid)}
          </span>
        </p>
        <dl className="mt-2 flex flex-col gap-1 text-sm text-slate-700">
          <div>
            <dt className="inline text-xs font-medium tracking-wide text-slate-500 uppercase">
              Entidad:{" "}
            </dt>
            <dd className="inline">{p.entidad ?? "—"}</dd>
          </div>
          <div className="flex flex-wrap gap-x-4 gap-y-1">
            <span>
              <span className="text-xs font-medium tracking-wide text-slate-500 uppercase">
                Tipo:{" "}
              </span>
              {etiquetaTipoProceso(p)}
            </span>
            <span>
              <span className="text-xs font-medium tracking-wide text-slate-500 uppercase">
                Monto:{" "}
              </span>
              {formatearUSD(p.monto_usd)}
            </span>
            <span>
              <span className="text-xs font-medium tracking-wide text-slate-500 uppercase">
                Fecha:{" "}
              </span>
              {formatearFecha(p.fecha)}
            </span>
          </div>
          {ubicacion !== "" ? <p>{ubicacion}</p> : null}
          {p.proveedor !== null && p.proveedor !== "" ? (
            <p>
              <span className="text-xs font-medium tracking-wide text-slate-500 uppercase">
                Proveedor:{" "}
              </span>
              {p.proveedor}
            </p>
          ) : null}
        </dl>
      </article>
    );
  }

  const claseInput =
    "mt-1 w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 disabled:cursor-not-allowed disabled:bg-slate-100";
  const claseEtiqueta = "block text-xs font-medium text-slate-600";

  if (seleccionado !== null) {
    return (
      <ContractDetail
        proceso={seleccionado}
        onCerrar={() => setSeleccionado(null)}
        onAnalizarProceso={onAnalizarProceso}
      />
    );
  }

  return (
    <div className="flex min-h-0 flex-1">
      <section className="flex min-w-0 flex-1 flex-col overflow-y-auto">
        <div className="px-6 pt-5">
          <h2 className="text-xl font-semibold text-slate-900">Ínfimas</h2>
          <p className="mt-1 text-sm text-slate-600">
            Compras de contratación directa del SERCOP (datos abiertos), con
            tus favoritos guardados en esta PC.
          </p>

          <div
            className="mt-3 inline-flex rounded-md border border-slate-300 p-0.5"
            role="group"
            aria-label="Modo de la vista Ínfimas"
          >
            <button
              type="button"
              aria-pressed={modo === "todos"}
              onClick={() => setModo("todos")}
              className={`rounded px-3 py-1.5 text-sm font-medium focus-visible:outline-2 focus-visible:outline-emerald-700 ${
                modo === "todos"
                  ? "bg-emerald-800 text-white"
                  : "text-slate-700 hover:bg-slate-50"
              }`}
            >
              Todos
            </button>
            <button
              type="button"
              aria-pressed={modo === "favoritos"}
              onClick={() => setModo("favoritos")}
              className={`rounded px-3 py-1.5 text-sm font-medium focus-visible:outline-2 focus-visible:outline-emerald-700 ${
                modo === "favoritos"
                  ? "bg-emerald-800 text-white"
                  : "text-slate-700 hover:bg-slate-50"
              }`}
            >
              Favoritos
            </button>
          </div>
        </div>

        {errorFav !== null ? (
          <div className="px-6 pt-3">
            <StateBanner
              tipo="error"
              mensaje={errorFav.mensaje}
              accionLabel="Reintentar"
              onAccion={() => void cargarFavoritos()}
            />
          </div>
        ) : null}

        {modo === "todos" ? (
          <>
            <form
              className="px-6 pt-4"
              onSubmit={(e) => {
                e.preventDefault();
                void buscar(1);
              }}
            >
              <div className="flex flex-wrap items-end gap-2">
                <div className="min-w-64 flex-1">
                  <label htmlFor="inf-q" className={claseEtiqueta}>
                    Buscar ínfimas
                  </label>
                  <input
                    id="inf-q"
                    type="text"
                    maxLength={200}
                    placeholder="Busca por objeto, código o entidad…"
                    value={texto}
                    disabled={cargando}
                    onChange={(e) => setTexto(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <button
                  type="submit"
                  disabled={cargando}
                  className={CLASE_BOTON_PRIMARIO}
                >
                  Buscar
                </button>
              </div>
            </form>

            <div className="px-6 pt-3">
              <div className="grid grid-cols-2 gap-3 lg:grid-cols-5">
                <div>
                  <label htmlFor="inf-ano" className={claseEtiqueta}>
                    Año
                  </label>
                  <select
                    id="inf-ano"
                    value={ano}
                    disabled={cargando}
                    onChange={(e) => setAno(e.currentTarget.value)}
                    className={claseInput}
                  >
                    {ANOS.map((a) => (
                      <option key={a} value={a}>
                        {a}
                      </option>
                    ))}
                  </select>
                </div>
                <div>
                  <label htmlFor="inf-tipo" className={claseEtiqueta}>
                    Tipo de proceso
                  </label>
                  <select
                    id="inf-tipo"
                    value={tipoFiltro}
                    disabled={cargando}
                    onChange={(e) => setTipoFiltro(e.currentTarget.value)}
                    className={claseInput}
                  >
                    <option value="">Todos los tipos</option>
                    {TIPOS_PROCESO.map((t) => (
                      <option key={t} value={t}>
                        {t}
                      </option>
                    ))}
                  </select>
                </div>
                <div>
                  <label htmlFor="inf-entidad" className={claseEtiqueta}>
                    Entidad
                  </label>
                  <input
                    id="inf-entidad"
                    type="text"
                    maxLength={200}
                    value={entidad}
                    disabled={cargando}
                    onChange={(e) => setEntidad(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <div>
                  <label htmlFor="inf-provincia" className={claseEtiqueta}>
                    Provincia
                  </label>
                  <select
                    id="inf-provincia"
                    value={provincia}
                    disabled={cargando}
                    onChange={(e) => cambiarProvincia(e.currentTarget.value)}
                    className={claseInput}
                  >
                    <option value="">Todas las provincias</option>
                    {provincias.map((pr) => (
                      <option key={pr} value={pr}>
                        {pr}
                      </option>
                    ))}
                  </select>
                </div>
                <div>
                  <label htmlFor="inf-canton" className={claseEtiqueta}>
                    Cantón
                  </label>
                  <select
                    id="inf-canton"
                    value={canton}
                    disabled={cargando}
                    onChange={(e) => setCanton(e.currentTarget.value)}
                    className={claseInput}
                  >
                    <option value="">Todos los cantones</option>
                    {cantones.map((c) => (
                      <option key={c} value={c}>
                        {c}
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              <div className="mt-3 flex flex-wrap items-center gap-2">
                <div>
                  <label htmlFor="inf-orden" className={claseEtiqueta}>
                    Ordenar
                  </label>
                  <select
                    id="inf-orden"
                    value={orden}
                    disabled={cargando}
                    onChange={(e) =>
                      setOrden(e.currentTarget.value as OrdenInfimas)
                    }
                    className={claseInput}
                  >
                    <option value="recientes">Más recientes</option>
                    <option value="antiguas">Más antiguas</option>
                    <option value="menorMonto">Menor monto</option>
                    <option value="mayorMonto">Mayor monto</option>
                  </select>
                </div>
                <button
                  type="button"
                  aria-expanded={masFiltrosAbiertos}
                  disabled={cargando}
                  onClick={() => setMasFiltrosAbiertos((v) => !v)}
                  className={`${CLASE_BOTON_SECUNDARIO} self-end`}
                >
                  Más filtros
                </button>
                <button
                  type="button"
                  disabled={cargando}
                  onClick={limpiarTodo}
                  className="self-end rounded-md border border-slate-300 px-4 py-2 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:cursor-not-allowed disabled:opacity-50"
                >
                  Limpiar todo
                </button>
              </div>

              {masFiltrosAbiertos ? (
                <div className="mt-3 grid grid-cols-2 gap-3 lg:grid-cols-4">
                  <div>
                    <label htmlFor="inf-fdesde" className={claseEtiqueta}>
                      Fecha desde
                    </label>
                    <input
                      id="inf-fdesde"
                      type="date"
                      value={fechaDesde}
                      disabled={cargando}
                      onChange={(e) => setFechaDesde(e.currentTarget.value)}
                      className={claseInput}
                    />
                  </div>
                  <div>
                    <label htmlFor="inf-fhasta" className={claseEtiqueta}>
                      Fecha hasta
                    </label>
                    <input
                      id="inf-fhasta"
                      type="date"
                      value={fechaHasta}
                      disabled={cargando}
                      onChange={(e) => setFechaHasta(e.currentTarget.value)}
                      className={claseInput}
                    />
                  </div>
                  <div>
                    <label htmlFor="inf-mmin" className={claseEtiqueta}>
                      Monto mínimo (USD)
                    </label>
                    <input
                      id="inf-mmin"
                      type="number"
                      min={0}
                      step="any"
                      value={montoMin}
                      disabled={cargando}
                      onChange={(e) => setMontoMin(e.currentTarget.value)}
                      className={claseInput}
                    />
                  </div>
                  <div>
                    <label htmlFor="inf-mmax" className={claseEtiqueta}>
                      Monto máximo (USD)
                    </label>
                    <input
                      id="inf-mmax"
                      type="number"
                      min={0}
                      step="any"
                      value={montoMax}
                      disabled={cargando}
                      onChange={(e) => setMontoMax(e.currentTarget.value)}
                      className={claseInput}
                    />
                  </div>
                  <div className="col-span-full">
                    <button
                      type="button"
                      aria-pressed={ultimasActivas}
                      disabled={cargando}
                      onClick={alternarUltimas2Semanas}
                      className={`rounded-full px-3 py-1.5 text-sm font-medium focus-visible:outline-2 focus-visible:outline-emerald-700 disabled:cursor-not-allowed disabled:opacity-50 ${
                        ultimasActivas
                          ? "bg-emerald-800 text-white"
                          : "border border-slate-300 text-slate-700 hover:bg-slate-50"
                      }`}
                    >
                      Últimas 2 semanas
                    </button>
                  </div>
                </div>
              ) : null}

              {chips.length > 0 ? (
                <ul
                  className="mt-3 flex flex-wrap gap-2"
                  aria-label="Filtros activos"
                >
                  {chips.map((chip) => (
                    <li
                      key={chip.clave}
                      className="flex items-center gap-1.5 rounded-full bg-emerald-50 py-1 pr-1.5 pl-3 text-sm text-emerald-900"
                    >
                      <span>{chip.etiqueta}</span>
                      <button
                        type="button"
                        disabled={cargando}
                        aria-label={`Quitar filtro: ${chip.etiqueta}`}
                        onClick={chip.quitar}
                        className="rounded-full px-1.5 leading-none font-semibold focus-visible:outline-2 focus-visible:outline-emerald-700 disabled:cursor-not-allowed disabled:opacity-50"
                      >
                        <span aria-hidden="true">✕</span>
                      </button>
                    </li>
                  ))}
                </ul>
              ) : null}

              <p className="mt-2 text-xs text-slate-500">
                Tipo, texto, entidad y método (directa) se consultan al
                SERCOP; provincia, cantón, fechas, montos y orden se aplican
                sobre esta página.
              </p>
            </div>

            <div className="flex flex-col gap-3 px-6 py-4">
              {errorLocal !== null ? (
                <StateBanner tipo="error" mensaje={errorLocal} />
              ) : null}

              {error !== null ? (
                <StateBanner
                  tipo="error"
                  mensaje={error.mensaje}
                  accionLabel="Reintentar"
                  onAccion={reintentar}
                  accionDeshabilitada={cargando}
                />
              ) : null}

              {resultado !== null && resultado.desde_cache && resultado.obsoleto ? (
                <StateBanner
                  tipo="aviso"
                  mensaje={`Mostrando datos guardados del ${formatearFechaHora(resultado.guardada_en)} (sin conexión actual).`}
                />
              ) : null}

              {sinResultadosServidor && !cargando ? (
                <StateBanner
                  tipo="info"
                  mensaje="El SERCOP no devolvió ínfimas para estos criterios. Prueba con otros términos o cambia el año."
                  accionLabel="Limpiar todo"
                  onAccion={limpiarTodo}
                  accionDeshabilitada={cargando}
                />
              ) : null}

              {sinResultadosCliente && !cargando ? (
                <StateBanner
                  tipo="info"
                  mensaje="Ninguna ínfima de esta página coincide con los filtros de provincia, cantón, fechas o montos. Ajusta los filtros o ve a otra página."
                  accionLabel="Limpiar filtros de página"
                  onAccion={limpiarCliente}
                  accionDeshabilitada={cargando}
                />
              ) : null}

              {textoConteo !== null ? (
                <p className="text-sm text-slate-600">{textoConteo}</p>
              ) : null}

              {cargando ? (
                <p role="status" className="text-sm text-slate-600">
                  Cargando…
                </p>
              ) : null}

              {resultado !== null || cargando ? (
                <div className="flex flex-col gap-3" aria-busy={cargando}>
                  {cargando
                    ? [1, 2, 3].map((n) => (
                        <div
                          key={n}
                          className="rounded-lg border border-slate-200 p-4"
                        >
                          <div className="h-4 w-2/3 animate-pulse rounded bg-slate-200" />
                          <div className="mt-2 h-4 w-1/3 animate-pulse rounded bg-slate-200" />
                          <div className="mt-2 h-4 w-1/2 animate-pulse rounded bg-slate-200" />
                        </div>
                      ))
                    : visibles.map((p) => tarjeta(p))}
                </div>
              ) : null}

              {resultado !== null ? (
                <div className="flex flex-wrap items-center gap-2 pb-2">
                  <button
                    type="button"
                    disabled={pagina <= 1 || cargando}
                    onClick={() => buscarConParamsBase(pagina - 1)}
                    className={CLASE_BOTON_SECUNDARIO}
                  >
                    Anterior
                  </button>
                  <span className="text-sm text-slate-700">Página {pagina}</span>
                  <button
                    type="button"
                    disabled={cargando}
                    onClick={() => buscarConParamsBase(pagina + 1)}
                    className={CLASE_BOTON_SECUNDARIO}
                  >
                    Siguiente
                  </button>
                </div>
              ) : null}
            </div>
          </>
        ) : (
          <div className="flex flex-col gap-3 px-6 py-4">
            {favoritos.length === 0 ? (
              <StateBanner
                tipo="info"
                mensaje="Todavía no tienes favoritos. Marca la estrella en una ínfima para guardarla aquí."
              />
            ) : (
              <p className="text-sm text-slate-600">
                {favoritos.length} {favoritos.length === 1 ? "favorito" : "favoritos"}{" "}
                guardados en esta PC.
              </p>
            )}
            <div className="flex flex-col gap-3">
              {favoritos.map((f) => tarjeta(resumenDesdeFavorito(f)))}
            </div>
          </div>
        )}
      </section>
    </div>
  );
}
