import { useEffect, useRef, useState } from "react";
import {
  aCommandError,
  abrirEnlace,
  buscarPacEjecutadoPorEnte,
  elegirRutaGuardadoPacExcel,
  guardarTextoArchivo,
} from "../lib/api";
import type { CommandError, PacEjecutadoRespuesta, OrdenCompraCe } from "../lib/types";
import { formatearUSD, TIPOS_PROCESO } from "../lib/format";
import { nombreExcelPac, pacAExcelXml } from "../lib/pacExcel";
import { CLASE_BOTON_PRIMARIO, CLASE_BOTON_SECUNDARIO } from "./clases";
import { StateBanner } from "./StateBanner";
import { AutocompletarEntidad } from "./AutocompletarEntidad";

/**
 * Vista PAC Ejecutado por ente.
 *
 * Cruza procesos adjudicados/contratados del SERCOP con el formato PAC:
 * partida, CPC, tipo de compra, régimen, fondo BID, tipo de presupuesto,
 * tipo de producto, catálogo electrónico, procedimiento, descripción,
 * cantidad, unidad de medida, costo unitario, valor total y período.
 *
 * Muestra tres apartados:
 * 1. Procesos (subastas, licitaciones, régimen especial, procedimientos, etc.).
 * 2. Catálogo Electrónico (apartado propio, desde el portal CE).
 * 3. Ítems de Ínfima Cuantía (apartado aparte).
 *
 * Incluye indicador de monto total ejecutado (cumplimiento real del PAC del
 * ente en el rango de fechas consultado).
 */
interface PACViewProps {
  /** Abre en la vista Catálogos el detalle de una orden del catálogo CE. */
  onAbrirCatalogo?: (ocId: string, tCatalogo: string) => void;
}

