import { useEffect, useRef, useState } from "react";
import {
  aCommandError,
  abrirEnlace,
  buscarInfimasSoce,
  buscarNecesidadesSoce,
  listFavorites,
  toggleFavorite,
  URL_SOCE_IC,
  URL_SOCE_NCO,
} from "../lib/api";
import {
  codigoProcesoVisible,
  esCatalogoElectronico,
  etiquetaTipoProceso,
  formatearFecha,
  formatearUSD,
  tituloProcesoVisible,
} from "../lib/format";
import { cantonesDeProvincia, PROVINCIAS_EC } from "../lib/geoEcuador";
import {
  esTerminoCpc,
  filtrarNecesidades,
  normalizarClave,
} from "../lib/searchFilters";
import type {
  CommandError,
  Favorite,
  InfimaSoce,
  NecesidadSoce,
  ProcesoResumen,
} from "../lib/types";
import { CLASE_BOTON_PRIMARIO, CLASE_BOTON_SECUNDARIO } from "./clases";
import { ContractDetail } from "./ContractDetail";
import { StateBanner } from "./StateBanner";

type Modo = "todos" | "favoritos";

/**
 * Métodos de búsqueda de esta vista: únicamente los buscadores públicos
 * del portal SOCE (necesidades NIC e ínfimas registradas IC). Las
 * adjudicaciones directas/catálogo OCDS viven en la ventana «Procesos».
 */
type SegmentoInfimas = "nic" | "ic";

/** Opciones vivas del select «Tipo de Compra» del formulario IC del SOCE (valor → etiqueta). */
const TIPOS_COMPRA_IC: readonly { valor: string; etiqueta: string }[] = [
  { valor: "", etiqueta: "TODOS" },
  { valor: "7033", etiqueta: "Alimentos y Bebidas" },
  { valor: "7036", etiqueta: "Arrendamiento Muebles/Inmuebles" },
  { valor: "7034", etiqueta: "Combustibles" },
  { valor: "54440", etiqueta: "Consultoría" },
  { valor: "54442", etiqueta: "Obra" },
  { valor: "7030", etiqueta: "Otros Bienes" },
  { valor: "7032", etiqueta: "Otros Servicios" },
  { valor: "7035", etiqueta: "Repuestos y Accesorios" },
  { valor: "7037", etiqueta: "Seguros" },
];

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
    productos: [],
  };
}

interface InfimasViewProps {
  /** Navega a Revisar con el proceso (ficha completa → Analizar con IA). */
  onAnalizarProceso?: (ocid: string) => void;
}

/**
 * Vista Ínfimas: SOLO los buscadores públicos del SOCE — necesidades de
 * contratación (NIC, listado NCO) e ínfimas cuantía registradas (IC).
 * Las adjudicaciones directas OCDS ya no se listan aquí (están en
 * «Procesos»). El modo Favoritos conserva las instantáneas locales.
 */
