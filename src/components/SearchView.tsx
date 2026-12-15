import { useEffect, useMemo, useState } from "react";
import { searchProcesses } from "../lib/api";
import { formatearFechaHora, formatearUSD } from "../lib/format";
import { filtrarPorMetodo } from "../lib/searchFilters";
import type {
  CommandError,
  ProcesoResumen,
  SearchOutcome,
  SearchParams,
} from "../lib/types";
import { ContractDetail } from "./ContractDetail";
import { StateBanner } from "./StateBanner";

const ANO_ACTUAL = new Date().getFullYear();

/** Normaliza un rechazo desconocido a `CommandError` sin parsear strings. */
function aCommandError(e: unknown): CommandError {
  if (
    typeof e === "object" &&
    e !== null &&
    "codigo" in e &&
    "mensaje" in e &&
    typeof (e as { codigo: unknown }).codigo === "string" &&
    typeof (e as { mensaje: unknown }).mensaje === "string"
  ) {
    return e as CommandError;
  }
  return {
    codigo: "ERROR",
    mensaje: "No se pudo completar la búsqueda. Inténtalo de nuevo.",
  };
}

/**
 * Vista de búsqueda: filtros → tabla de procesos → paginación.
 * Año/texto/entidad/proveedor se consultan al SERCOP; el método se
 * filtra en cliente sobre la página descargada (el payload de búsqueda
 * no trae provincia, estado ni CPC: no se ofrecen esos filtros).
 */
