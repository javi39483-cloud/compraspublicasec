import { abrirEnlace } from "../lib/api";
import { formatearUSD } from "../lib/format";
import type { DetalleOrdenCe } from "../lib/types";
import { CLASE_BOTON_SECUNDARIO } from "./clases";

const URL_DETALLE =
  "https://ordenesdecompracatalogo.compraspublicas.gob.ec/obtener_detalle_orden";

interface CatalogoDetailProps {
  detalle: DetalleOrdenCe;
  onCerrar: () => void;
}

/**
 * Detalle público de una orden de compra del catálogo, con la misma idea
 * que la ficha de un proceso en Buscar: cabecera, datos generales, ítems y
 * totales. La información se descarga del portal público (sin CAPTCHA).
 */
export function CatalogoDetail({ detalle, onCerrar }: CatalogoDetailProps) {
  return (
    <section className="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <div className="px-6 pt-5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-xl font-semibold text-slate-900">
              Orden {detalle.codigo ?? `${detalle.oc_id}/${detalle.t_catalogo}`}
            </h2>
            <p className="mt-1 text-sm text-slate-600">
              {detalle.estado ?? "Sin estado"} · Emitida el{" "}
              {detalle.fecha_emision ?? "—"}
            </p>
          </div>
          <div className="flex gap-2">
            <button
              type="button"
              className={CLASE_BOTON_SECUNDARIO}
              onClick={() =>
                void abrirEnlace(
                  `${URL_DETALLE}/${detalle.oc_id}/${detalle.t_catalogo}`,
                )
              }
            >
              Ver en el portal
            </button>
            <button
              type="button"
              className={CLASE_BOTON_SECUNDARIO}
              onClick={onCerrar}
            >
              Volver
            </button>
          </div>
        </div>

        <dl className="mt-4 grid grid-cols-2 gap-3 text-sm lg:grid-cols-4">
          <Dato etiqueta="Entidad" valor={detalle.entidad} />
          <Dato etiqueta="RUC entidad" valor={detalle.ruc_entidad} />
          <Dato etiqueta="Proveedor" valor={detalle.proveedor} />
          <Dato etiqueta="RUC proveedor" valor={detalle.ruc_proveedor} />
          <Dato etiqueta="Nombre comercial" valor={detalle.nombre_comercial} />
          <Dato etiqueta="Subtotal" valor={formatearUSD(detalle.subtotal)} />
          <Dato etiqueta="IVA" valor={formatearUSD(detalle.iva)} />
          <Dato etiqueta="Total" valor={formatearUSD(detalle.total)} />
        </dl>

        <h3 className="mt-5 text-sm font-semibold text-slate-800">
          Ítems ({detalle.items.length})
        </h3>
        <div className="mt-2 overflow-x-auto rounded-lg border border-slate-200">
          <table className="w-full text-left text-xs">
            <thead className="bg-slate-100">
              <tr>
                {[
                  "CPC",
                  "Descripción",
                  "Cant.",
                  "V. unitario",
                  "Desc.",
                  "Subtotal",
                  "Imp.",
                  "Total",
                ].map((h) => (
                  <th key={h} className="px-2 py-2 font-semibold text-slate-600">
                    {h}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {detalle.items.map((item, i) => (
                <tr
                  key={`${item.cpc ?? "item"}-${i}`}
                  className="border-t border-slate-100 align-top"
                >
                  <td className="px-2 py-1.5 font-mono text-slate-700">
                    {item.cpc ?? "—"}
                  </td>
                  <td className="max-w-[420px] px-2 py-1.5 text-slate-700">
                    {item.descripcion}
                  </td>
                  <td className="px-2 py-1.5 text-right">{item.cantidad ?? "—"}</td>
                  <td className="px-2 py-1.5 text-right">
                    {formatearUSD(item.valor_unitario)}
                  </td>
                  <td className="px-2 py-1.5 text-right">
                    {formatearUSD(item.descuento)}
                  </td>
                  <td className="px-2 py-1.5 text-right">
                    {formatearUSD(item.subtotal)}
                  </td>
                  <td className="px-2 py-1.5 text-right">{item.impuesto ?? "—"}</td>
                  <td className="px-2 py-1.5 text-right font-semibold">
                    {formatearUSD(item.valor_total)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>

        {detalle.numero_items !== null ? (
          <p className="mt-2 text-xs text-slate-500">
            El portal declara {detalle.numero_items} ítem(s) en esta orden.
          </p>
        ) : null}
      </div>
    </section>
  );
}

/** Campo etiqueta/valor del detalle. */
function Dato({ etiqueta, valor }: { etiqueta: string; valor: string | null }) {
  return (
    <div>
      <dt className="text-xs font-medium text-slate-500">{etiqueta}</dt>
      <dd className="text-slate-800">{valor ?? "—"}</dd>
    </div>
  );
}