export function InfimasView({ onAnalizarProceso }: InfimasViewProps) {
  const [modo, setModo] = useState<Modo>("todos");
  const [segmento, setSegmento] = useState<SegmentoInfimas>("nic");

  // Filtros cliente NIC (dataset completo de provincias/cantones).
  const [provincia, setProvincia] = useState("");
  const [canton, setCanton] = useState("");
  const [entidadNic, setEntidadNic] = useState("");
  const [estadoNic, setEstadoNic] = useState("todos");
  const cantones = cantonesDeProvincia(provincia);

  // Búsqueda NIC (SOCE NCO).
  const [descNic, setDescNic] = useState("");
  const [resultadosNic, setResultadosNic] = useState<NecesidadSoce[] | null>(
    null,
  );
  const [cargandoNic, setCargandoNic] = useState(false);
  const [errorNic, setErrorNic] = useState<CommandError | null>(null);
  const nicSeqRef = useRef(0);

  // Búsqueda IC (SOCE): palabra clave primaria + CPC/factura/entidad/fechas.
  const [palabraClaveIc, setPalabraClaveIc] = useState("");
  const [cpcIc, setCpcIc] = useState("");
  const [facturaIc, setFacturaIc] = useState("");
  const [entidadIc, setEntidadIc] = useState("");
  const [tipoIc, setTipoIc] = useState("");
  const [desdeIc, setDesdeIc] = useState("");
  const [hastaIc, setHastaIc] = useState("");
  const [resultadosIc, setResultadosIc] = useState<InfimaSoce[] | null>(null);
  const [cargandoIc, setCargandoIc] = useState(false);
  const [errorIc, setErrorIc] = useState<CommandError | null>(null);
  const icSeqRef = useRef(0);

  // Favoritos locales (sin cuenta ni red).
  const [favoritos, setFavoritos] = useState<Favorite[]>([]);
  const [errorFav, setErrorFav] = useState<CommandError | null>(null);
  const [alternando, setAlternando] = useState<string | null>(null);
  const favSeqRef = useRef(0);

  const [seleccionado, setSeleccionado] = useState<ProcesoResumen | null>(
    null,
  );

  async function cargarFavoritos(): Promise<void> {
    const seq = ++favSeqRef.current;
    try {
      const lista = await listFavorites();
      if (seq !== favSeqRef.current) return;
      setFavoritos(lista);
      setErrorFav(null);
    } catch (e) {
      setErrorFav(
        aCommandError(e, "No se pudieron cargar tus favoritos. Inténtalo de nuevo."),
      );
    }
  }

  useEffect(() => {
    void cargarFavoritos();
    // Solo al montar.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (modo === "favoritos") void cargarFavoritos();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [modo]);

  /** Abre una página pública del SOCE en el navegador (mismo permiso que el resto de enlaces). */
  async function abrirPaginaSoce(
    url: string,
    marcarError: (e: CommandError) => void,
  ): Promise<void> {
    try {
      await abrirEnlace(url);
    } catch {
      marcarError({
        codigo: "ERROR",
        mensaje:
          "No se pudo abrir la página del SOCE. Ábrela desde tu navegador.",
      });
    }
  }

  /** Búsqueda NIC en el SOCE: cualquier palabra (código `NIC-…` parcial o texto). */
  async function buscarNic(): Promise<void> {
    const descripcion = descNic.trim();
    if (descripcion.length < 1 || cargandoNic) return;
    const seq = ++nicSeqRef.current;
    setCargandoNic(true);
    setErrorNic(null);
    try {
      const filas = await buscarNecesidadesSoce(descripcion);
      if (seq !== nicSeqRef.current) return;
      setResultadosNic(filas);
    } catch (e) {
      if (seq !== nicSeqRef.current) return;
      setResultadosNic(null);
      setErrorNic(
        aCommandError(e, "No se pudo buscar en el SOCE. Inténtalo de nuevo."),
      );
    } finally {
      if (seq === nicSeqRef.current) setCargandoNic(false);
    }
  }

  /**
   * Búsqueda de ínfimas registradas en el IC del SOCE (al menos un
   * criterio). La palabra clave manda: si parece CPC va como `cpc`; si
   * no, como `objeto`. CPC/factura/entidad/fechas son campos secundarios.
   */
  async function buscarIc(): Promise<void> {
    const clave = palabraClaveIc.trim();
    const claveEsCpc = clave !== "" && esTerminoCpc(clave);
    const consulta = {
      factura: facturaIc.trim() === "" ? null : facturaIc.trim(),
      cpc: claveEsCpc ? clave : cpcIc.trim() === "" ? null : cpcIc.trim(),
      objeto: claveEsCpc || clave === "" ? null : clave,
      tipo_compra: tipoIc === "" ? null : tipoIc,
      entidad: entidadIc.trim() === "" ? null : entidadIc.trim(),
      fecha_desde: desdeIc.trim() === "" ? null : desdeIc.trim(),
      fecha_hasta: hastaIc.trim() === "" ? null : hastaIc.trim(),
    };
    if (
      consulta.factura === null &&
      consulta.cpc === null &&
      consulta.objeto === null &&
      consulta.entidad === null &&
      consulta.fecha_desde === null &&
      consulta.fecha_hasta === null
    ) {
      return;
    }
    if (
      consulta.fecha_desde !== null &&
      consulta.fecha_hasta !== null &&
      consulta.fecha_desde > consulta.fecha_hasta
    ) {
      setErrorIc({
        codigo: "INVALID_FECHA",
        mensaje:
          "Revisa las fechas de la búsqueda (desde debe ser menor o igual que hasta).",
      });
      return;
    }
    if (cargandoIc) return;
    const seq = ++icSeqRef.current;
    setCargandoIc(true);
    setErrorIc(null);
    try {
      const filas = await buscarInfimasSoce(consulta);
      if (seq !== icSeqRef.current) return;
      setResultadosIc(filas);
    } catch (e) {
      if (seq !== icSeqRef.current) return;
      setResultadosIc(null);
      setErrorIc(
        aCommandError(e, "No se pudo buscar en el SOCE. Inténtalo de nuevo."),
      );
    } finally {
      if (seq === icSeqRef.current) setCargandoIc(false);
    }
  }

  function cambiarProvincia(valor: string): void {
    setProvincia(valor);
    if (canton !== "" && !cantonesDeProvincia(valor).includes(canton)) {
      setCanton("");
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

  const nicFiltradas = filtrarNecesidades(resultadosNic ?? [], {
    termino: descNic,
    provincia,
    canton,
    entidad: entidadNic,
    estado: estadoNic,
  });
  const estadosNic = [
    ...new Set(
      (resultadosNic ?? [])
        .map((n) => n.estado?.trim() ?? "")
        .filter((e) => e !== ""),
    ),
  ].sort((a, b) => a.localeCompare(b, "es"));
  const icFiltradas = (resultadosIc ?? []).filter((f) => {
    const clave = normalizarClave(palabraClaveIc);
    if (clave === "") return true;
    return [
      f.objeto_compra,
      f.descripcion_cpc,
      f.cpc,
      f.numero_factura,
      f.razon_social,
    ].some((c) => c != null && normalizarClave(c).includes(clave));
  });
  const favSet = new Set(favoritos.map((f) => f.ocid));

  function tarjeta(p: ProcesoResumen) {
    const esFav = favSet.has(p.ocid);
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
            {tituloProcesoVisible(p.titulo, p.ocid)}
          </button>
        </div>
        <p className="mt-1.5">
          <span className="rounded bg-slate-100 px-1.5 py-0.5 font-mono text-xs text-slate-700">
            {codigoProcesoVisible(p.ocid)}
          </span>
          {esCatalogoElectronico(p.ocid, p.tipo_proceso) ? (
            <span className="ml-1.5 rounded-full bg-amber-100 px-2 py-0.5 text-xs font-medium text-amber-900">
              Catálogo electrónico
            </span>
          ) : null}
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
            Necesidades de contratación e ínfimas cuantía registradas en el
            portal público del SOCE.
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
            <div className="px-6 pt-4">
              <div
                className="inline-flex flex-wrap rounded-md border border-slate-300 p-0.5"
                role="group"
                aria-label="Fuente de búsqueda SOCE"
              >
                {(
                  [
                    ["nic", "Necesidades NIC (SOCE)"],
                    ["ic", "Ínfima cuantía (IC)"],
                  ] as [SegmentoInfimas, string][]
                ).map(([valor, etiqueta]) => (
                  <button
                    key={valor}
                    type="button"
                    aria-pressed={segmento === valor}
                    disabled={cargandoNic || cargandoIc}
                    onClick={() => setSegmento(valor)}
                    className={`rounded px-3 py-1.5 text-sm font-medium focus-visible:outline-2 focus-visible:outline-emerald-700 disabled:cursor-not-allowed disabled:opacity-50 ${
                      segmento === valor
                        ? "bg-emerald-800 text-white"
                        : "text-slate-700 hover:bg-slate-50"
                    }`}
                  >
                    {etiqueta}
                  </button>
                ))}
              </div>
              <p className="mt-2 text-xs text-slate-500">
                ¿Buscas adjudicaciones directas, catálogo o procesos de años
                anteriores? Están en la ventana Procesos.
              </p>
            </div>

            {segmento === "nic" ? (
              <section aria-label="Necesidades NIC (SOCE)" className="px-6 pt-4">
                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    void buscarNic();
                  }}
                >
                  <div className="flex flex-wrap items-end gap-2">
                    <div className="min-w-64 flex-1">
                      <label htmlFor="nic-desc" className={claseEtiqueta}>
                        Palabra clave (título, objeto o producto)
                      </label>
                      <input
                        id="nic-desc"
                        type="text"
                        maxLength={200}
                        placeholder="Ej.: LIMPIEZA o NIC-0968…"
                        value={descNic}
                        disabled={cargandoNic}
                        onChange={(e) => setDescNic(e.currentTarget.value)}
                        className={claseInput}
                      />
                      <p className="mt-1 text-xs text-slate-500">
                        Escribe cualquier palabra del código, la descripción,
                        la entidad o el lugar.
                      </p>
                    </div>
                    <button
                      type="submit"
                      disabled={cargandoNic || descNic.trim().length < 1}
                      className={CLASE_BOTON_PRIMARIO}
                    >
                      {cargandoNic ? "Buscando…" : "Buscar"}
                    </button>
                  </div>
                </form>
                <div className="mt-3 grid max-w-3xl grid-cols-2 gap-3 lg:grid-cols-4">
                  <div>
                    <label htmlFor="nic-entidad" className={claseEtiqueta}>
                      Entidad (sobre lo cargado)
                    </label>
                    <input
                      id="nic-entidad"
                      type="text"
                      maxLength={200}
                      placeholder="Filtrar por entidad…"
                      value={entidadNic}
                      disabled={cargandoNic}
                      onChange={(e) => setEntidadNic(e.currentTarget.value)}
                      className={claseInput}
                    />
                  </div>
                  <div>
                    <label htmlFor="nic-provincia" className={claseEtiqueta}>
                      Provincia
                    </label>
                    <select
                      id="nic-provincia"
                      value={provincia}
                      disabled={cargandoNic}
                      onChange={(e) => cambiarProvincia(e.currentTarget.value)}
                      className={claseInput}
                    >
                      <option value="">Todas las provincias</option>
                      {PROVINCIAS_EC.map((p) => (
                        <option key={p.provincia} value={p.provincia}>
                          {p.provincia}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div>
                    <label htmlFor="nic-canton" className={claseEtiqueta}>
                      Cantón
                    </label>
                    <select
                      id="nic-canton"
                      value={canton}
                      disabled={cargandoNic || provincia === ""}
                      onChange={(e) => setCanton(e.currentTarget.value)}
                      className={claseInput}
                    >
                      <option value="">
                        {provincia === ""
                          ? "Primero elige provincia"
                          : "Todos los cantones"}
                      </option>
                      {cantones.map((c) => (
                        <option key={c} value={c}>
                          {c}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div>
                    <label htmlFor="nic-estado" className={claseEtiqueta}>
                      Estado (sobre lo cargado)
                    </label>
                    <select
                      id="nic-estado"
                      value={estadoNic}
                      disabled={cargandoNic}
                      onChange={(e) => setEstadoNic(e.currentTarget.value)}
                      className={claseInput}
                    >
                      <option value="todos">Todos los estados</option>
                      {estadosNic.map((e) => (
                        <option key={e} value={e}>
                          {e}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>
                <div className="mt-4 flex flex-col gap-3">
                  {cargandoNic ? (
                    <p role="status" className="text-sm text-slate-600">
                      Buscando en el SOCE…
                    </p>
                  ) : null}
                  {errorNic !== null ? (
                    <StateBanner
                      tipo="error"
                      mensaje={errorNic.mensaje}
                      accionLabel="Ver en SOCE"
                      onAccion={() =>
                        void abrirPaginaSoce(URL_SOCE_NCO, setErrorNic)
                      }
                      accionDeshabilitada={cargandoNic}
                    />
                  ) : null}
                  {!cargandoNic && resultadosNic !== null ? (
                    nicFiltradas.length === 0 ? (
                      <StateBanner
                        tipo="info"
                        mensaje="Sin resultados para esa búsqueda en el SOCE. Prueba con otra palabra o quita los filtros de entidad, provincia, cantón o estado. Si buscas una compra ya realizada con factura, usa la pestaña Ínfima cuantía (IC)."
                      />
                    ) : (
                      <>
                        <p className="text-sm text-slate-600">
                          {nicFiltradas.length} necesidades en esta búsqueda
                        </p>
                        {nicFiltradas.map((n) => {
                          const ubicacionNic = [n.provincia, n.canton]
                            .filter((v) => v != null && v !== "")
                            .join(" - ");
                          return (
                            <article
                              key={n.codigo}
                              className="rounded-lg border border-slate-200 bg-white p-4"
                            >
                              <div className="flex flex-wrap items-center gap-2">
                                <span className="rounded bg-slate-100 px-2 py-0.5 font-mono text-xs text-slate-700">
                                  {n.codigo}
                                </span>
                                {n.tipo_necesidad !== null &&
                                n.tipo_necesidad !== "" ? (
                                  <span className="rounded-full bg-amber-100 px-2.5 py-1 text-xs font-medium text-amber-900">
                                    {n.tipo_necesidad}
                                  </span>
                                ) : null}
                                {n.estado !== null && n.estado !== "" ? (
                                  <span className="rounded-full bg-emerald-50 px-2.5 py-1 text-xs font-medium text-emerald-800">
                                    {n.estado}
                                  </span>
                                ) : null}
                              </div>
                              <p className="mt-2 text-sm font-medium text-slate-900">
                                {n.descripcion ?? "—"}
                              </p>
                              <dl className="mt-2 flex flex-col gap-1 text-sm text-slate-700">
                                {n.entidad !== null && n.entidad !== "" ? (
                                  <p>Entidad: {n.entidad}</p>
                                ) : null}
                                {ubicacionNic !== "" ? (
                                  <p>Provincia - Cantón: {ubicacionNic}</p>
                                ) : null}
                                {n.fecha_publicacion !== null &&
                                n.fecha_publicacion !== "" ? (
                                  <p>
                                    Publicada:{" "}
                                    {formatearFecha(n.fecha_publicacion)}
                                  </p>
                                ) : null}
                                {n.fecha_limite_proformas !== null &&
                                n.fecha_limite_proformas !== "" ? (
                                  <p>
                                    Fecha límite para proformas:{" "}
                                    <span className="font-semibold text-amber-800">
                                      {formatearFecha(
                                        n.fecha_limite_proformas,
                                      )}
                                    </span>
                                  </p>
                                ) : null}
                                {n.direccion_entrega !== null &&
                                n.direccion_entrega !== "" ? (
                                  <p className="text-xs text-slate-500">
                                    Dirección de entrega: {n.direccion_entrega}
                                  </p>
                                ) : null}
                                {n.contacto !== null && n.contacto !== "" ? (
                                  <p className="text-xs text-slate-500">
                                    Contacto: {n.contacto}
                                  </p>
                                ) : null}
                              </dl>
                              <button
                                type="button"
                                onClick={() =>
                                  void abrirPaginaSoce(
                                    n.url_detalle ?? URL_SOCE_NCO,
                                    setErrorNic,
                                  )
                                }
                                className={`${CLASE_BOTON_SECUNDARIO} mt-3`}
                              >
                                Ver en SOCE
                              </button>
                            </article>
                          );
                        })}
                      </>
                    )
                  ) : null}
                </div>
                <p className="mt-3 text-xs text-slate-500">
                  Listado público del SOCE (Necesidades de Contratación y
                  Recepción de Proformas). Para cotizar necesitas tu cuenta
                  del SOCE e ingresar al portal.
                </p>
              </section>
            ) : (
              <section aria-label="Ínfima cuantía (IC)" className="px-6 pt-4">
                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    void buscarIc();
                  }}
                >
                  <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
                    <div>
                      <label htmlFor="ic-objeto" className={claseEtiqueta}>
                        Palabra clave (título, objeto o producto)
                      </label>
                      <input
                        id="ic-objeto"
                        type="text"
                        maxLength={200}
                        placeholder="Ej.: LIMPIEZA o un CPC como 85330"
                        value={palabraClaveIc}
                        disabled={cargandoIc}
                        onChange={(e) =>
                          setPalabraClaveIc(e.currentTarget.value)
                        }
                        className={claseInput}
                      />
                    </div>
                    <div>
                      <label htmlFor="ic-cpc" className={claseEtiqueta}>
                        CPC
                      </label>
                      <input
                        id="ic-cpc"
                        type="text"
                        maxLength={50}
                        placeholder="Ej.: 85330"
                        value={cpcIc}
                        disabled={cargandoIc}
                        onChange={(e) => setCpcIc(e.currentTarget.value)}
                        className={claseInput}
                      />
                    </div>
                    <div>
                      <label htmlFor="ic-factura" className={claseEtiqueta}>
                        N.° de factura
                      </label>
                      <input
                        id="ic-factura"
                        type="text"
                        maxLength={50}
                        value={facturaIc}
                        disabled={cargandoIc}
                        onChange={(e) => setFacturaIc(e.currentTarget.value)}
                        className={claseInput}
                      />
                    </div>
                    <div>
                      <label htmlFor="ic-tipo" className={claseEtiqueta}>
                        Tipo de compra
                      </label>
                      <select
                        id="ic-tipo"
                        value={tipoIc}
                        disabled={cargandoIc}
                        onChange={(e) => setTipoIc(e.currentTarget.value)}
                        className={claseInput}
                      >
                        {TIPOS_COMPRA_IC.map((t) => (
                          <option key={t.etiqueta} value={t.valor}>
                            {t.etiqueta}
                          </option>
                        ))}
                      </select>
                    </div>
                    <div>
                      <label htmlFor="ic-entidad" className={claseEtiqueta}>
                        Entidad contratante
                      </label>
                      <input
                        id="ic-entidad"
                        type="text"
                        maxLength={200}
                        placeholder="Ej.: HOSPITAL"
                        value={entidadIc}
                        disabled={cargandoIc}
                        onChange={(e) => setEntidadIc(e.currentTarget.value)}
                        className={claseInput}
                      />
                    </div>
                    <div>
                      <label htmlFor="ic-desde" className={claseEtiqueta}>
                        Desde
                      </label>
                      <input
                        id="ic-desde"
                        type="date"
                        value={desdeIc}
                        disabled={cargandoIc}
                        onChange={(e) => setDesdeIc(e.currentTarget.value)}
                        className={claseInput}
                      />
                    </div>
                    <div>
                      <label htmlFor="ic-hasta" className={claseEtiqueta}>
                        Hasta
                      </label>
                      <input
                        id="ic-hasta"
                        type="date"
                        value={hastaIc}
                        disabled={cargandoIc}
                        onChange={(e) => setHastaIc(e.currentTarget.value)}
                        className={claseInput}
                      />
                    </div>
                  </div>
                  <div className="mt-3 flex flex-wrap items-center gap-2">
                    <button
                      type="submit"
                      disabled={
                        cargandoIc ||
                        (palabraClaveIc.trim() === "" &&
                          cpcIc.trim() === "" &&
                          facturaIc.trim() === "" &&
                          entidadIc.trim() === "" &&
                          desdeIc.trim() === "" &&
                          hastaIc.trim() === "")
                      }
                      className={CLASE_BOTON_PRIMARIO}
                    >
                      {cargandoIc ? "Buscando…" : "Buscar"}
                    </button>
                    <p className="text-xs text-slate-500">
                      Ingresa al menos uno: palabra clave (si parece un CPC
                      se busca por CPC; si no, por objeto), CPC, factura,
                      entidad o un rango de fechas. Sin fechas se busca
                      en los últimos 2 años. Con o sin
                      tildes da igual: «vehiculos» también encuentra
                      «VEHÍCULOS».
                    </p>
                  </div>
                </form>
                <div className="mt-4 flex flex-col gap-3">
                  {cargandoIc ? (
                    <p role="status" className="text-sm text-slate-600">
                      Buscando en el SOCE…
                    </p>
                  ) : null}
                  {errorIc !== null ? (
                    <StateBanner
                      tipo="error"
                      mensaje={errorIc.mensaje}
                      accionLabel="Ver en SOCE"
                      onAccion={() =>
                        void abrirPaginaSoce(URL_SOCE_IC, setErrorIc)
                      }
                      accionDeshabilitada={cargandoIc}
                    />
                  ) : null}
                  {!cargandoIc && resultadosIc !== null ? (
                    icFiltradas.length === 0 ? (
                      <StateBanner
                        tipo="info"
                        mensaje="Sin resultados para esa búsqueda en el SOCE. Prueba con otra palabra, CPC, factura o rango de fechas. Sin fechas se busca en los últimos 2 años; ajústalas si tu compra es más antigua."
                      />
                    ) : (
                      <>
                        <p className="text-sm text-slate-600">
                          {icFiltradas.length} ínfimas en esta búsqueda. Si
                          no aparece, refina con más palabras, factura, CPC
                          o fechas más cortas.
                        </p>
                        {icFiltradas.map((f, i) => (
                          <article
                            key={`${f.numero_factura ?? "factura"}-${i}`}
                            className="rounded-lg border border-slate-200 bg-white p-4"
                          >
                            <div className="flex flex-wrap items-center gap-2">
                              <span className="text-sm font-medium text-slate-900">
                                {f.objeto_compra ?? "—"}
                              </span>
                              {f.tipo_compra !== null &&
                              f.tipo_compra !== "" ? (
                                <span className="rounded-full bg-amber-100 px-2.5 py-1 text-xs font-medium text-amber-900">
                                  {f.tipo_compra}
                                </span>
                              ) : null}
                            </div>
                            <dl className="mt-2 flex flex-col gap-1 text-sm text-slate-700">
                              {f.cpc !== null && f.cpc !== "" ? (
                                <p>
                                  CPC {f.cpc}
                                  {f.descripcion_cpc !== null &&
                                  f.descripcion_cpc !== ""
                                    ? ` — ${f.descripcion_cpc}`
                                    : ""}
                                </p>
                              ) : null}
                              {f.numero_factura !== null &&
                              f.numero_factura !== "" ? (
                                <p>Factura: {f.numero_factura}</p>
                              ) : null}
                              {f.razon_social !== null &&
                              f.razon_social !== "" ? (
                                <p>Proveedor: {f.razon_social}</p>
                              ) : null}
                              {f.valor !== null ? (
                                <p>
                                  {f.cantidad === null
                                    ? "—"
                                    : f.cantidad.toLocaleString("en-US")}{" "}
                                  × {formatearUSD(f.costo_unitario)} ={" "}
                                  {formatearUSD(f.valor)}
                                </p>
                              ) : null}
                              {f.fecha_factura !== null &&
                              f.fecha_factura !== "" ? (
                                <p>Fecha: {formatearFecha(f.fecha_factura)}</p>
                              ) : null}
                              {f.justificativo !== null &&
                              f.justificativo !== "" ? (
                                <p className="text-xs text-slate-500">
                                  Justificativo: {f.justificativo}
                                </p>
                              ) : null}
                              {f.responsable !== null &&
                              f.responsable !== "" ? (
                                <p className="text-xs text-slate-500">
                                  Responsable: {f.responsable}
                                </p>
                              ) : null}
                            </dl>
                            <button
                              type="button"
                              onClick={() =>
                                void abrirPaginaSoce(URL_SOCE_IC, setErrorIc)
                              }
                              className={`${CLASE_BOTON_SECUNDARIO} mt-3`}
                            >
                              Ver en SOCE
                            </button>
                          </article>
                        ))}
                      </>
                    )
                  ) : null}
                </div>
                <p className="mt-3 text-xs text-slate-500">
                  Facturas de ínfima cuantía registradas en el portal
                  público del SOCE.
                </p>
              </section>
            )}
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
