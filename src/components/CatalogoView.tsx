import { useState } from "react";
import {
  aCommandError,
  buscarOrdenesCatalogo,
  iniciarCaptchaCatalogo,
} from "../lib/api";
import type { CommandError, OrdenCompraCe } from "../lib/types";
import { formatearUSD } from "../lib/format";
import { CLASE_BOTON_PRIMARIO, CLASE_BOTON_SECUNDARIO } from "./clases";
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

/**
 * Vista «Catálogos»: consulta pública de órdenes de compra del Catálogo
 * Electrónico. El CAPTCHA del portal lo resuelve la persona usuaria: la
 * app muestra la imagen y envía el texto escrito. El año se cubre en dos
 * períodos (01/01–30/06 y 01/07–31/12), cada uno con su CAPTCHA.
 */
export function CatalogoView() {
  const [entidad, setEntidad] = useState("");
  const [anio, setAnio] = useState(String(new Date().getFullYear()));
  const [captcha, setCaptcha] = useState<{ token: string; imagen: string } | null>(
    null,
  );
  const [textoCaptcha, setTextoCaptcha] = useState("");
  const [periodo, setPeriodo] = useState<Periodo | null>(null);
  const [ordenes, setOrdenes] = useState<{ periodo: string; orden: OrdenCompraCe }[]>(
    [],
  );
  const [cargando, setCargando] = useState(false);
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
    const esRuc = /^\d{13}$/.test(entidad.trim());
    try {
      setCargando(true);
      setError(null);
      const res = await buscarOrdenesCatalogo(captcha.token, textoCaptcha, {
        entidad: esRuc || entidad.trim() === "" ? null : entidad.trim(),
        ruc: esRuc ? entidad.trim() : null,
        estado: null,
        tipo: null,
        codigo: null,
        desde: periodo.desde,
        hasta: periodo.hasta,
      });
      setOrdenes((prev) => [
        ...prev,
        ...res.map((orden) => ({ periodo: periodo.etiqueta, orden })),
      ]);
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

  const totalCatalogo = ordenes.reduce(
    (suma, o) => suma + (o.orden.monto ?? 0),
    0,
  );

  return (
    <section className="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <div className="px-6 pt-5">
        <h2 className="text-xl font-semibold text-slate-900">
          Catálogos electrónicos
        </h2>
        <p className="mt-1 text-sm text-slate-600">
          Órdenes de compra del Catálogo Electrónico del SERCOP. El CAPTCHA del
          portal lo resuelves tú: la app te muestra la imagen y envía el texto
          que escribas. El año se consulta en dos períodos, cada uno con su
          CAPTCHA.
        </p>

        <div className="mt-4 flex flex-wrap items-end gap-2">
          <div className="min-w-64 flex-1">
            <label htmlFor="ce-entidad" className={claseEtiqueta}>
              Entidad (nombre o RUC)
            </label>
            <input
              id="ce-entidad"
              type="text"
              value={entidad}
              disabled={cargando}
              onChange={(e) => setEntidad(e.currentTarget.value)}
              placeholder="0160048390001"
              className={claseInput}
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
          {periodos.map((p) => (
            <button
              key={p.desde}
              type="button"
              disabled={cargando}
              onClick={() => void pedirCaptcha(p)}
              className={CLASE_BOTON_SECUNDARIO}
            >
              Consultar {p.etiqueta}
            </button>
          ))}
        </div>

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
              <span className="text-sm font-semibold text-emerald-800">
                Total: {formatearUSD(totalCatalogo)}
              </span>
            </div>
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
                      className="border-t border-slate-100 hover:bg-slate-50"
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
          </>
        ) : null}
      </div>
    </section>
  );
}