export function SearchView() {
  const [ano, setAno] = useState(String(ANO_ACTUAL));
  const [texto, setTexto] = useState("");
  const [entidad, setEntidad] = useState("");
  const [proveedor, setProveedor] = useState("");
  const [metodoFiltro, setMetodoFiltro] = useState("");
  const [pagina, setPagina] = useState(1);
  const [paginaInput, setPaginaInput] = useState("");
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

  async function buscar(
    paginaDestino: number,
    paramsExplicitos?: SearchParams,
  ): Promise<void> {
    let params: SearchParams;
    if (paramsExplicitos !== undefined) {
      params = paramsExplicitos;
    } else {
      const anoNum = Number(ano);
      if (!Number.isInteger(anoNum) || anoNum < 2000 || anoNum > 2100) {
        setErrorLocal("Revisa el año (entre 2000 y 2100).");
        return;
      }
      params = {
        year: anoNum,
        page: Math.max(1, paginaDestino),
        search: texto.trim() === "" ? undefined : texto.trim(),
        buyer: entidad.trim() === "" ? undefined : entidad.trim(),
        supplier: proveedor.trim() === "" ? undefined : proveedor.trim(),
      };
    }
    setCargando(true);
    setError(null);
    setErrorLocal(null);
    setUltimosParams(params);
    try {
      const outcome = await searchProcesses(params);
      setResultado(outcome);
      setPagina(outcome.pagina.pagina);
    } catch (e) {
      // Se conserva el último resultado bueno visible bajo el aviso.
      setError(aCommandError(e));
    } finally {
      setCargando(false);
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
    setMetodoFiltro("");
    setPaginaInput("");
    setSeleccionado(null);
    void buscar(1, { year: ANO_ACTUAL, page: 1 });
  }

  function reintentar(): void {
    if (ultimosParams !== null) {
      void buscar(ultimosParams.page ?? pagina, ultimosParams);
    } else {
      void buscar(pagina);
    }
  }

  function irAPagina(): void {
    const destino = Number(paginaInput);
    if (!Number.isInteger(destino) || destino < 1) {
      void buscar(1);
      setPaginaInput("");
      return;
    }
    void buscar(destino);
  }

  const metodosDisponibles = useMemo<readonly string[]>(() => {
    if (resultado === null) return [];
    const unicos = new Set<string>();
    for (const p of resultado.pagina.procesos) {
      if (p.metodo !== null && p.metodo.trim() !== "") {
        unicos.add(p.metodo);
      }
    }
    return [...unicos].sort((a, b) => a.localeCompare(b));
  }, [resultado]);

  const procesosPagina = resultado?.pagina.procesos ?? [];
  const visibles = filtrarPorMetodo(procesosPagina, metodoFiltro);
  const sinResultadosServidor =
    resultado !== null && procesosPagina.length === 0;
  const sinResultadosFiltro =
    resultado !== null &&
    procesosPagina.length > 0 &&
    visibles.length === 0;

  const claseInput =
    "mt-1 w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 disabled:cursor-not-allowed disabled:bg-slate-100";
  const claseEtiqueta = "block text-xs font-medium text-slate-600";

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
                disabled={cargando}
                onChange={(e) => setAno(e.currentTarget.value)}
                className={claseInput}
              />
            </div>
            <div>
              <label htmlFor="filtro-texto" className={claseEtiqueta}>
                Texto
              </label>
              <input
                id="filtro-texto"
                type="text"
                maxLength={200}
                value={texto}
                disabled={cargando}
                onChange={(e) => setTexto(e.currentTarget.value)}
                className={claseInput}
              />
            </div>
            <div>
              <label htmlFor="filtro-entidad" className={claseEtiqueta}>
                Entidad contratante
              </label>
              <input
                id="filtro-entidad"
                type="text"
                maxLength={200}
                value={entidad}
                disabled={cargando}
                onChange={(e) => setEntidad(e.currentTarget.value)}
                className={claseInput}
              />
            </div>
            <div>
              <label htmlFor="filtro-proveedor" className={claseEtiqueta}>
                Proveedor
              </label>
              <input
                id="filtro-proveedor"
                type="text"
                maxLength={200}
                value={proveedor}
                disabled={cargando}
                onChange={(e) => setProveedor(e.currentTarget.value)}
                className={claseInput}
              />
            </div>
            <div>
              <label htmlFor="filtro-metodo" className={claseEtiqueta}>
                Método
              </label>
              <select
                id="filtro-metodo"
                value={metodoFiltro}
                disabled={cargando}
                onChange={(e) => setMetodoFiltro(e.currentTarget.value)}
                className={claseInput}
              >
                <option value="">Todos</option>
                {metodosDisponibles.map((m) => (
                  <option key={m} value={m}>
                    {m}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div className="mt-3 flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={cargando}
              onClick={() => void buscar(1)}
              className="rounded-md bg-emerald-800 px-4 py-2 text-sm font-semibold text-white hover:bg-emerald-700 disabled:cursor-not-allowed disabled:opacity-50"
            >
              Buscar
            </button>
            <button
              type="button"
              disabled={cargando}
              onClick={limpiar}
              className="rounded-md border border-slate-300 px-4 py-2 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:cursor-not-allowed disabled:opacity-50"
            >
              Limpiar
            </button>
            <p className="text-xs text-slate-500">
              El método se filtra sobre esta página descargada; año/texto/
              entidad/proveedor se consultan al SERCOP.
            </p>
          </div>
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
              mensaje="Sin resultados en el SERCOP para los criterios indicados. Prueba con otros términos o cambia el año."
              accionLabel="Limpiar filtros"
              onAccion={limpiar}
            />
          ) : null}

          {sinResultadosFiltro && !cargando ? (
            <StateBanner
              tipo="info"
              mensaje={`Ningún proceso de esta página coincide con el método ${metodoFiltro}. Quita el filtro de método o cambia de página.`}
              accionLabel="Quitar filtro de método"
              onAccion={() => setMetodoFiltro("")}
            />
          ) : null}

          {resultado !== null || cargando ? (
            <div className="overflow-x-auto rounded-lg border border-slate-200">
              <table className="w-full text-sm" aria-busy={cargando}>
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
                      Método
                    </th>
                    <th
                      scope="col"
                      className="px-4 py-2.5 text-right font-medium"
                    >
                      Monto
                    </th>
                  </tr>
                </thead>
                {cargando ? (
                  <tbody aria-busy="true">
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
                    {visibles.map((p) => {
                      const esSel = seleccionado?.ocid === p.ocid;
                      return (
                        <tr
                          key={p.ocid}
                          onClick={() => setSeleccionado(p)}
                          className={`cursor-pointer border-b border-slate-100 ${
                            esSel
                              ? "bg-emerald-50"
                              : "hover:bg-slate-50"
                          }`}
                        >
                          <td className="px-4 py-2.5 text-slate-700">
                            <span
                              className="block max-w-44 truncate"
                              title={p.ocid}
                            >
                              {p.ocid}
                            </span>
                          </td>
                          <td className="px-4 py-2.5 text-slate-900">
                            {p.titulo ?? "—"}
                          </td>
                          <td className="px-4 py-2.5 text-slate-700">
                            {p.entidad ?? "—"}
                          </td>
                          <td className="px-4 py-2.5 whitespace-nowrap text-slate-700">
                            {p.metodo ?? "—"}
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
          ) : null}

          {resultado !== null ? (
            <div className="flex flex-wrap items-center gap-2 pb-2">
              <button
                type="button"
                disabled={pagina <= 1 || cargando}
                onClick={() => void buscar(pagina - 1)}
                className="rounded-md border border-slate-300 px-3 py-1.5 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:cursor-not-allowed disabled:opacity-50"
              >
                Anterior
              </button>
              <span className="text-sm text-slate-700">
                Página {pagina}
              </span>
              <button
                type="button"
                disabled={cargando}
                onClick={() => void buscar(pagina + 1)}
                className="rounded-md border border-slate-300 px-3 py-1.5 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:cursor-not-allowed disabled:opacity-50"
              >
                Siguiente
              </button>
              <span className="ml-3 flex items-center gap-2">
                <label htmlFor="pagina-ir" className="text-sm text-slate-600">
                  Ir a la página
                </label>
                <input
                  id="pagina-ir"
                  type="number"
                  min={1}
                  step={1}
                  value={paginaInput}
                  disabled={cargando}
                  onChange={(e) => setPaginaInput(e.currentTarget.value)}
                  className="w-20 rounded-md border border-slate-300 px-2 py-1.5 text-sm text-slate-900 disabled:bg-slate-100"
                />
                <button
                  type="button"
                  disabled={cargando}
                  onClick={irAPagina}
                  className="rounded-md border border-slate-300 px-3 py-1.5 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:cursor-not-allowed disabled:opacity-50"
                >
                  Ir
                </button>
              </span>
            </div>
          ) : null}
        </div>
      </section>

      {seleccionado !== null ? (
        <ContractDetail
          proceso={seleccionado}
          onCerrar={() => setSeleccionado(null)}
        />
      ) : null}
    </div>
  );
}
