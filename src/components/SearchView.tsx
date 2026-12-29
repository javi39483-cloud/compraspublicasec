import { useEffect, useRef, useState } from "react";
import { useTauriCommand } from "../lib/useTauriCommand";
import { searchProcesses } from "../lib/api";
import {
  TIPOS_PROCESO,
  codigoProcesoVisible,
  tituloProcesoVisible,
  esCatalogoElectronico,
  etiquetaTipoProceso,
  formatearFechaHora,
  formatearUSD,
} from "../lib/format";
import {
  coincideEstado,
  construirParams,
  parsePaginaDestino,
  primerProductoCoincidente,
  type FiltroEstado,
} from "../lib/searchFilters";
import type {
  ProcesoResumen,
  SearchOutcome,
  SearchParams,
} from "../lib/types";
import {
  CLASE_BOTON_PRIMARIO,
  CLASE_BOTON_SECUNDARIO,
} from "./clases";
import { ContractDetail } from "./ContractDetail";
import { StateBanner } from "./StateBanner";
import { AutocompletarEntidad } from "./AutocompletarEntidad";

const ANO_ACTUAL = new Date().getFullYear();

/** ?El proceso es de ?nfima Cuant?a? (tipo o t?tulo oficial). */
function esInfimaProceso(p: ProcesoResumen): boolean {
  const texto = `${p.tipo_proceso ?? ""} ${p.titulo ?? ""}`.toLowerCase();
  return texto.includes("infima") || texto.includes("?nfima");
}

interface SearchViewProps {
  /** Navega a Revisar con el proceso (ficha completa → Analizar con IA). */
  onAnalizarProceso?: (ocid: string) => void;
}

/**
 * Vista de búsqueda: filtros → tabla de procesos → paginación.
 * Año/texto/entidad/proveedor/tipo se consultan al SERCOP (el servidor
 * SÍ busca también en los productos — verificado en vivo). El estado no
 * tiene parámetro de servidor honrado ni viene en el listado: se filtra
 * en cliente sobre lo traído, con auto-relleno de páginas siguientes
 * (máx. 5 fetches extra) mientras haya menos de 5 visibles.
 * Al seleccionar un proceso, la ficha completa reemplaza a la lista
 * (el estado de filtros/paginación vive aquí y sobrevive al volver).
 */