export function PACView({ onAbrirCatalogo }: PACViewProps) {
  const [ente, setEnte] = useState("");
  const [ruc, setRuc] = useState("");
  const [tipoProcedimiento, setTipoProcedimiento] = useState("");
  const [cargando, setCargando] = useState(false);
  const [error, setError] = useState<CommandError | null>(null);
  const [respuesta, setRespuesta] = useState<PacEjecutadoRespuesta | null>(
    null,
  );
  const seqRef = useRef(0);
  const [segundos, setSegundos] = useState(0);
  const [anio, setAnio] = useState(String(new Date().getFullYear()));
  const [fechaDesde, setFechaDesde] = useState("");
  const [fechaHasta, setFechaHasta] = useState("");
  const [montoPlanificado, setMontoPlanificado] = useState("");
  // Topes de lectura de órdenes de compra (vacío = valor por defecto del
  // backend: 60 detalles y 30 documentos de OC por corrida).
  const [topeOc, setTopeOc] = useState("");
  const [topeValor, setTopeValor] = useState("");
  const [guardando, setGuardando] = useState(false);
  const [progreso, setProgreso] = useState<{
    fase: "busqueda" | "detalle" | "catalogo";
    anio: number;
    pagina: number;
    paginasTotales: number | null;
    consultados: number;
    encontrados: number;
    errores: number;
    items: number;
  } | null>(null);

  // Contador visible mientras se consulta el SERCOP: la búsqueda puede
  // tardar decenas de segundos y sin feedback parece colgada.
  useEffect(() => {
    if (!cargando) {
      setSegundos(0);
      return;
    }
    const t = window.setInterval(() => setSegundos((s) => s + 1), 1000);
    return () => window.clearInterval(t);
  }, [cargando]);

  /** Orden del catálogo CE que corresponde a un ítem del PAC (mismo código
   * CE), si el portal la devolvió en esta consulta. */
  function ordenCatalogoDe(
    codigo: string | null | undefined,
  ): OrdenCompraCe | null {
    if (!codigo || respuesta?.catalogo == null) return null;
    const ce = codigo.toUpperCase().match(/CE-\d+/)?.[0];
    if (ce === undefined) return null;
    return (
      respuesta.catalogo.find((o) => o.codigo.toUpperCase().startsWith(ce)) ??
      null
    );
  }

  async function buscarPac(): Promise<void> {
    if (!ente.trim() || cargando) return;
    const seq = ++seqRef.current;
    setCargando(true);
    setError(null);
    setProgreso(null);
    try {
      const res = await buscarPacEjecutadoPorEnte(
        {
          ente: ente.trim(),
          ruc: ruc.trim() || null,
          fecha_desde:
            fechaDesde.trim() === "" ? null : fechaDesde.trim(),
          fecha_hasta:
            fechaHasta.trim() === "" ? null : fechaHasta.trim(),
          tipo_procedimiento: tipoProcedimiento.trim() || null,
          anio:
            fechaDesde.trim() !== "" || fechaHasta.trim() !== ""
              ? null
              : anio.trim() === ""
                ? null
                : Number(anio),
          monto_planificado:
            montoPlanificado.trim() === "" ? null : Number(montoPlanificado),
          max_ordenes_compra: topeOc.trim() === "" ? null : Number(topeOc),
          max_valores_oc: topeValor.trim() === "" ? null : Number(topeValor),
        },
        (ev) => {
          if (seq !== seqRef.current) return;
          if (ev.tipo === "pagina") {
            setProgreso((prev) => ({
              fase: "busqueda",
              anio: ev.anio,
              pagina: ev.pagina,
              paginasTotales: ev.paginas_totales,
              consultados: prev?.consultados ?? 0,
              encontrados: prev?.encontrados ?? 0,
              errores: prev?.errores ?? 0,
              items: prev?.items ?? 0,
            }));
            return;
          }
          if (ev.tipo === "busqueda") {
            setProgreso((prev) => ({
              fase: "detalle",
              anio: prev?.anio ?? 0,
              pagina: prev?.pagina ?? 0,
              paginasTotales: prev?.paginasTotales ?? null,
              consultados: 0,
              encontrados: ev.procesos_encontrados,
              errores: 0,
              items: 0,
            }));
            return;
          }
          if (ev.tipo === "catalogo") {
            setProgreso((prev) => ({
              fase: "catalogo",
              anio: ev.anio,
              pagina: prev?.pagina ?? 0,
              paginasTotales: prev?.paginasTotales ?? null,
              consultados: prev?.consultados ?? 0,
              encontrados: prev?.encontrados ?? 0,
              errores: prev?.errores ?? 0,
              items: ev.ordenes,
            }));
            return;
          }
          // Resultado parcial: se van mostrando los ítems encontrados.
          setProgreso((prev) => ({
            fase: "detalle",
            anio: prev?.anio ?? 0,
            pagina: prev?.pagina ?? 0,
            paginasTotales: prev?.paginasTotales ?? null,
            consultados: ev.procesos_consultados,
            encontrados: ev.procesos_encontrados,
            errores: ev.procesos_con_error,
            items: ev.entidades.reduce(
              (s, e) => s + e.total_items + (e.total_items_catalogo ?? 0) + e.total_items_infima,
              0,
            ),
          }));
          setRespuesta({
            entidades: ev.entidades,
            total_general: ev.monto_regular,
            total_infima_cuantia: ev.monto_infima,
            fecha_desde: null,
            fecha_hasta: null,
          });
        },
      );
      if (seq !== seqRef.current) return;
      setRespuesta(res);
    } catch (e) {
      if (seq !== seqRef.current) return;
      setRespuesta(null);
      setError(
        aCommandError(
          e,
          "No se pudo buscar el PAC ejecutado. Inténtalo de nuevo.",
        ),
      );
    } finally {
      if (seq === seqRef.current) setCargando(false);
    }
  }

  const textoProgreso =
    progreso === null
      ? "Conectando con el SERCOP…"
      : progreso.fase === "busqueda"
        ? `Buscando procesos… página ${progreso.pagina}${
            progreso.paginasTotales !== null
              ? ` de ${progreso.paginasTotales}`
              : ""
          }${progreso.anio > 0 ? ` · año ${progreso.anio}` : ""}`
        : progreso.fase === "catalogo"
          ? `Consultando catálogo electrónico ${progreso.anio}… (${progreso.items} órdenes nuevas)`
          : `Consultando ${progreso.consultados}/${progreso.encontrados} procesos · ${progreso.items} ítems${
            progreso.errores > 0 ? ` · ${progreso.errores} con error` : ""
          }`;
  const porcentajeProgreso =
    progreso === null
      ? null
      : progreso.fase === "catalogo"
        ? null
        : progreso.fase === "busqueda"
        ? progreso.paginasTotales !== null && progreso.paginasTotales > 0
          ? Math.min(1, progreso.pagina / progreso.paginasTotales)
          : null
        : progreso.encontrados > 0
          ? progreso.consultados / progreso.encontrados
          : null;

  if (!respuesta) {
    return (
      <div className="flex min-h-0 flex-1 flex-col">
        <section className="flex min-w-0 flex-1 flex-col overflow-y-auto">
          <div className="px-6 pt-5">
            <h2 className="text-xl font-semibold text-slate-900">
              PAC Ejecutado por ente
            </h2>
            <p className="mt-1 text-sm text-slate-600">
              Cruce de procesos adjudicados/contratados del SERCOP con el
              formato del Plan Anual de Contratación (PAC). Incluye apartado
              aparte para Ínfima Cuantía.
            </p>
          </div>

          {error !== null ? (
            <div className="px-6 pt-3">
              <StateBanner
                tipo="error"
                mensaje={error.mensaje}
                accionLabel="Reintentar"
                onAccion={() => void buscarPac()}
                accionDeshabilitada={cargando}
              />
            </div>
          ) : null}

          <div className="px-6 pt-4">
            <form
              onSubmit={(e) => {
                e.preventDefault();
                void buscarPac();
              }}
            >
              <div className="flex flex-wrap items-end gap-2">
                <div className="min-w-64 flex-1">
                  <AutocompletarEntidad
                    id="pac-ente"
                    label="Ente (nombre o RUC)"
                    value={ente}
                    onChange={(v) => { setEnte(v); }}
                    onSelect={(ent) => { setEnte(ent.rs_entidad); if (ent.ruc_entidad) setRuc(ent.ruc_entidad); }}
                    disabled={cargando}
                    inputClassName={claseInput}
                    labelClassName={claseEtiqueta}
                    placeholder="Nombre o RUC (filtra al escribir)"
                  />
                </div>
                <div className="w-48">
                  <label htmlFor="pac-ruc" className={claseEtiqueta}>
                    RUC del ente
                  </label>
                  <input
                    id="pac-ruc"
                    type="text"
                    maxLength={13}
                    placeholder="1760002190001"
                    value={ruc}
                    disabled={cargando}
                    onChange={(e) => setRuc(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <div className="w-28">
                  <label htmlFor="pac-anio" className={claseEtiqueta}>
                    Año
                  </label>
                  <input
                    id="pac-anio"
                    type="number"
                    min={2000}
                    max={2100}
                    value={anio}
                    disabled={cargando}
                    onChange={(e) => setAnio(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <div className="w-36">
                  <label htmlFor="pac-desde" className={claseEtiqueta}>
                    Desde (opcional)
                  </label>
                  <input
                    id="pac-desde"
                    type="date"
                    value={fechaDesde}
                    disabled={cargando}
                    onChange={(e) => setFechaDesde(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <div className="w-36">
                  <label htmlFor="pac-hasta" className={claseEtiqueta}>
                    Hasta (opcional)
                  </label>
                  <input
                    id="pac-hasta"
                    type="date"
                    value={fechaHasta}
                    disabled={cargando}
                    onChange={(e) => setFechaHasta(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <div className="w-44">
                  <label htmlFor="pac-plan" className={claseEtiqueta}>
                    PAC planificado (USD)
                  </label>
                  <input
                    id="pac-plan"
                    type="number"
                    min={0}
                    step="0.01"
                    placeholder="Opcional"
                    value={montoPlanificado}
                    disabled={cargando}
                    onChange={(e) => setMontoPlanificado(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <div className="w-32">
                  <label htmlFor="pac-tope-oc" className={claseEtiqueta}>
                    Tope OC
                  </label>
                  <input
                    id="pac-tope-oc"
                    type="number"
                    min={0}
                    placeholder="60"
                    value={topeOc}
                    disabled={cargando}
                    onChange={(e) => setTopeOc(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <div className="w-32">
                  <label htmlFor="pac-tope-valor" className={claseEtiqueta}>
                    Tope valores OC
                  </label>
                  <input
                    id="pac-tope-valor"
                    type="number"
                    min={0}
                    placeholder="30"
                    value={topeValor}
                    disabled={cargando}
                    onChange={(e) => setTopeValor(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <div className="w-56">
                  <label htmlFor="pac-tipo" className={claseEtiqueta}>
                    Tipo de proceso
                  </label>
                  <select
                    id="pac-tipo"
                    value={tipoProcedimiento}
                    disabled={cargando}
                    onChange={(e) => setTipoProcedimiento(e.currentTarget.value)}
                    className={claseInput}
                  >
                    <option value="">
                      Todos los procesos (incluye catálogo e ínfima)
                    </option>
                    {TIPOS_PROCESO.map((t) => (
                      <option key={t} value={t}>
                        {t}
                      </option>
                    ))}
                  </select>
                </div>
                <button
                  type="submit"
                  disabled={
                    cargando ||
                    ente.trim().length < 1
                  }
                  className={CLASE_BOTON_PRIMARIO}
                >
                  {cargando ? `Buscando… ${segundos}s` : "Buscar ejecutado"}
                </button>
              </div>
              <p className="mt-2 text-xs text-slate-500">
                Busca procesos adjudicados/contratados del ente en el SERCOP y
                los presenta en formato PAC (partida, CPC, tipo de compra,
                régimen, fondo BID, tipo de presupuesto, tipo de producto,
                catálogo electrónico, procedimiento, descripción, cantidad,
                unidad de medida, costo unitario, valor total y período). Los
                resultados se agrupan por ente y se separan en apartado de
                Ínfima Cuantía.
              </p>
            </form>
          </div>
        </section>
        <BarraProgreso
          visible={cargando}
          porcentaje={porcentajeProgreso}
          texto={textoProgreso}
        />
      </div>
    );
  }

  const { entidades, total_general, total_infima_cuantia } = respuesta;

  /** Descarga el PAC ejecutado en Excel: selector de ruta en escritorio,
   * descarga directa en la versión web. */
  async function descargarExcel(): Promise<void> {
    if (respuesta === null || guardando) return;
    const contenido = pacAExcelXml(respuesta, new Date().toLocaleString());
    const nombre = nombreExcelPac(anio);
    try {
      setGuardando(true);
      if (typeof window !== "undefined" && !("__TAURI_INTERNALS__" in window)) {
        const blob = new Blob([contenido], { type: "application/vnd.ms-excel" });
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = nombre;
        a.click();
        URL.revokeObjectURL(url);
      } else {
        const ruta = await elegirRutaGuardadoPacExcel(nombre);
        if (ruta === null) return;
        await guardarTextoArchivo(ruta, contenido);
      }
    } catch (e) {
      setError(aCommandError(e, "No se pudo guardar el Excel del PAC."));
    } finally {
      setGuardando(false);
    }
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <section className="flex min-w-0 flex-1 flex-col overflow-y-auto">
        <div className="px-6 pt-5">
          <div className="flex items-start justify-between gap-3">
            <div>
              <h2 className="text-xl font-semibold text-slate-900">
                PAC Ejecutado por ente
              </h2>
              <p className="mt-1 text-sm text-slate-600">
                Cruce de procesos adjudicados/contratados del SERCOP con el
                formato del Plan Anual de Contratación (PAC). Incluye apartado
                aparte para Ínfima Cuantía.
              </p>
            </div>
            <div className="flex flex-col items-end gap-2">
              <div className="text-right">
                <div className="text-sm font-semibold text-slate-900">
                  Total ejecutado
                </div>
                <div className="text-lg font-bold text-emerald-800">
                  {formatearUSD(total_general + total_infima_cuantia)}
                </div>
                {total_infima_cuantia > 0 ? (
                  <div className="text-xs text-slate-500 mt-0.5">
                    Ínfima Cuantía: {formatearUSD(total_infima_cuantia)}
                  </div>
                ) : null}
              </div>
              <button
                type="button"
                onClick={() => void descargarExcel()}
                disabled={guardando}
                className={CLASE_BOTON_SECUNDARIO}
              >
                {guardando ? "Guardando…" : "Descargar Excel"}
              </button>
            </div>
          </div>

          {error !== null ? (
            <div className="px-6 pt-3">
              <StateBanner
                tipo="error"
                mensaje={error.mensaje}
                accionLabel="Reintentar"
                onAccion={() => void buscarPac()}
                accionDeshabilitada={cargando}
              />
            </div>
          ) : null}

          {/* Filtros */}
          <div className="px-6 pt-4">
            <form
              onSubmit={(e) => {
                e.preventDefault();
                void buscarPac();
              }}
            >
              <div className="flex flex-wrap items-end gap-2">
                <div className="min-w-64 flex-1">
                  <AutocompletarEntidad
                    id="pac-ente-2"
                    label="Ente (nombre o RUC)"
                    value={ente}
                    onChange={(v) => { setEnte(v); }}
                    onSelect={(ent) => { setEnte(ent.rs_entidad); if (ent.ruc_entidad) setRuc(ent.ruc_entidad); }}
                    disabled={cargando}
                    inputClassName={claseInput}
                    labelClassName={claseEtiqueta}
                    placeholder="Nombre o RUC (filtra al escribir)"
                  />
                </div>
                <div className="w-48">
                  <label htmlFor="pac-ruc" className={claseEtiqueta}>
                    RUC del ente
                  </label>
                  <input
                    id="pac-ruc"
                    type="text"
                    maxLength={13}
                    placeholder="1760002190001"
                    value={ruc}
                    disabled={cargando}
                    onChange={(e) => setRuc(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <div className="w-28">
                  <label htmlFor="pac-anio" className={claseEtiqueta}>
                    Año
                  </label>
                  <input
                    id="pac-anio"
                    type="number"
                    min={2000}
                    max={2100}
                    value={anio}
                    disabled={cargando}
                    onChange={(e) => setAnio(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <div className="w-36">
                  <label htmlFor="pac-desde" className={claseEtiqueta}>
                    Desde (opcional)
                  </label>
                  <input
                    id="pac-desde"
                    type="date"
                    value={fechaDesde}
                    disabled={cargando}
                    onChange={(e) => setFechaDesde(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <div className="w-36">
                  <label htmlFor="pac-hasta" className={claseEtiqueta}>
                    Hasta (opcional)
                  </label>
                  <input
                    id="pac-hasta"
                    type="date"
                    value={fechaHasta}
                    disabled={cargando}
                    onChange={(e) => setFechaHasta(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <div className="w-44">
                  <label htmlFor="pac-plan" className={claseEtiqueta}>
                    PAC planificado (USD)
                  </label>
                  <input
                    id="pac-plan"
                    type="number"
                    min={0}
                    step="0.01"
                    placeholder="Opcional"
                    value={montoPlanificado}
                    disabled={cargando}
                    onChange={(e) => setMontoPlanificado(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <div className="w-32">
                  <label htmlFor="pac-tope-oc" className={claseEtiqueta}>
                    Tope OC
                  </label>
                  <input
                    id="pac-tope-oc"
                    type="number"
                    min={0}
                    placeholder="60"
                    value={topeOc}
                    disabled={cargando}
                    onChange={(e) => setTopeOc(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <div className="w-32">
                  <label htmlFor="pac-tope-valor" className={claseEtiqueta}>
                    Tope valores OC
                  </label>
                  <input
                    id="pac-tope-valor"
                    type="number"
                    min={0}
                    placeholder="30"
                    value={topeValor}
                    disabled={cargando}
                    onChange={(e) => setTopeValor(e.currentTarget.value)}
                    className={claseInput}
                  />
                </div>
                <div className="w-56">
                  <label htmlFor="pac-tipo" className={claseEtiqueta}>
                    Tipo de proceso
                  </label>
                  <select
                    id="pac-tipo"
                    value={tipoProcedimiento}
                    disabled={cargando}
                    onChange={(e) => setTipoProcedimiento(e.currentTarget.value)}
                    className={claseInput}
                  >
                    <option value="">
                      Todos los procesos (incluye catálogo e ínfima)
                    </option>
                    {TIPOS_PROCESO.map((t) => (
                      <option key={t} value={t}>
                        {t}
                      </option>
                    ))}
                  </select>
                </div>
                <button
                  type="submit"
                  disabled={
                    cargando ||
                    ente.trim().length < 1
                  }
                  className={CLASE_BOTON_PRIMARIO}
                >
                  {cargando ? `Buscando… ${segundos}s` : "Buscar ejecutado"}
                </button>
              </div>
              <p className="mt-2 text-xs text-slate-500">
                Busca procesos adjudicados/contratados del ente en el SERCOP y
                los presenta en formato PAC (partida, CPC, tipo de compra,
                régimen, fondo BID, tipo de presupuesto, tipo de producto,
                catálogo electrónico, procedimiento, descripción, cantidad,
                unidad de medida, costo unitario, valor total y período). Los
                resultados se agrupan por ente y se separan en apartado de
                Ínfima Cuantía.
              </p>
            </form>
          </div>

          {/* Métricas de la consulta */}
          {respuesta.metricas ? (
            <div className="px-6 pt-4">
              <h4 className="mb-2 text-sm font-semibold text-slate-700">
                Métricas de la consulta
              </h4>
              <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                <Metrica
                  etiqueta="Procesos consultados"
                  valor={`${respuesta.metricas.procesos_consultados} de ${respuesta.metricas.procesos_encontrados}`}
                />
                <Metrica
                  etiqueta="Procesos con error"
                  valor={`${respuesta.metricas.procesos_con_error}`}
                />
                <Metrica
                  etiqueta="Contratos leídos"
                  valor={`${respuesta.metricas.contratos_leidos}`}
                />
                <Metrica
                  etiqueta="Ítems generados"
                  valor={`${respuesta.metricas.items_regulares + (respuesta.metricas.items_catalogo ?? 0) + respuesta.metricas.items_infima}`}
                />
                <Metrica
                  etiqueta="Monto procesos"
                  valor={formatearUSD(respuesta.metricas.monto_regular)}
                />
                <Metrica
                  etiqueta="Monto Catálogo Electrónico"
                  valor={formatearUSD(respuesta.metricas.monto_catalogo ?? 0)}
                />
                <Metrica
                  etiqueta="Monto Ínfima Cuantía"
                  valor={formatearUSD(respuesta.metricas.monto_infima)}
                />
                <Metrica
                  etiqueta="Páginas barridas"
                  valor={`${respuesta.metricas.paginas_barridas}`}
                />
                <Metrica
                  etiqueta="Duración"
                  valor={`${(respuesta.metricas.duracion_ms / 1000).toFixed(1)} s`}
                />
              </div>
              <p className="mt-2 text-xs text-slate-500">
                Años consultados:{" "}
                {respuesta.metricas.anios_consultados.join(", ") || "—"}
              </p>
              {respuesta.metricas.advertencias.map((a, i) => (
                <div key={`${i}-${a.slice(0, 24)}`} className="mt-2">
                  <StateBanner tipo="info" mensaje={a} />
                </div>
              ))}
            </div>
          ) : null}

          {/* Avance del PAC: ejecutado vs planificado */}
          {respuesta.cumplimiento ? (
            <div className="px-6 pt-4">
              <h4 className="mb-2 text-sm font-semibold text-slate-700">
                Avance del PAC
              </h4>
              <div className="rounded-md border border-emerald-200 bg-emerald-50 px-4 py-3">
                <div className="flex flex-wrap items-center justify-between gap-2 text-sm text-emerald-950">
                  <span>
                    Ejecutado: {formatearUSD(respuesta.cumplimiento.ejecutado)}{" "}
                    de {formatearUSD(respuesta.cumplimiento.planificado)}
                  </span>
                  <span className="font-semibold">
                    {(
                      respuesta.cumplimiento.porcentaje_cumplimiento ?? 0
                    ).toFixed(1)}
                    %
                  </span>
                </div>
                <div className="mt-1 h-2 overflow-hidden rounded-full bg-emerald-100">
                  <div
                    className="h-full rounded-full bg-emerald-700"
                    style={{
                      width: `${Math.min(
                        100,
                        respuesta.cumplimiento.porcentaje_cumplimiento ?? 0,
                      )}%`,
                    }}
                  />
                </div>
                <p className="mt-1 text-xs text-emerald-900">
                  {respuesta.cumplimiento.items_ejecutados} ítems ejecutados
                </p>
              </div>
            </div>
          ) : null}

          {/* Certificaciones presupuestarias de los procesos */}
          {(respuesta.certificaciones ?? []).length > 0 ? (
            <div className="px-6 pt-4">
              <h4 className="mb-2 text-sm font-semibold text-slate-700">
                Certificaciones presupuestarias
              </h4>
              <ul className="divide-y divide-slate-100 overflow-hidden rounded-md border border-slate-200 bg-white">
                {(respuesta.certificaciones ?? []).map((c, i) => (
                  <li
                    key={`${i}-${c.url}`}
                    className="flex flex-wrap items-center gap-2 px-3 py-2"
                  >
                    <span className="rounded bg-slate-100 px-1.5 py-0.5 font-mono text-xs text-slate-700">
                      {c.proceso}
                    </span>
                    <span
                      title={c.url}
                      className="min-w-0 flex-1 truncate text-sm text-slate-800"
                    >
                      {c.titulo}
                    </span>
                    <button
                      type="button"
                      onClick={() => void abrirEnlace(c.url)}
                      className="text-xs font-semibold text-emerald-800 hover:underline"
                    >
                      Abrir
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          ) : null}

          {/* Tarjetas por ente */}
          {entidades.length === 0 && !cargando && !error ? (
            <div className="px-6 pt-8">
              <StateBanner
                tipo="info"
                mensaje={
                  "No se encontraron procesos ejecutados para este ente en el rango de fechas indicado."
                }
              />
            </div>
          ) : null}

          {entidades.map((ent) => (
            <section key={ent.ente} className="px-6 pt-6">
              <h3 className="text-lg font-bold text-slate-900">
                {ent.ente}
                {ent.ruc ? ` (${ent.ruc})` : null}
              </h3>
              <div className="mt-1 flex flex-wrap gap-4 text-sm text-slate-600">
                <span>Ejecutado: {formatearUSD(ent.total_ejecutado)}</span>
                <span>Ítems: {ent.total_items}</span>
                {(ent.total_items_catalogo ?? 0) > 0 && (
                  <span>
                    Catálogo Electrónico:
                    {formatearUSD(ent.total_catalogo ?? 0)}
                  </span>
                )}
                {ent.total_items_infima > 0 && (
                  <span>
                    Ínfima Cuantía:
                    {formatearUSD(ent.total_infima_cuantia)}
                  </span>
                )}
              </div>

              {/* Tabla regular */}
              {ent.items.length > 0 ? (
                <>
                  <h4 className="mt-4 mb-2 text-sm font-semibold text-slate-700">
                    Procesos ejecutados (subastas, licitaciones, régimen
                    especial, procedimientos)
                  </h4>
                  <div className="overflow-x-auto">
                    <table className="w-full text-sm">
                      <thead className="bg-slate-50">
                        <tr>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Nro.
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Partida Pres.
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            CPC
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            T. Compra
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            T. Régimen
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Fondo BID
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            T. Presupuesto
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            T. Producto
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500 text-center">
                            Cat. Electrónico
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Procedimiento
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Descripción
                          </th>
                          <th className="px-2 py-1 text-right text-xs font-semibold text-slate-500">
                            Cant.
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            U. Medida
                          </th>
                          <th className="px-2 py-1 text-right text-xs font-semibold text-slate-500">
                            Costo U.
                          </th>
                          <th className="px-2 py-1 text-right text-xs font-semibold text-slate-500">
                            V. Total
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Período
                          </th>
                        </tr>
                      </thead>
                      <tbody>
                        {ent.items.map((i) => (
                          <tr key={`${ent.ente}-${i.nro}`} className="border-b border-slate-100 hover:bg-slate-25">
                            <td className="px-2 py-1 text-xs text-slate-600 font-mono">
                              {i.nro}
                            </td>
                            <td className="px-2 py-1 text-xs text-slate-700">
                              {i.partida_presupuestaria ?? "—"}
                            </td>
                            <td className="px-2 py-1 text-xs text-slate-700 font-mono">
                              {i.cpc ?? "—"}
                            </td>
                            <td className="px-2 py-1 text-xs text-slate-700">
                              {i.tipo_compra ?? "—"}
                            </td>
                            <td className="px-2 py-1 text-xs text-slate-700">
                              {i.tipo_regimen ?? "—"}
                            </td>
                            <td className="px-2 py-1 text-xs text-slate-700">
                              {i.fondo_bid ?? "—"}
                            </td>
                            <td className="px-2 py-1 text-xs text-slate-700">
                              {i.tipo_presupuesto ?? "—"}
                            </td>
                            <td className="px-2 py-1 text-xs text-slate-700">
                              {i.tipo_producto ?? "—"}
                            </td>
                            <td className="px-2 py-1 text-xs text-center text-slate-700">
                              {(() => {
                                if (!i.catalogo_electronico) return "No";
                                const orden = ordenCatalogoDe(i.codigo_proceso);
                                if (
                                  orden === null ||
                                  onAbrirCatalogo === undefined ||
                                  orden.oc_id == null ||
                                  orden.t_catalogo == null
                                ) {
                                  return "Sí";
                                }
                                const ocId = orden.oc_id;
                                const tCatalogo = orden.t_catalogo;
                                return (
                                  <button
                                    type="button"
                                    onClick={() => onAbrirCatalogo(ocId, tCatalogo)}
                                    className="text-emerald-700 hover:underline"
                                    title={`Abrir la orden ${orden.codigo} en Catálogos`}
                                  >
                                    Sí · Ver
                                  </button>
                                );
                              })()}
                            </td>
                            <td className="px-2 py-1 text-xs text-slate-700">
                              {i.procedimiento ?? "—"}
                            </td>
                            <td className="px-2 py-1 text-xs text-slate-700 max-w-[240px]">
                              <div className="truncate">{i.descripcion ?? "—"}</div>
                              {i.objeto_proceso ? (
                                <div className="truncate text-[11px] text-slate-500" title={i.objeto_proceso}>
                                  Objeto: {i.objeto_proceso}
                                </div>
                              ) : null}
                            </td>
                            <td className="px-2 py-1 text-xs text-right text-slate-700">
                              {i.cantidad?.toFixed(2) ?? "—"}
                            </td>
                            <td className="px-2 py-1 text-xs text-slate-700">
                              {i.unidad_medida ?? "—"}
                            </td>
                            <td className="px-2 py-1 text-xs text-right text-slate-700">
                              {formatearUSD(i.costo_unitario ?? 0)}
                            </td>
                            <td className="px-2 py-1 text-xs text-right text-slate-700 font-semibold">
                              {formatearUSD(i.valor_total ?? 0)}
                            </td>
                            <td className="px-2 py-1 text-xs text-slate-700">
                              {i.periodo ?? "—"}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                      <tfoot className="bg-slate-100">
                        <tr>
                          <td className="px-2 py-1 text-right text-xs font-bold text-slate-700" colSpan={14}>
                            Subtotal ente:
                          </td>
                          <td className="px-2 py-1 text-right text-xs font-bold text-slate-700">
                            {formatearUSD(ent.total_ejecutado)}
                          </td>
                          <td className="px-2 py-1 text-right text-xs text-slate-700">
                            —
                          </td>
                          <td className="px-2 py-1 text-right text-xs text-slate-700">
                            —
                          </td>
                        </tr>
                      </tfoot>
                    </table>
                  </div>
                </>
              ) : null}

              {/* Tabla Catálogo Electrónico */}
              {(ent.items_catalogo ?? []).length > 0 ? (
                <>
                  <h4 className="mt-6 mb-2 text-sm font-semibold text-slate-700">
                    Catálogo Electrónico ({ent.total_items_catalogo ?? 0}{" "}
                    órdenes)
                  </h4>
                  <div className="overflow-x-auto">
                    <table className="w-full text-sm">
                      <thead className="bg-emerald-50">
                        <tr>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Nro.
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Código CE
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Objeto de contratación
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Proveedor
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Tipo de catálogo
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Estado
                          </th>
                          <th className="px-2 py-1 text-right text-xs font-semibold text-slate-500">
                            Monto
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Emisión
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500" />
                        </tr>
                      </thead>
                      <tbody>
                        {(ent.items_catalogo ?? []).map((i) => {
                          const orden = ordenCatalogoDe(i.codigo_proceso);
                          return (
                            <tr
                              key={`${ent.ente}-ce-${i.nro}-${i.codigo_proceso ?? ""}`}
                              className="border-b border-slate-100 hover:bg-slate-50"
                            >
                              <td className="px-2 py-1 text-xs text-slate-600 font-mono">
                                {i.nro}
                              </td>
                              <td className="px-2 py-1 text-xs text-slate-700 font-mono">
                                {orden?.codigo ?? i.codigo_proceso ?? "—"}
                              </td>
                              <td className="px-2 py-1 text-xs text-slate-700 max-w-[280px]">
                                <div className="truncate" title={orden?.objeto ?? i.objeto_proceso ?? undefined}>
                                  {orden?.objeto ?? i.objeto_proceso ?? i.descripcion ?? "—"}
                                </div>
                              </td>
                              <td className="px-2 py-1 text-xs text-slate-700">
                                {orden?.proveedor ?? "—"}
                              </td>
                              <td className="px-2 py-1 text-xs text-slate-700">
                                {orden?.tipo_catalogo ?? i.tipo_producto ?? "—"}
                              </td>
                              <td className="px-2 py-1 text-xs text-slate-700">
                                {orden?.estado ?? "—"}
                              </td>
                              <td className="px-2 py-1 text-right text-xs text-slate-700">
                                {formatearUSD(i.valor_total ?? orden?.monto ?? null)}
                              </td>
                              <td className="px-2 py-1 text-xs text-slate-700 whitespace-nowrap">
                                {orden?.fecha_emision ?? i.periodo ?? "—"}
                              </td>
                              <td className="px-2 py-1 text-xs">
                                {orden != null &&
                                onAbrirCatalogo !== undefined &&
                                orden.oc_id != null &&
                                orden.t_catalogo != null ? (
                                  <button
                                    type="button"
                                    onClick={() =>
                                      onAbrirCatalogo(orden.oc_id as string, orden.t_catalogo as string)
                                    }
                                    className="text-emerald-700 hover:underline"
                                  >
                                    Ver
                                  </button>
                                ) : null}
                              </td>
                            </tr>
                          );
                        })}
                      </tbody>
                      <tfoot>
                        <tr className="bg-slate-50">
                          <td colSpan={6} className="px-2 py-1 text-right text-xs font-semibold text-slate-700">
                            Total Catálogo Electrónico
                          </td>
                          <td className="px-2 py-1 text-right text-xs font-semibold text-slate-700">
                            {formatearUSD(ent.total_catalogo ?? 0)}
                          </td>
                          <td colSpan={2} />
                        </tr>
                      </tfoot>
                    </table>
                  </div>
                </>
              ) : null}

              {/* Tabla Ínfima Cuantía */}
              {ent.items_infima_cuantia.length > 0 ? (
                <>
                  <h4 className="mt-6 mb-2 text-sm font-semibold text-slate-700">
                    Ínfima Cuantía (apartado aparte)
                  </h4>
                  <div className="overflow-x-auto">
                    <table className="w-full text-sm">
                      <thead className="bg-amber-50">
                        <tr>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Nro.
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            CPC
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Descripción
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Procedimiento
                          </th>
                          <th className="px-2 py-1 text-right text-xs font-semibold text-slate-500">
                            Cant.
                          </th>
                          <th className="px-2 py-1 text-right text-xs font-semibold text-slate-500">
                            Costo U.
                          </th>
                          <th className="px-2 py-1 text-right text-xs font-semibold text-slate-500">
                            V. Total
                          </th>
                          <th className="px-2 py-1 text-left text-xs font-semibold text-slate-500">
                            Período
                          </th>
                        </tr>
                      </thead>
                      <tbody>
                        {ent.items_infima_cuantia.map((i) => (
                          <tr key={`${ent.ente}-inf-${i.nro}`} className="border-b border-slate-100 hover:bg-slate-25">
                            <td className="px-2 py-1 text-xs text-slate-600 font-mono">
                              {i.nro}
                            </td>
                            <td className="px-2 py-1 text-xs text-slate-700 font-mono">
                              {i.cpc ?? "—"}
                            </td>
                            <td className="px-2 py-1 text-xs text-slate-700 max-w-[240px]">
                              <div className="truncate">{i.descripcion ?? "—"}</div>
                              {i.objeto_proceso ? (
                                <div className="truncate text-[11px] text-slate-500" title={i.objeto_proceso}>
                                  Objeto: {i.objeto_proceso}
                                </div>
                              ) : null}
                            </td>
                            <td className="px-2 py-1 text-xs text-slate-700">
                              {i.procedimiento ?? "—"}
                            </td>
                            <td className="px-2 py-1 text-xs text-right text-slate-700">
                              {i.cantidad?.toFixed(2) ?? "—"}
                            </td>
                            <td className="px-2 py-1 text-xs text-right text-slate-700">
                              {formatearUSD(i.costo_unitario ?? 0)}
                            </td>
                            <td className="px-2 py-1 text-xs text-right text-slate-700 font-semibold">
                              {formatearUSD(i.valor_total ?? 0)}
                            </td>
                            <td className="px-2 py-1 text-xs text-slate-700">
                              {i.periodo ?? "—"}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                      <tfoot className="bg-amber-50">
                        <tr>
                          <td className="px-2 py-1 text-right text-xs font-bold text-slate-700" colSpan={5}>
                            Subtotal Ínfima Cuantía:
                          </td>
                          <td className="px-2 py-1 text-right text-xs font-bold text-slate-700">
                            —
                          </td>
                          <td className="px-2 py-1 text-right text-xs font-bold text-slate-700">
                            {formatearUSD(ent.total_infima_cuantia)}
                          </td>
                          <td className="px-2 py-1 text-right text-xs text-slate-700">
                            —
                          </td>
                        </tr>
                      </tfoot>
                    </table>
                  </div>
                </>
              ) : null}
            </section>
          ))}
        </div>
      </section>
      <BarraProgreso
        visible={cargando}
        porcentaje={porcentajeProgreso}
        texto={textoProgreso}
      />
    </div>
  );
}

const claseInput =
  "mt-1 w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 disabled:cursor-not-allowed disabled:bg-slate-100";
const claseEtiqueta = "block text-xs font-medium text-slate-600";

/** Tarjeta pequeña de una métrica de la consulta. */
function Metrica({ etiqueta, valor }: { etiqueta: string; valor: string }) {
  return (
    <div className="rounded-md border border-slate-200 bg-slate-50 px-3 py-2">
      <div className="text-xs font-medium text-slate-500">{etiqueta}</div>
      <div className="text-sm font-semibold text-slate-900">{valor}</div>
    </div>
  );
}

/**
 * Barra de progreso inferior de la consulta PAC: con porcentaje cuando ya
 * se conocen los procesos, indeterminada mientras solo se está buscando.
 */
function BarraProgreso({
  visible,
  porcentaje,
  texto,
}: {
  visible: boolean;
  porcentaje: number | null;
  texto: string;
}) {
  if (!visible) return null;
  const pct =
    porcentaje === null
      ? null
      : Math.round(Math.min(100, Math.max(0, porcentaje * 100)));
  return (
    <div
      role="status"
      aria-live="polite"
      className="shrink-0 border-t border-slate-200 bg-white px-4 py-2"
    >
      <div className="flex items-center justify-between gap-2 text-xs text-slate-600">
        <span className="truncate">{texto}</span>
        {pct !== null ? (
          <span className="shrink-0 font-medium">{pct}%</span>
        ) : null}
      </div>
      <div className="mt-1 h-2 overflow-hidden rounded-full bg-slate-100">
        {pct === null ? (
          <div className="h-full w-1/4 animate-pulse rounded-full bg-emerald-700" />
        ) : (
          <div
            className="h-full rounded-full bg-emerald-700 transition-all duration-300"
            style={{ width: `${Math.max(3, pct)}%` }}
          />
        )}
      </div>
    </div>
  );
}
