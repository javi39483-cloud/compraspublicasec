import { useEffect, useState } from "react";
import {
  aCommandError,
  buscarOrdenesCatalogo,
  buscarOrdenesCatalogoAuto,
  detalleOrdenCatalogo,
  elegirRutaGuardadoPacExcel,
  guardarTextoArchivo,
  iniciarCaptchaCatalogo,
} from "../lib/api";
import {
  nombreExcelCatalogo,
  ordenesCatalogoAExcelXml,
} from "../lib/catalogoExcel";
import type {
  BusquedaOrdenesCe,
  CommandError,
  DetalleOrdenCe,
  OrdenCompraCe,
} from "../lib/types";
import { formatearUSD } from "../lib/format";
import { CLASE_BOTON_PRIMARIO, CLASE_BOTON_SECUNDARIO } from "./clases";
import { AutocompletarEntidad } from "./AutocompletarEntidad";
import { CatalogoDetail } from "./CatalogoDetail";
import { StateBanner } from "./StateBanner";

const FOCO =
  "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-emerald-700";
const claseInput = `w-full rounded-md border border-slate-300 px-3 py-2 text-base md:text-sm ${FOCO}`;
const claseEtiqueta = "mb-1 block text-sm font-medium text-slate-700";

interface Periodo {
  desde: string;
  hasta: string;
  etiqueta: string;
}

interface CatalogoViewProps {
  /** Orden que se abre directamente al entrar (llegada desde el PAC). */
  ordenInicial?: { oc_id: string; t_catalogo: string } | null;
}

const TIPOS = [
  { valor: "", texto: "Todos" },
  { valor: "1", texto: "Bienes, Servicios y Vigencia tecnológica" },
  { valor: "2", texto: "Catálogo Inclusivo" },
  { valor: "3", texto: "Medicamentos" },
  { valor: "4", texto: "Alimentación Escolar" },
];

const ESTADOS = [
  { valor: "", texto: "Todos" },
  { valor: "1", texto: "Revisada" },
  { valor: "LP", texto: "Liquidación Parcial" },
  { valor: "T", texto: "Liquidada" },
  { valor: "SE", texto: "Sin efecto" },
];

/**
 * Vista «Catálogos»: consulta pública de órdenes de compra del Catálogo
 * Electrónico. El CAPTCHA del portal se resuelve con el OCR local de la app
 * (modo automático) o, si falla, lo resuelve la persona usuaria: la app
 * muestra la imagen y envía el texto escrito. El año se cubre en tres
 * períodos de cuatro meses, cada uno con su CAPTCHA.
 */