export function SearchView({ onAnalizarProceso }: SearchViewProps) {
  const [ano, setAno] = useState(String(ANO_ACTUAL));
  const [texto, setTexto] = useState("");
  const [entidad, setEntidad] = useState("");
  const [proveedor, setProveedor] = useState("");
  const [tipoFiltro, setTipoFiltro] = useState("");
  const [estadoFiltro, setEstadoFiltro] = useState<FiltroEstado>("todos");
  const [orden, setOrden] = useState("recientes");
  const [pagina, setPagina] = useState(1);
  const [paginaInput, setPaginaInput] = useState("");
  const [resultado, setResultado] = useState<SearchOutcome | null>(null);
  const { loading, ejecutar } = useTauriCommand();
  const [errorLocal, setErrorLocal] = useState<string | null>(null);
  const [seleccionado, setSeleccionado] = useState<ProcesoResumen | null>(
    null,
  );
  const [ultimosParams, setUltimosParams] = useState<SearchParams | null>(
    null,
  );
  // Secuencia de búsquedas: solo la última llamada aplica su respuesta
  // (las acciones de banners pueden disparar sin pasar por los controles
  // deshabilitados durante la carga).
  const seqRef = useRef(0);

  async function buscar(
    paginaDestino: number,
    paramsExplicitos?: SearchParams,
  ): Promise<void> {
    const seq = ++seqRef.current;
    let params: SearchParams;
    if (paramsExplicitos !== undefined) {
      params = paramsExplicitos;
    } else {
      const construidos = construirParams(
        { ano, texto, entidad, proveedor, tipo: tipoFiltro, metodo: "" },
        paginaDestino,
      );
      if (construidos === null) {
        setErrorLocal("Revisa el año (entre 2000 y 2100).");
        return;
      }
      params = construidos;
    }
    setErrorLocal(null);
    // Usar hook para manejar loading/error en lugar de setCargando/setError manuales
    const resultado = await ejecutar(searchProcesses(params));
    if (seq !== seqRef.current) return; // respuesta rezagada: no aplica
    if (resultado !== null) {
      setResultado(resultado);
      setPagina(resultado.pagina.pagina);
      setPaginaInput("");
    }

    // Auto-relleno por estado (filtro cliente): el servidor no honra
    // ningún parámetro de estado y el listado live no trae el campo;
    // cuando el estado está activo se traen páginas siguientes (máx. 5
    // fetches extra) hasta juntar 5 visibles o agotar páginas, igual
    // que en Ínfimas. `pagina`/`ultimosParams` quedan en la última
    // página traída.
    if (estadoFiltro !== "todos" && resultado !== null) {
      let acumuladas: ProcesoResumen[] = [...resultado.pagina.procesos];
      let paginaActual = resultado.pagina.pagina;
      const totalPaginas = resultado.pagina.paginas;
      const total = resultado.pagina.total;
      let fetchesExtra = 0;
      const visiblesDe = (items: readonly ProcesoResumen[]): number =>
        items.filter((p) => coincideEstado(p.estado, estadoFiltro)).length;
      while (
        visiblesDe(acumuladas) < 5 &&
        fetchesExtra < 5 &&
        total !== null &&
        total > 0 &&
        (totalPaginas === null || paginaActual < totalPaginas)
      ) {
        if (seq !== seqRef.current) return;
        let extra;
        try {
          extra = await searchProcesses({ ...params, page: paginaActual + 1 });
        } catch {
          break; // se conserva lo ya acumulado
        }
        if (seq !== seqRef.current) return;
        fetchesExtra += 1;
        paginaActual = extra.pagina.pagina;
        if (extra.pagina.procesos.length > 0) {
          acumuladas = [...acumuladas, ...extra.pagina.procesos];
          const fusion = acumuladas;
          setResultado((prev) =>
            prev === null
              ? prev
              : { ...prev, pagina: { ...prev.pagina, procesos: fusion } },
          );
        }
        if (extra.pagina.procesos.length === 0) break;
      }
      if (fetchesExtra > 0 && seq === seqRef.current) {
        setPagina(paginaActual);
        setUltimosParams({ ...params, page: paginaActual });
      }
    }
  }

  /**
   * Paginar con los params YA ENVIADOS (no con lo que haya ahora en los
   * inputs): editar filtros y luego «Siguiente» no cambia los criterios.
   * Solo sin búsqueda previa se construye desde los inputs actuales.
   */
  function buscarConParamsBase(paginaDestino: number): void {
    if (ultimosParams !== null) {
      void buscar(paginaDestino, { ...ultimosParams, page: paginaDestino });
    } else {
      void buscar(paginaDestino);
    }
  }

  // Búsqueda inicial con los valores por defecto (año actual, página 1).
  useEffect(() => {
    void buscar(1);
    // Solo al montar: los controles disparan búsquedas explícitas.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  function limpiar(): void {
    setAno(String(ANO_ACTUAL));
    setTexto("");
    setEntidad("");
    setProveedor("");
    setTipoFiltro("");
    setEstadoFiltro("todos");
    setPaginaInput("");
    setSeleccionado(null);
    void buscar(1, { year: ANO_ACTUAL, page: 1 });
  }

  // Función para reintentar búsqueda (usada en handlers de error)
  // @ts-ignore - TS no detecta el llamado en handlers de evento
  function reintentar(): void {
    if (ultimosParams !== null) {
      void buscar(ultimosParams.page ?? pagina, ultimosParams);
    } else {
      void buscar(pagina);
    }
  }

  function irAPagina(): void {
    const destino = parsePaginaDestino(paginaInput);
    if (destino === null) {
      setErrorLocal("Revisa el número de página (un entero desde 1).");
      setPaginaInput("");
      return;
    }
    buscarConParamsBase(destino);
  }

  // En Buscar solo van procesos: el cat?logo electr?nico y las ?nfimas
  // tienen su propia vista (Cat?logos / ?nfimas), as? que se retiran de
  // esta lista aunque el API los devuelve mezclados.
  const procesosPagina = (resultado?.pagina.procesos ?? []).filter(
    (p) =>
      !esCatalogoElectronico(p.ocid, p.tipo_proceso) && !esInfimaProceso(p),
  );
  const visibles =
    estadoFiltro === "todos"
      ? procesosPagina
      : procesosPagina.filter((p) => coincideEstado(p.estado, estadoFiltro));
  // Orden elegido por el usuario (por institución, alfabético, monto…).
  // Aplica a la página visible: el listado se pagina en el servidor.
  const visiblesOrdenados = [...visibles].sort((a, b) => {
    switch (orden) {
      case "codigo":
        return a.ocid.localeCompare(b.ocid);
      case "titulo":
        return (a.titulo ?? "").localeCompare(b.titulo ?? "", "es");
      case "institucion":
        return (a.entidad ?? "").localeCompare(b.entidad ?? "", "es");
      case "tipo":
        return (a.tipo_proceso ?? "").localeCompare(b.tipo_proceso ?? "", "es");
      case "monto_desc":
        return (b.monto_usd ?? 0) - (a.monto_usd ?? 0);
      case "monto_asc":
        return (a.monto_usd ?? 0) - (b.monto_usd ?? 0);
      default:
        // Más recientes primero (fecha ISO del registro).
        return (b.fecha ?? "").localeCompare(a.fecha ?? "");
    }
  });
  const totalServidor = resultado?.pagina.total ?? null;
  const sinCoincidenciaEstado =
    estadoFiltro !== "todos" &&
    resultado !== null &&
    procesosPagina.length > 0 &&
    visibles.length === 0;
  const sinResultadosServidor =
    resultado !== null && procesosPagina.length === 0;

  const claseInput =
    "mt-1 w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 disabled:cursor-not-allowed disabled:bg-slate-100";
  const claseEtiqueta = "block text-xs font-medium text-slate-600";
  const claseBotonSecundario = CLASE_BOTON_SECUNDARIO;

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
          <h2 className="text-xl font-semibold text-slate-900">Buscar</h2>
          <p className="mt-1 text-sm text-slate-600">
            Procesos del SERCOP por año y criterios. Haz clic en un proceso
            para ver su detalle.
          </p>
        </div>

        <div className="px-6 pt-4">
          <div className="grid grid-cols-2 gap-3 lg:grid-cols-5">
            <div>
              <label htmlFor="filtro-ano" className={claseEtiqueta}>
                Año
              </label>
              <input
                id="filtro-ano"
                type="number"
                min={2000}
                max={2100}
                step={1}
                value={ano}
                disabled={loading}
                onChange={(e) => setAno(e.currentTarget.value)}
                className={claseInput}
              />
            </div>
            <div>
              <label htmlFor="filtro-texto" className={claseEtiqueta}>
                Palabra clave (título, objeto o producto)
              </label>
              <input
                id="filtro-texto"
                type="text"
                maxLength={200}
                value={texto}
                disabled={loading}
                onChange={(e) => setTexto(e.currentTarget.value)}
                className={claseInput}
              />
              <p className="mt-1 text-xs text-slate-500">
                Con o sin tildes da igual: «vehiculos» también encuentra
                «VEHÍCULOS».
              </p>
            </div>
            <AutocompletarEntidad
              id="filtro-entidad"
              label="Entidad contratante"
              value={entidad}
              onChange={setEntidad}
              disabled={loading}
              inputClassName={claseInput}
              labelClassName={claseEtiqueta}
              placeholder="Nombre o RUC (filtra al escribir)"
            />
            <div>
              <label htmlFor="filtro-proveedor" className={claseEtiqueta}>
                Proveedor
              </label>
              <input
                id="filtro-proveedor"
                type="text"
                maxLength={200}
                value={proveedor}
                disabled={loading}
                onChange={(e) => setProveedor(e.currentTarget.value)}
                className={claseInput}
              />
            </div>
            <div>
              <label htmlFor="filtro-tipo" className={claseEtiqueta}>
                Tipo de proceso
              </label>
              <select
                id="filtro-tipo"
                value={tipoFiltro}
                disabled={loading}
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
              <label htmlFor="filtro-estado" className={claseEtiqueta}>
                Estado
              </label>
              <select
                id="filtro-estado"
                value={estadoFiltro}
                disabled={loading}
                onChange={(e) =>
                  setEstadoFiltro(e.currentTarget.value as FiltroEstado)
                }
                className={claseInput}
              >
                <option value="todos">Todos los estados</option>
                <option value="en_curso">En curso</option>
                <option value="finalizados">Finalizados</option>
              </select>
            </div>
            <div>
              <label htmlFor="filtro-orden" className={claseEtiqueta}>
                Ordenar por
              </label>
              <select
                id="filtro-orden"
                value={orden}
                onChange={(e) => setOrden(e.currentTarget.value)}
                className={claseInput}
              >
                <option value="recientes">Más recientes</option>
                <option value="institucion">Institución (A-Z)</option>
                <option value="titulo">Título (A-Z)</option>
                <option value="codigo">Código (A-Z)</option>
                <option value="tipo">Tipo de proceso (A-Z)</option>
                <option value="monto_desc">Monto (mayor a menor)</option>
                <option value="monto_asc">Monto (menor a mayor)</option>
              </select>
            </div>
          </div>

          <div className="mt-3 flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={loading}
              onClick={() => void buscar(1)}
              className={CLASE_BOTON_PRIMARIO}
            >
              Buscar
            </button>
            <button
              type="button"
              disabled={loading}
              onClick={limpiar}
              className="rounded-md border border-slate-300 px-4 py-2 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:cursor-not-allowed disabled:opacity-50"
            >
              Limpiar
            </button>
            <p className="text-xs text-slate-500">
              Año, palabra clave (también busca en los productos), entidad,
              proveedor y tipo de proceso se consultan al SERCOP. El estado
              se filtra en cliente sobre los resultados traídos (el listado
              oficial no siempre lo incluye).
            </p>
          </div>
        </div>

        <div className="flex flex-col gap-3 px-6 py-4">
          {errorLocal !== null ? (
            <StateBanner tipo="error" mensaje={errorLocal} />
          ) : null}

          {resultado !== null && resultado.desde_cache && resultado.obsoleto ? (
            <StateBanner
              tipo="aviso"
              mensaje={`Mostrando datos guardados del ${formatearFechaHora(resultado.guardada_en)} (sin conexión actual).`}
            />
          ) : null}

          {sinResultadosServidor && !loading ? (
            <StateBanner
              tipo="info"
              mensaje="Sin resultados en el SERCOP para los criterios indicados. Prueba con otros términos o cambia el año."
              accionLabel="Limpiar filtros"
              onAccion={limpiar}
              accionDeshabilitada={loading}
            />
          ) : null}

          {estadoFiltro !== "todos" && resultado !== null && !loading ? (
            <p className="text-sm text-slate-600">
              {visibles.length} en esta búsqueda
              {totalServidor !== null ? ` (de ${totalServidor} en total)` : ""}
            </p>
          ) : null}

          {sinCoincidenciaEstado && !loading ? (
            <StateBanner
              tipo="info"
              mensaje="En estas páginas ningún proceso coincide con el estado elegido — pulsa Siguiente para seguir buscando. El listado oficial no incluye el estado siempre; el filtro se aplica sobre el estado cuando el registro lo trae."
            />
          ) : null}

          {loading ? (
            <p role="status" className="text-sm text-slate-600">
              Cargando…
            </p>
          ) : null}

                    {resultado !== null || loading ? (
            <div>
              {/* Vista movil: tarjetas */}
              <div className="space-y-3 md:hidden">
                {loading
                  ? [1, 2, 3, 4].map((n) => (
                      <div key={n} className="rounded-lg border border-slate-200 bg-white p-3">
                        <div className="h-4 w-full animate-pulse rounded bg-slate-200" />
                        <div className="mt-2 h-4 w-2/3 animate-pulse rounded bg-slate-100" />
                      </div>
                    ))
                  : visiblesOrdenados.map((p) => (
                      <button
                        key={p.ocid}
                        type="button"
                        onClick={() => setSeleccionado(p)}
                        className="w-full rounded-lg border border-slate-200 bg-white p-3 text-left shadow-sm active:bg-slate-50"
                      >
                        <div className="flex items-start justify-between gap-2">
                          <span className="min-w-0 font-mono text-[11px] text-slate-600 break-all">{codigoProcesoVisible(p.ocid)}</span>
                          <span className="shrink-0 text-sm font-semibold text-emerald-800">{formatearUSD(p.monto_usd)}</span>
                        </div>
                        <p className="mt-1 text-sm font-medium leading-snug text-slate-900">
                          {tituloProcesoVisible(p.titulo, p.ocid, p.productos?.[0] ?? null)}
                        </p>
                        <p className="mt-1 text-xs text-slate-600">{p.entidad ?? "-"}</p>
                        <div className="mt-1 flex flex-wrap items-center gap-2">
                          <span className="text-xs text-slate-500">{etiquetaTipoProceso(p)}</span>
                          {esCatalogoElectronico(p.ocid, p.tipo_proceso) ? (
                            <span className="inline-block rounded-full bg-amber-100 px-2 py-0.5 text-[11px] font-medium text-amber-900">Catalogo electronico</span>
                          ) : null}
                        </div>
                      </button>
                    ))}
              </div>

              {/* Vista escritorio: tabla */}
              <div className="hidden md:block">
<div className="overflow-x-auto rounded-lg border border-slate-200">
              <table className="w-full text-sm" aria-busy={loading}>
                <thead>
                  <tr className="border-b border-slate-200 bg-slate-50 text-left text-xs text-slate-500">
                    <th scope="col" className="px-4 py-2.5 font-medium">
                      Código
                    </th>
                    <th scope="col" className="px-4 py-2.5 font-medium">
                      Título
                    </th>
                    <th scope="col" className="px-4 py-2.5 font-medium">
                      Entidad
                    </th>
                    <th scope="col" className="px-4 py-2.5 font-medium">
                      Tipo de proceso
                    </th>
                    <th
                      scope="col"
                      className="px-4 py-2.5 text-right font-medium"
                    >
                      Monto
                    </th>
                  </tr>
                </thead>
                {loading ? (
                  <tbody>
                    {[1, 2, 3, 4].map((n) => (
                      <tr
                        key={n}
                        className="border-b border-slate-100"
                      >
                        <td colSpan={5} className="px-4 py-3">
                          <div className="h-4 w-full animate-pulse rounded bg-slate-200" />
                        </td>
                      </tr>
                    ))}
                  </tbody>
                ) : (
                  <tbody>
                    {visiblesOrdenados.map((p) => {
                      return (
                        <tr
                          key={p.ocid}
                          onClick={() => setSeleccionado(p)}
                          className="cursor-pointer border-b border-slate-100 hover:bg-slate-50"
                        >
                          <td className="px-4 py-2.5 text-slate-700">
                            <button
                              type="button"
                              title={p.ocid}
                              onClick={(e) => {
                                e.stopPropagation();
                                setSeleccionado(p);
                              }}
                              className="block max-w-44 truncate text-left text-slate-700 hover:underline focus-visible:outline-2 focus-visible:outline-emerald-700"
                            >
                              {codigoProcesoVisible(p.ocid)}
                            </button>
                            {esCatalogoElectronico(p.ocid, p.tipo_proceso) ? (
                              <span className="mt-1 inline-block rounded-full bg-amber-100 px-2 py-0.5 text-xs font-medium whitespace-nowrap text-amber-900">
                                Catálogo electrónico
                              </span>
                            ) : null}
                          </td>
                          <td className="px-4 py-2.5 text-slate-900">
                            {tituloProcesoVisible(p.titulo, p.ocid, p.productos?.[0] ?? null)}
                            {(() => {
                              const prod = primerProductoCoincidente(
                                p.productos,
                                texto,
                              );
                              return prod !== null ? (
                                <span className="mt-0.5 block text-xs font-normal text-slate-500">
                                  Producto: {prod}
                                </span>
                              ) : null;
                            })()}
                          </td>
                          <td className="px-4 py-2.5 text-slate-700">
                            {p.entidad ?? "—"}
                          </td>
                          <td className="px-4 py-2.5 whitespace-nowrap text-slate-700">
                            {etiquetaTipoProceso(p)}
                          </td>
                          <td className="px-4 py-2.5 text-right whitespace-nowrap text-slate-700">
                            {formatearUSD(p.monto_usd)}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                )}
              </table>
            </div>
              </div>
            </div>
          ) : null}

{resultado !== null ? (
            <div className="flex flex-wrap items-center gap-2 pb-2">
              <button
                type="button"
                disabled={pagina <= 1 || loading}
                onClick={() => buscarConParamsBase(pagina - 1)}
                className={claseBotonSecundario}
              >
                Anterior
              </button>
              <span className="text-sm text-slate-700">
                Pagina {pagina}
                {resultado.pagina.paginas != null
                  ? ` de ${resultado.pagina.paginas}`
                  : ""}
                {resultado.pagina.total != null
                  ? ` (${resultado.pagina.total} resultados en esta busqueda)`
                  : ""}
              </span>
              <button
                type="button"
                disabled={
                  loading ||
                  (resultado.pagina.paginas != null &&
                    pagina >= resultado.pagina.paginas)
                }
                onClick={() => buscarConParamsBase(pagina + 1)}
                className={claseBotonSecundario}
              >
                Siguiente
              </button>
              <span className="ml-3 flex items-center gap-2">
                <label htmlFor="pagina-ir" className="text-sm text-slate-600">
                  Ir a la pagina
                </label>
                <input
                  id="pagina-ir"
                  type="number"
                  min={1}
                  step={1}
                  value={paginaInput}
                  disabled={loading}
                  onChange={(e) => setPaginaInput(e.currentTarget.value)}
                  className="w-20 rounded-md border border-slate-300 px-2 py-1.5 text-sm text-slate-900 disabled:bg-slate-100"
                />
                <button
                  type="button"
                  disabled={loading}
                  onClick={irAPagina}
                  className={claseBotonSecundario}
                >
                  Ir
                </button>
              </span>
            </div>
          ) : null}
        </div>
      </section>
    </div>
  );
}