export function CatalogoView({ ordenInicial = null }: CatalogoViewProps) {
  const [entidad, setEntidad] = useState("");
  const [rucEntidad, setRucEntidad] = useState<string | null>(null);
  const [anio, setAnio] = useState(String(new Date().getFullYear()));
  const [tipo, setTipo] = useState("");
  const [estado, setEstado] = useState("");
  const [codigo, setCodigo] = useState("");
  const [automatico, setAutomatico] = useState(true);
  const [captcha, setCaptcha] = useState<{ token: string; imagen: string } | null>(
    null,
  );
  const [textoCaptcha, setTextoCaptcha] = useState("");
  const [periodo, setPeriodo] = useState<Periodo | null>(null);
  const [ordenes, setOrdenes] = useState<{ periodo: string; orden: OrdenCompraCe }[]>(
    [],
  );
  const [cargando, setCargando] = useState(false);
  const [progreso, setProgreso] = useState("");
  const [periodoActivo, setPeriodoActivo] = useState<string | null>(null);
  const [error, setError] = useState<CommandError | null>(null);

  // El portal admite como máximo 4 meses por búsqueda: el año se cubre en
  // tres períodos, cada uno con su propio CAPTCHA.
  const periodos: Periodo[] = [
    {
      desde: `${anio}-01-01`,
      hasta: `${anio}-04-30`,
      etiqueta: `1er período ${anio} (01/01–30/04)`,
    },
    {
      desde: `${anio}-05-01`,
      hasta: `${anio}-08-31`,
      etiqueta: `2do período ${anio} (01/05–31/08)`,
    },
    {
      desde: `${anio}-09-01`,
      hasta: `${anio}-12-31`,
      etiqueta: `3er período ${anio} (01/09–31/12)`,
    },
  ];

  /** Criterios de búsqueda del período con las variables de la vista. */
  function consultaDe(p: Periodo): BusquedaOrdenesCe {
    const limpio = entidad.trim();
    const esRuc = /^\d{13}$/.test(limpio);
    const rucEfectivo = esRuc ? limpio : (rucEntidad ?? null);
    return {
      entidad: esRuc || limpio === "" ? null : limpio,
      ruc: rucEfectivo,
      estado: estado === "" ? null : estado,
      tipo: tipo === "" ? null : tipo,
      codigo: codigo.trim() === "" ? null : codigo.trim(),
      desde: p.desde,
      hasta: p.hasta,
    };
  }

  /** Suma resultados sin duplicar órdenes ya listadas. */
  function agregar(nuevas: OrdenCompraCe[], etiqueta: string): void {
    setOrdenes((prev) => {
      const vistos = new Set(prev.map((o) => o.orden.codigo));
      return [
        ...prev,
        ...nuevas
          .filter((o) => !vistos.has(o.codigo))
          .map((orden) => ({ periodo: etiqueta, orden })),
      ];
    });
  }

  /** Consulta un período resolviendo el CAPTCHA con OCR. `false` si falló. */
  async function buscarPeriodoAuto(p: Periodo): Promise<boolean> {
    setPeriodoActivo(p.desde);
    try {
      setCargando(true);
      setError(null);
      const res = await buscarOrdenesCatalogoAuto(consultaDe(p), 5);
      agregar(res, p.etiqueta);
      return true;
    } catch (e) {
      setError(
        aCommandError(e, "No se pudo consultar el catálogo automáticamente."),
      );
      return false;
    } finally {
      setPeriodoActivo(null);
      setCargando(false);
    }
  }

  /** Recorre los tres períodos del año en modo automático. */
  async function buscarAnioAuto(): Promise<void> {
    setError(null);
    for (let i = 0; i < periodos.length; i++) {
      setProgreso(`Consultando ${periodos[i].etiqueta} (${i + 1}/${periodos.length})…`);
      const ok = await buscarPeriodoAuto(periodos[i]);
      if (!ok) break;
    }
    setProgreso("");
  }

  /** Abre una consulta nueva para el período y trae su CAPTCHA. */
  async function pedirCaptcha(p: Periodo): Promise<void> {
    setError(null);
    setPeriodo(p);
    setCaptcha(null);
    setTextoCaptcha("");
    try {
      setCargando(true);
      const c = await iniciarCaptchaCatalogo();
      setCaptcha({ token: c.token, imagen: c.imagen_png_base64 });
    } catch (e) {
      setError(aCommandError(e, "No se pudo obtener el CAPTCHA del catálogo."));
    } finally {
      setCargando(false);
    }
  }

  /** Envía la búsqueda del período con el CAPTCHA escrito por la persona. */
  async function enviarCaptcha(): Promise<void> {
    if (captcha === null || periodo === null || textoCaptcha.trim() === "") return;
    try {
      setCargando(true);
      setError(null);
      const res = await buscarOrdenesCatalogo(
        captcha.token,
        textoCaptcha,
        consultaDe(periodo),
      );
      agregar(res, periodo.etiqueta);
      setCaptcha(null);
      setTextoCaptcha("");
    } catch (e) {
      setError(aCommandError(e, "No se pudo consultar el catálogo."));
      // La sesión del CAPTCHA es de un solo uso: se pide otra imagen.
      setCaptcha(null);
    } finally {
      setCargando(false);
    }
  }

  const [guardandoExcel, setGuardandoExcel] = useState(false);
  const [detalle, setDetalle] = useState<DetalleOrdenCe | null>(null);

  /** Abre el detalle público de una orden (sin CAPTCHA). */
  async function abrirDetallePorId(
    ocId: string,
    tCatalogo: string,
  ): Promise<void> {
    try {
      setError(null);
      setDetalle(await detalleOrdenCatalogo(ocId, tCatalogo));
    } catch (e) {
      setError(aCommandError(e, "No se pudo abrir el detalle de la orden."));
    }
  }

  function abrirDetalle(o: OrdenCompraCe): void {
    if (o.oc_id == null || o.t_catalogo == null) return;
    void abrirDetallePorId(o.oc_id, o.t_catalogo);
  }

  // Orden indicada desde otra vista (PAC): se abre su detalle al entrar.
  useEffect(() => {
    if (ordenInicial !== null) {
      void abrirDetallePorId(ordenInicial.oc_id, ordenInicial.t_catalogo);
    }
    // Solo al entrar con una orden indicada.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ordenInicial]);

  /** Descarga las órdenes consultadas en Excel: selector de ruta en
   * escritorio, descarga directa en la versión web. */
  async function descargarExcel(): Promise<void> {
    if (ordenes.length === 0 || guardandoExcel) return;
    const contenido = ordenesCatalogoAExcelXml(
      ordenes,
      new Date().toLocaleString(),
    );
    const nombre = nombreExcelCatalogo(anio);
    try {
      setGuardandoExcel(true);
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
      setError(aCommandError(e, "No se pudo guardar el Excel del catálogo."));
    } finally {
      setGuardandoExcel(false);
    }
  }

  const totalCatalogo = ordenes.reduce(
    (suma, o) => suma + (o.orden.monto ?? 0),
    0,
  );

  if (detalle !== null) {
    return (
      <CatalogoDetail detalle={detalle} onCerrar={() => setDetalle(null)} />
    );
  }

  return (
    <section className="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <div className="px-6 pt-5">
        <h2 className="text-xl font-semibold text-slate-900">
          Catálogos electrónicos
        </h2>
        <p className="mt-1 text-sm text-slate-600">
          Órdenes de compra del Catálogo Electrónico del SERCOP. El CAPTCHA del
          portal se resuelve automáticamente con OCR local; si falla, la app te
          muestra la imagen para que la resuelvas tú. El año se consulta en tres
          períodos de cuatro meses.
        </p>

        <div className="mt-4 flex flex-wrap items-end gap-2">
          <div className="min-w-64 flex-1">
            <AutocompletarEntidad
              id="ce-entidad"
              label="Entidad (nombre o RUC)"
              value={entidad}
              onChange={(v) => { setEntidad(v); setRucEntidad(null); }}
              onSelect={(ent) => { setEntidad(ent.rs_entidad); setRucEntidad(ent.ruc_entidad ?? null); }}
              disabled={cargando}
              inputClassName={claseInput}
              labelClassName={claseEtiqueta}
              placeholder="Escribe nombre o RUC (filtra al escribir)"
            />
          </div>
          <div className="w-28">
            <label htmlFor="ce-anio" className={claseEtiqueta}>
              Año
            </label>
            <input
              id="ce-anio"
              type="number"
              min={2000}
              max={2100}
              value={anio}
              disabled={cargando}
              onChange={(e) => setAnio(e.currentTarget.value)}
              className={claseInput}
            />
          </div>
          <div className="w-56">
            <label htmlFor="ce-tipo" className={claseEtiqueta}>
              Tipo de catálogo
            </label>
            <select
              id="ce-tipo"
              value={tipo}
              disabled={cargando}
              onChange={(e) => setTipo(e.currentTarget.value)}
              className={claseInput}
            >
              {TIPOS.map((t) => (
                <option key={t.valor} value={t.valor}>
                  {t.texto}
                </option>
              ))}
            </select>
          </div>
          <div className="w-44">
            <label htmlFor="ce-estado" className={claseEtiqueta}>
              Estado
            </label>
            <select
              id="ce-estado"
              value={estado}
              disabled={cargando}
              onChange={(e) => setEstado(e.currentTarget.value)}
              className={claseInput}
            >
              {ESTADOS.map((t) => (
                <option key={t.valor} value={t.valor}>
                  {t.texto}
                </option>
              ))}
            </select>
          </div>
          <div className="w-56">
            <label htmlFor="ce-codigo" className={claseEtiqueta}>
              Código de la orden
            </label>
            <input
              id="ce-codigo"
              type="text"
              value={codigo}
              disabled={cargando}
              onChange={(e) => setCodigo(e.currentTarget.value)}
              placeholder="CE-20260003143378"
              className={claseInput}
            />
          </div>
        </div>

        <div className="mt-3 flex flex-wrap items-center gap-2">
          <label className="flex items-center gap-2 text-sm text-slate-700">
            <input
              type="checkbox"
              checked={automatico}
              disabled={cargando}
              onChange={(e) => setAutomatico(e.currentTarget.checked)}
              className={FOCO}
            />
            Resolver CAPTCHA automáticamente (OCR)
          </label>
          {periodos.map((p) => (
            <button
              key={p.desde}
              type="button"
              disabled={cargando}
              onClick={() =>
                automatico ? void buscarPeriodoAuto(p) : void pedirCaptcha(p)
              }
              className={CLASE_BOTON_SECUNDARIO}
            >
              {periodoActivo === p.desde
                ? "Consultando…"
                : `Consultar ${p.etiqueta}`}
            </button>
          ))}
          {automatico ? (
            <button
              type="button"
              disabled={cargando}
              onClick={() => void buscarAnioAuto()}
              className={CLASE_BOTON_PRIMARIO}
            >
              {cargando ? "Consultando…" : "Consultar todo el año"}
            </button>
          ) : null}
        </div>

        {progreso !== "" ? (
          <p className="mt-2 text-sm text-slate-600">{progreso}</p>
        ) : null}

        {error !== null ? (
          <div className="mt-3">
            <StateBanner tipo="error" mensaje={error.mensaje} />
          </div>
        ) : null}

        {captcha !== null && periodo !== null ? (
          <div className="mt-4 rounded-lg border border-slate-200 bg-slate-50 p-4">
            <p className="text-sm font-medium text-slate-700">
              CAPTCHA para {periodo.etiqueta}: escribe el texto de la imagen.
            </p>
            <div className="mt-2 flex flex-wrap items-end gap-3">
              {/* Imagen del CAPTCHA tal como la entrega el portal. */}
              <img
                src={`data:image/png;base64,${captcha.imagen}`}
                alt="CAPTCHA del catálogo"
                className="h-14 rounded border border-slate-300 bg-white"
              />
              <div className="w-48">
                <label htmlFor="ce-captcha" className={claseEtiqueta}>
                  Texto del CAPTCHA
                </label>
                <input
                  id="ce-captcha"
                  type="text"
                  value={textoCaptcha}
                  disabled={cargando}
                  onChange={(e) => setTextoCaptcha(e.currentTarget.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") void enviarCaptcha();
                  }}
                  className={claseInput}
                  autoComplete="off"
                />
              </div>
              <button
                type="button"
                disabled={cargando || textoCaptcha.trim() === ""}
                onClick={() => void enviarCaptcha()}
                className={CLASE_BOTON_PRIMARIO}
              >
                {cargando ? "Consultando…" : "Buscar órdenes"}
              </button>
              <button
                type="button"
                disabled={cargando}
                onClick={() => void pedirCaptcha(periodo)}
                className={CLASE_BOTON_SECUNDARIO}
              >
                Otra imagen
              </button>
            </div>
          </div>
        ) : null}

        {ordenes.length > 0 ? (
          <>
            <div className="mt-4 flex items-center justify-between">
              <h3 className="text-sm font-semibold text-slate-800">
                {ordenes.length} órdenes de catálogo
              </h3>
              <div className="flex items-center gap-3">
                <span className="text-sm font-semibold text-emerald-800">
                  Total: {formatearUSD(totalCatalogo)}
                </span>
                <button
                  type="button"
                  onClick={() => void descargarExcel()}
                  disabled={guardandoExcel}
                  className={CLASE_BOTON_SECUNDARIO}
                >
                  {guardandoExcel ? "Guardando…" : "Descargar Excel"}
                </button>
              </div>
            </div>
                        <div className="md:hidden space-y-3 mt-2">
              {ordenes.map(({ periodo: etiqueta, orden }) => (
                <button
                  key={`${orden.codigo}-${etiqueta}-m`}
                  type="button"
                  onClick={() => void abrirDetalle(orden)}
                  className="w-full rounded-lg border border-slate-200 bg-white p-3 text-left shadow-sm active:bg-slate-50"
                >
                  <div className="flex items-start justify-between gap-2">
                    <span className="min-w-0 font-mono text-[11px] text-slate-600 break-all">{orden.codigo}</span>
                    <span className="shrink-0 text-sm font-semibold text-emerald-800">{orden.monto === null ? "-" : formatearUSD(orden.monto)}</span>
                  </div>
                  <p className="mt-1 text-sm font-medium text-slate-900">{orden.tipo_catalogo} - {orden.estado}</p>
                  <p className="mt-1 text-xs text-slate-600">{orden.entidad}</p>
                  <p className="mt-1 text-xs text-slate-500">{orden.proveedor}</p>
                  <div className="mt-1 flex flex-wrap gap-2 text-[11px] text-slate-500">
                    <span>{etiqueta}</span>
                    <span>{orden.fecha_emision}</span>
                  </div>
                </button>
              ))}
            </div>
            <div className="hidden md:block">
<div className="mt-2 overflow-x-auto rounded-lg border border-slate-200">
              <table className="w-full text-left text-xs">
                <thead className="bg-slate-100">
                  <tr>
                    {["Período", "Código", "Entidad", "Tipo", "Estado", "Proveedor", "Monto", "Emisión"].map(
                      (h) => (
                        <th key={h} className="px-2 py-2 font-semibold text-slate-600">
                          {h}
                        </th>
                      ),
                    )}
                  </tr>
                </thead>
                <tbody>
                  {ordenes.map(({ periodo: etiqueta, orden }) => (
                    <tr
                      key={`${orden.codigo}-${etiqueta}`}
                      onClick={() => void abrirDetalle(orden)}
                      title={
                        orden.oc_id != null && orden.t_catalogo != null
                          ? "Ver el detalle de la orden"
                          : undefined
                      }
                      className={`border-t border-slate-100 hover:bg-slate-50 ${
                        orden.oc_id != null && orden.t_catalogo != null
                          ? "cursor-pointer"
                          : ""
                      }`}
                    >
                      <td className="px-2 py-1 text-slate-500">{etiqueta}</td>
                      <td className="px-2 py-1 font-mono text-slate-700">{orden.codigo}</td>
                      <td className="px-2 py-1 text-slate-700 max-w-[220px] truncate" title={orden.entidad}>
                        {orden.entidad}
                      </td>
                      <td className="px-2 py-1 text-slate-700">{orden.tipo_catalogo}</td>
                      <td className="px-2 py-1 text-slate-700">{orden.estado}</td>
                      <td className="px-2 py-1 text-slate-700 max-w-[200px] truncate" title={orden.proveedor}>
                        {orden.proveedor}
                      </td>
                      <td className="px-2 py-1 text-right font-semibold text-slate-800">
                        {orden.monto === null ? "—" : formatearUSD(orden.monto)}
                      </td>
                      <td className="px-2 py-1 text-slate-600">{orden.fecha_emision}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            </div>
          </>
        ) : null}
      </div>
    </section>
  );
}
