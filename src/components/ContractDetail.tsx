import { useEffect, useRef, useState } from "react";
import {
  aCommandError,
  abrirEnlace,
  analizarPliego,
  consultarProveedorSRI,
  createCard,
  documentosProceso,
  fichaSoce,
  leerIaRemota,
  getProcess,
  preguntasRespuestas,
  productosSoce,
  SOCE_INGRESO,
  urlProcesoEnPortal,
  urlSercopInfo,
  urlSercopPreguntas,
  urlSercopTab,
  urlSoceDirecta,
} from "../lib/api";
import {
  compararPrecios,
  normalizarClave,
  paginarEntradas,
  resumenComparacionContrato,
} from "../lib/searchFilters";
import {
  codigoProcesoVisible,
  esUrlSoce,
  ocidSinPrefijoSercop,
  tituloProcesoVisible,
  esCatalogoElectronico,
  etiquetaCategoria,
  etiquetaEstadoContrato,
  etiquetaMetodo,
  etiquetaRol,
  etiquetaTipoProceso,
  formatearFecha,
  formatearFechaHora,
  formatearFechaHoraCorta,
  formatearUSD,
} from "../lib/format";
import type {
  AnalisisIA,
  CommandError,
  DatosSri,
  DocumentoSorce,
  FichaSoce,
  ItemProceso,
  ProductoSoce,
  PreguntaRespuesta,
  ProcesoResumen,
  RecordOutcome,
} from "../lib/types";
import { AnalisisPanel } from "./AnalisisPanel";
import {
  VistaPreviaDocumento,
  type DocumentoPrevisualizable,
} from "./VistaPreviaDocumento";
import { CLASE_BOTON_PRIMARIO, CLASE_BOTON_SECUNDARIO } from "./clases";
import { agruparDocumentosPartes } from "../lib/agruparPartes";
import { StateBanner } from "./StateBanner";

interface ContractDetailProps {
  proceso: ProcesoResumen;
  onCerrar: () => void;
  /** Si se provee, muestra «Analizar con IA» y navega a Revisar con el código. */
  onAnalizarProceso?: (ocid: string) => void;
}

interface Campo {
  etiqueta: string;
  valor: string;
}

const CLASE_TITULO_SECCION =
  "text-sm font-semibold tracking-wide text-slate-800 uppercase";
const CLASE_ETIQUETA_CAMPO =
  "text-xs font-medium tracking-wide text-slate-500 uppercase";
const CLASE_VALOR_CAMPO = "mt-0.5 text-sm break-words text-slate-900";
const CLASE_TH =
  "border-b border-slate-200 py-1.5 pr-2 text-left text-xs text-slate-500 font-medium";

/** Insignia de extensión del archivo SOCE (mayúsculas); «Archivo» si no trae. */
function insigniaExtension(nombre: string): string {
  const match = /\.([^./\s]+)$/.exec(nombre.trim());
  const ext = match?.[1] ?? "";
  return ext !== "" && ext.length <= 8 ? ext.toUpperCase() : "Archivo";
}

/** «Provincia · Cantón» uniendo solo las partes presentes; "" si ninguna. */
function ubicacion(
  provincia: string | null | undefined,
  canton: string | null | undefined,
): string {
  return [provincia, canton]
    .filter((v) => v != null && v.trim() !== "")
    .join(" · ");
}

/**
 * Ficha completa de un proceso: página a ancho completo que reemplaza a
 * la lista (datos del proceso, cronograma, ítems, adjudicación,
 * participantes, contratos y documentos). La carga/guarda/portal sigue
 * el mismo contrato que el panel anterior.
 */
export function ContractDetail({
  proceso,
  onCerrar,
  onAnalizarProceso,
}: ContractDetailProps) {
  const [outcome, setOutcome] = useState<RecordOutcome | null>(null);
  const [cargando, setCargando] = useState(true);
  const [error, setError] = useState<CommandError | null>(null);
  const [intento, setIntento] = useState(0);
  const [guardando, setGuardando] = useState(false);
  // OCIDs ya guardados en esta sesión de panel: persiste al cambiar de
  // proceso (el efecto por-ocid NO lo resetea) para no duplicar tarjetas.
  const [guardados, setGuardados] = useState<ReadonlySet<string>>(
    () => new Set<string>(),
  );
  const [feedback, setFeedback] = useState<string | null>(null);
  const [errorGuardar, setErrorGuardar] = useState<CommandError | null>(null);
  const [errorEnlace, setErrorEnlace] = useState<string | null>(null);
  // Documentos anexos públicos del SOCE (null = aún no cargados para este
  // proceso); se piden cuando el detalle ya está disponible.
  const [docsSorce, setDocsSorce] = useState<DocumentoSorce[] | null>(null);
  // Datos públicos del SRI del proveedor adjudicado (consulta por RUC).
  const [datosSri, setDatosSri] = useState<DatosSri | null>(null);
  const [cargandoSri, setCargandoSri] = useState(false);
  const [errorSri, setErrorSri] = useState<string | null>(null);
  const [cargandoDocsSorce, setCargandoDocsSorce] = useState(false);
  const [errorDocsSorce, setErrorDocsSorce] = useState<string | null>(null);
  // Preguntas/respuestas públicas del SOCE (null = aún no cargadas para
  // este proceso), paginadas de 5 en 5 en la ficha.
  const [preguntas, setPreguntas] = useState<PreguntaRespuesta[] | null>(null);
  const [cargandoPreguntas, setCargandoPreguntas] = useState(false);
  const [errorPreguntas, setErrorPreguntas] = useState<string | null>(null);
  const [paginaPreguntas, setPaginaPreguntas] = useState(1);
  // Productos (tab=3) y ficha mínima (tab=1) del portal SOCE, como
  // respaldo cuando el registro OCDS no trae ítems/estado.
  const [productosSorce, setProductosSorce] = useState<ProductoSoce[] | null>(
    null,
  );
  const [docPrevio, setDocPrevio] =
    useState<DocumentoPrevisualizable | null>(null);
  const [fichaSorce, setFichaSorce] = useState<FichaSoce | null>(null);
  // Análisis del pliego completo (documentos SOCE recién descargados):
  // resultado efímero, no se persiste como análisis de un documento local.
  const [analizandoPliego, setAnalizandoPliego] = useState(false);
  const [analisisPliego, setAnalisisPliego] = useState<AnalisisIA | null>(null);
  const [errorPliego, setErrorPliego] = useState<CommandError | null>(null);
  const [abriendoPortal, setAbriendoPortal] = useState(false);
  const [abriendoDocUrl, setAbriendoDocUrl] = useState<string | null>(null);
  // Espejo del ocid visible, sincronizado en efecto: una continuación
  // asíncrona de un guardado solo muestra feedback si sigue en ese ocid.
  const ocidActualRef = useRef(proceso.ocid);
  useEffect(() => {
    ocidActualRef.current = proceso.ocid;
  }, [proceso.ocid]);

  // Carga el detalle del proceso seleccionado; ignora respuestas rezagadas
  // si el usuario cambia de selección antes de que llegue el dato.
  useEffect(() => {
    let cancelado = false;
    setCargando(true);
    setError(null);
    setOutcome(null);
    setFeedback(null);
    setErrorGuardar(null);
    setErrorEnlace(null);
    setDocsSorce(null);
    setCargandoDocsSorce(false);
    setErrorDocsSorce(null);
    setPreguntas(null);
    setCargandoPreguntas(false);
    setErrorPreguntas(null);
    setPaginaPreguntas(1);
    setProductosSorce(null);
    setFichaSorce(null);
    setAnalizandoPliego(false);
    setAnalisisPliego(null);
    setErrorPliego(null);
    setAbriendoDocUrl(null);
    getProcess(proceso.ocid)
      .then((out) => {
        if (cancelado) return;
        setOutcome(out);
        setCargando(false);
      })
      .catch((e: unknown) => {
        if (cancelado) return;
        setError(
          aCommandError(
            e,
            "No se pudo completar la operación. Inténtalo de nuevo.",
          ),
        );
        setCargando(false);
      });
    return () => {
      cancelado = true;
    };
  }, [proceso.ocid, intento]);

  const detalle = outcome?.detalle ?? null;
  const codigoProceso = detalle?.codigo_proceso ?? null;
  // Código TAL COMO SE MUESTRA (sin el sufijo interno de solicompra de
  // ≥6 dígitos, vía `codigoProcesoVisible`); el código crudo sigue
  // alimentando la derivación SOCE (`codigoSercop`) sin cambios.
  const codigoMostrado =
    codigoProceso !== null && codigoProceso.trim() !== ""
      ? codigoProcesoVisible(codigoProceso)
      : codigoProcesoVisible(proceso.ocid);
  const yaGuardado = guardados.has(proceso.ocid);

  // Documentos anexos públicos del SOCE: se piden con el código del
  // detalle ya cargado (o el visible del OCID mientras tanto) y se
  // ignoran respuestas rezagadas si cambia el proceso/selección.
  useEffect(() => {
    if (detalle === null) return;
    const codigo = detalle.codigo_proceso ?? ocidSinPrefijoSercop(proceso.ocid);
    // Catálogo electrónico: jamás se piden anexos al SOCE (no existen
    // como pestaña); la sección Documentos muestra el aviso textual.
    if (
      esCatalogoElectronico(
        detalle.codigo_proceso ?? proceso.ocid,
        detalle.tipo_proceso ?? proceso.tipo_proceso,
      )
    ) {
      setDocsSorce([]);
      setErrorDocsSorce(null);
      setCargandoDocsSorce(false);
      return;
    }
    let cancelado = false;
    setDocsSorce(null);
    setErrorDocsSorce(null);
    setCargandoDocsSorce(true);
    documentosProceso(codigo)
      .then((docs) => {
        if (cancelado) return;
        setDocsSorce(docs);
        setCargandoDocsSorce(false);
      })
      .catch(() => {
        if (cancelado) return;
        setDocsSorce(null);
        setErrorDocsSorce(
          "No se pudieron listar los documentos del SOCE ahora (puede requerir sesión). Ábrelos con el botón inferior.",
        );
        setCargandoDocsSorce(false);
      });
    return () => {
      cancelado = true;
    };
  }, [detalle, proceso.ocid]);

  // Preguntas/respuestas públicas del SOCE: mismo disparador que los
  // documentos anexos (detalle ya cargado); el backend agrega todas las
  // páginas tokenizadas del SOCE y aquí solo se pagina de 5 en 5.
  useEffect(() => {
    if (detalle === null) return;
    const codigo = detalle.codigo_proceso ?? ocidSinPrefijoSercop(proceso.ocid);
    // Catálogo electrónico: no hay preguntas en el SOCE para estos códigos.
    if (
      esCatalogoElectronico(
        detalle.codigo_proceso ?? proceso.ocid,
        detalle.tipo_proceso ?? proceso.tipo_proceso,
      )
    ) {
      setPreguntas([]);
      setErrorPreguntas(null);
      setCargandoPreguntas(false);
      return;
    }
    let cancelado = false;
    setPreguntas(null);
    setErrorPreguntas(null);
    setPaginaPreguntas(1);
    setCargandoPreguntas(true);
    preguntasRespuestas(codigo)
      .then((lista) => {
        if (cancelado) return;
        setPreguntas(lista);
        setCargandoPreguntas(false);
      })
      .catch((e: unknown) => {
        if (cancelado) return;
        setPreguntas(null);
        setErrorPreguntas(
          aCommandError(
            e,
            "No se pudieron cargar las preguntas del SOCE ahora. Ábrelas con el botón inferior.",
          ).mensaje,
        );
        setCargandoPreguntas(false);
      });
    return () => {
      cancelado = true;
    };
  }, [detalle, proceso.ocid]);

  // Productos (tab=3) y ficha (tab=1) del SOCE: mismo disparador y
  // guarda CE que documentos/preguntas; fallos ⇒ vacío silencioso (son
  // respaldo de ítems/estado, nunca bloquean la ficha).
  useEffect(() => {
    if (detalle === null) return;
    const codigo = detalle.codigo_proceso ?? ocidSinPrefijoSercop(proceso.ocid);
    if (
      esCatalogoElectronico(
        detalle.codigo_proceso ?? proceso.ocid,
        detalle.tipo_proceso ?? proceso.tipo_proceso,
      )
    ) {
      setProductosSorce([]);
      setFichaSorce({ estado: null, presupuesto_referencial: null });
      return;
    }
    let cancelado = false;
    setProductosSorce(null);
    setFichaSorce(null);
    productosSoce(codigo)
      .then((lista) => {
        if (!cancelado) setProductosSorce(lista);
      })
      .catch(() => {
        if (!cancelado) setProductosSorce([]);
      });
    fichaSoce(codigo)
      .then((ficha) => {
        if (!cancelado) setFichaSorce(ficha);
      })
      .catch(() => {
        if (!cancelado)
          setFichaSorce({ estado: null, presupuesto_referencial: null });
      });
    return () => {
      cancelado = true;
    };
  }, [detalle, proceso.ocid]);

  async function guardarEnPipeline(): Promise<void> {
    if (detalle === null) return;
    const ocidObjetivo = proceso.ocid;
    setGuardando(true);
    setFeedback(null);
    setErrorGuardar(null);
    try {
      await createCard({
        ocid: detalle.ocid,
        titulo:
          tituloProcesoVisible(
            detalle.titulo ?? proceso.titulo,
            detalle.ocid,
            proceso.productos?.[0] ?? null,
          ),
        montoUsd: detalle.monto_usd ?? proceso.monto_usd,
        columna: "interesado",
        notas: "",
        responsable: "",
      });
      // El guardado siempre se atribuye al ocid capturado, aunque el
      // usuario ya haya cambiado de proceso; el feedback visible solo
      // aparece si sigue viendo ese mismo proceso.
      setGuardados((prev) => new Set(prev).add(ocidObjetivo));
      if (ocidActualRef.current === ocidObjetivo) {
        setFeedback("Guardado en tus oportunidades (columna Interesado).");
      }
    } catch (e) {
      if (ocidActualRef.current === ocidObjetivo) {
        setErrorGuardar(
          aCommandError(
            e,
            "No se pudo completar la operación. Inténtalo de nuevo.",
          ),
        );
      }
    } finally {
      setGuardando(false);
    }
  }

  async function abrirPortal(): Promise<void> {
    if (abriendoPortal) return;
    setAbriendoPortal(true);
    try {
      await abrirEnlace(urlProcesoEnPortal(detalle?.ocid ?? proceso.ocid));
      setErrorEnlace(null);
    } catch {
      setErrorEnlace(
        "No se pudo abrir el enlace. Abre el portal desde tu navegador.",
      );
    } finally {
      setAbriendoPortal(false);
    }
  }

  // Enlaces directos al SOCE (www.compraspublicas.gob.ec): comparten el
  // mismo guarda en vuelo (`abriendoPortal`) y el banner `errorEnlace`
  // del botón del portal de datos abiertos.
  async function abrirEnlaceSercop(url: string): Promise<void> {
    if (abriendoPortal) return;
    setAbriendoPortal(true);
    try {
      await abrirEnlace(url);
      setErrorEnlace(null);
    } catch {
      setErrorEnlace(
        "No se pudo abrir el enlace en SERCOP. Ábrelo desde tu navegador.",
      );
    } finally {
      setAbriendoPortal(false);
    }
  }

  // Abre la ficha directa del portal resuelta por código (token real),
  // con respaldo a la URL construida por sufijo si la resolución falla.
  async function abrirSoceDirectaConFallback(
    urlFallback: string,
  ): Promise<void> {
    if (abriendoPortal) return;
    setAbriendoPortal(true);
    try {
      const directa = await urlSoceDirecta(codigoSercop).catch(() => null);
      await abrirEnlace(directa ?? urlFallback);
      setErrorEnlace(null);
    } catch {
      setErrorEnlace(
        "No se pudo abrir el enlace en SERCOP. Ábrelo desde tu navegador.",
      );
    } finally {
      setAbriendoPortal(false);
    }
  }

  /** Consulta los datos públicos del SRI del proveedor adjudicado. */
  async function consultarSri(): Promise<void> {
    const ruc = detalle?.proveedor_ruc;
    if (ruc == null || ruc === "" || cargandoSri) return;
    setCargandoSri(true);
    setErrorSri(null);
    try {
      setDatosSri(await consultarProveedorSRI(ruc));
    } catch (e) {
      setDatosSri(null);
      setErrorSri(aCommandError(e, "No se pudo consultar el SRI.").mensaje);
    } finally {
      setCargandoSri(false);
    }
  }

  async function abrirDocumento(url: string): Promise<void> {
    if (abriendoDocUrl !== null) return;
    setAbriendoDocUrl(url);
    try {
      await abrirEnlace(url);
      setErrorEnlace(null);
    } catch {
      setErrorEnlace(
        "No se pudo abrir el enlace. Abre el documento desde tu navegador.",
      );
    } finally {
      setAbriendoDocUrl(null);
    }
  }

  // Código corto para las URLs públicas del SOCE (detalle o el visible
  // derivado del OCID mientras el detalle aún no llega).
  const codigoSercop =
    detalle?.codigo_proceso ?? ocidSinPrefijoSercop(proceso.ocid);
  // Catálogo electrónico (`CE-…`): no tiene procesos/pestañas en el SOCE;
  // su ficha se reduce a los datos abiertos (sin botones SOCE, sin
  // cronograma de puja/preguntas ni documentos anexos del portal).
  const esCatalogo = esCatalogoElectronico(
    detalle?.codigo_proceso ?? proceso.ocid,
    detalle?.tipo_proceso ?? proceso.tipo_proceso,
  );

  // Documentos de todo el proceso unificados (registro OCDS + anexos SOCE)
  // para ubicar la certificación presupuestaria.
  const documentosTodos: { titulo: string; url: string; fecha: string | null }[] =
    [
      ...(detalle?.documentos ?? []).map((d) => ({
        titulo: d.titulo,
        url: d.url,
        fecha: d.fecha,
      })),
      ...(docsSorce ?? []).map((d) => ({
        titulo: d.nombre,
        url: d.url,
        fecha: d.fecha,
      })),
    ];
  const certificaciones = documentosTodos.filter((d) =>
    normalizarClave(d.titulo).includes("certific"),
  );

  // Análisis del pliego completo: el backend descarga los anexos del
  // SOCE, extrae su texto y lo analiza contra el registro oficial y la
  // base legal local. Sin modelo elegido ⇒ el detectado en Ollama (o el
  // resumen extractivo si no hay IA local).
  async function analizarPliegoCompleto(): Promise<void> {
    if (analizandoPliego) return;
    setAnalizandoPliego(true);
    setErrorPliego(null);
    try {
      const resultado = await analizarPliego(
        codigoSercop,
        undefined,
        leerIaRemota(),
      );
      setAnalisisPliego(resultado);
    } catch (e) {
      setAnalisisPliego(null);
      setErrorPliego(
        aCommandError(
          e,
          "No se pudo analizar el pliego completo. Inténtalo de nuevo.",
        ),
      );
    } finally {
      setAnalizandoPliego(false);
    }
  }
  const montoPrincipal =
    detalle?.monto_adjudicado ?? detalle?.monto_usd ?? proceso.monto_usd;
  const estadoCrudo =
    detalle?.estado != null && detalle.estado.trim() !== ""
      ? detalle.estado.trim()
      : proceso.estado != null && proceso.estado.trim() !== ""
        ? proceso.estado.trim()
        : null;
  const ubicacionEntidad = ubicacion(
    detalle?.provincia_entidad,
    detalle?.canton_entidad,
  );

  const camposDatos: Campo[] = [
    {
      etiqueta: "Código del proceso",
      valor: codigoMostrado,
    },
    {
      etiqueta: "Entidad",
      valor: detalle?.entidad ?? proceso.entidad ?? "—",
    },
    ...(detalle?.entidad_ruc != null && detalle.entidad_ruc !== ""
      ? [{ etiqueta: "RUC de la entidad", valor: detalle.entidad_ruc }]
      : []),
    ...(detalle?.direccion_entidad != null && detalle.direccion_entidad !== ""
      ? [{ etiqueta: "Dirección", valor: detalle.direccion_entidad }]
      : []),
    ...(ubicacionEntidad !== ""
      ? [{ etiqueta: "Provincia · Cantón", valor: ubicacionEntidad }]
      : []),
    {
      etiqueta: "Tipo de proceso",
      valor: etiquetaTipoProceso({
        tipo_proceso: detalle?.tipo_proceso ?? proceso.tipo_proceso,
        metodo: detalle?.metodo ?? proceso.metodo,
      }),
    },
    {
      etiqueta: "Método",
      valor: etiquetaMetodo(detalle?.metodo ?? proceso.metodo),
    },
    ...(detalle?.categoria_principal != null &&
    detalle.categoria_principal !== ""
      ? [
          {
            etiqueta: "Categoría",
            valor: etiquetaCategoria(detalle.categoria_principal),
          },
        ]
      : []),
    ...(estadoCrudo !== null ? [{ etiqueta: "Estado", valor: estadoCrudo }] : []),
    ...(estadoCrudo === null &&
    fichaSorce?.estado != null &&
    fichaSorce.estado !== ""
      ? [{ etiqueta: "Estado del proceso (SOCE)", valor: fichaSorce.estado }]
      : []),
    ...(detalle?.presupuesto_referencial != null
      ? [
          {
            etiqueta: "Presupuesto referencial",
            valor: formatearUSD(detalle.presupuesto_referencial),
          },
        ]
      : []),
    ...(detalle?.monto_adjudicado != null
      ? [
          {
            etiqueta: "Monto adjudicado",
            valor: formatearUSD(detalle.monto_adjudicado),
          },
        ]
      : []),
    ...(detalle?.proveedor_adjudicado != null &&
    detalle.proveedor_adjudicado !== ""
      ? [
          {
            etiqueta: "Proveedor adjudicado",
            valor: detalle.proveedor_adjudicado,
          },
        ]
      : []),
    ...(detalle?.proveedor_ruc != null && detalle.proveedor_ruc !== ""
      ? [{ etiqueta: "RUC del proveedor", valor: detalle.proveedor_ruc }]
      : []),
    ...(detalle?.numero_oferentes != null
      ? [
          {
            etiqueta: "Número de oferentes",
            valor: String(detalle.numero_oferentes),
          },
        ]
      : []),
  ];

  // Cronograma: hitos del registro oficial en orden, solo los presentes
  // con fecha legible, ordenados por instante (orden estable). «Límite
  // entrega ofertas» usa SOLO `fecha_ofertas_hasta` (nunca el respaldo
  // `fecha_fin`, que podría ser la fecha de preguntas).
  const hitosCrudos: { etiqueta: string; iso: string | null | undefined }[] = [
    { etiqueta: "Publicación", iso: detalle?.fecha_publicacion },
    { etiqueta: "Límite preguntas", iso: detalle?.fecha_preguntas_hasta },
    { etiqueta: "Límite respuestas", iso: detalle?.fecha_respuestas_hasta },
    { etiqueta: "Límite entrega ofertas", iso: detalle?.fecha_ofertas_hasta },
    { etiqueta: "Inicio puja", iso: detalle?.subasta_inicio },
    { etiqueta: "Final puja", iso: detalle?.subasta_fin },
    {
      etiqueta: "Adjudicación estimada",
      iso: detalle?.fecha_adjudicacion_estimada,
    },
    { etiqueta: "Adjudicación", iso: detalle?.fecha_adjudicacion },
    {
      etiqueta: "Firma de contrato",
      iso: detalle?.contratos?.[0]?.fecha_firma,
    },
  ];
  const cronograma = hitosCrudos
    .filter(
      (h): h is { etiqueta: string; iso: string } =>
        h.iso != null && h.iso !== "",
    )
    .map((h) => ({ ...h, ts: new Date(h.iso).getTime() }))
    .filter((h) => !Number.isNaN(h.ts))
    .sort((a, b) => a.ts - b.ts);
  const ahoraMs = Date.now();
  const indiceProximoHito = cronograma.findIndex((h) => h.ts > ahoraMs);
  // Catálogo electrónico: solo fechas simples de datos abiertos (sin
  // hitos de preguntas/puja del SOCE ni chip de próximo hito).
  const fechasCatalogo: Campo[] = (
    [
      { etiqueta: "Publicación", iso: detalle?.fecha_publicacion },
      { etiqueta: "Adjudicación", iso: detalle?.fecha_adjudicacion },
      { etiqueta: "Firma de contrato", iso: detalle?.contratos?.[0]?.fecha_firma },
    ] as { etiqueta: string; iso: string | null | undefined }[]
  )
    .filter(
      (f): f is { etiqueta: string; iso: string } =>
        f.iso != null && f.iso !== "" && !Number.isNaN(Date.parse(f.iso)),
    )
    .map((f) => ({ etiqueta: f.etiqueta, valor: formatearFecha(f.iso) }));

  // Reporte de precios (mini-línea): solo si hay monto adjudicado y TODOS
  // los ítems traen cantidad y precio unitario, con total referencial > 0.
  const reportePrecios: string | null = ((): string | null => {
    if (detalle?.monto_adjudicado == null || detalle.items.length === 0) {
      return null;
    }
    let totalReferencial = 0;
    for (const item of detalle.items) {
      if (item.cantidad == null || item.precio_unitario == null) return null;
      totalReferencial += item.cantidad * item.precio_unitario;
    }
    if (!(totalReferencial > 0)) return null;
    const adjudicado = detalle.monto_adjudicado;
    const pct = ((adjudicado - totalReferencial) / totalReferencial) * 100;
    const pctTexto = `${pct >= 0 ? "+" : "-"}${Math.abs(pct).toFixed(1)}%`;
    return `Precio referencial total: ${formatearUSD(totalReferencial)} · Adjudicado: ${formatearUSD(adjudicado)} · Diferencia: ${pctTexto}`;
  })();

  // Comparación de precios pliego↔contrato/facturas (ver `compararPrecios`):
  // el lado derecho sale de los ítems del primer contrato o, si no trae,
  // de los adjudicados. La sección solo se muestra con alguna fila con
  // precio en ambos lados o con facturas; al mostrarla reemplaza la
  // mini-línea `reportePrecios` (sin duplicar totales). Aplica también a
  // catálogo electrónico (sale de los datos del payload, no del SOCE).
  const itemsContratoComparacion: ItemProceso[] =
    detalle?.contratos?.[0]?.items != null &&
    detalle.contratos[0].items.length > 0
      ? detalle.contratos[0].items
      : (detalle?.items_adjudicados ?? []);
  // Lado pliego de la comparación: ítems del registro o, si no trae, los
  // productos de la pestaña 3 del SOCE ya mapeados a ItemProceso.
  const itemsPliegoComparacion: ItemProceso[] =
    detalle !== null && detalle.items.length > 0
      ? detalle.items
      : (productosSorce ?? []).map((p) => ({
          id: null,
          codigo_cpc: p.cpc,
          descripcion: p.descripcion,
          cantidad: p.cantidad,
          precio_unitario: p.precio_unitario,
        }));
  const comparacionPrecios =
    detalle === null
      ? { filas: [], total_pliego: null, total_contrato: null }
      : compararPrecios(itemsPliegoComparacion, itemsContratoComparacion);
  const facturasTodas = (detalle?.contratos ?? []).flatMap(
    (c) => c.facturas ?? [],
  );
  const facturasConMonto = facturasTodas.filter(
    (f) => f.monto !== null && f.monto !== undefined,
  );
  const hayFilasComparables = comparacionPrecios.filas.some(
    (f) => f.precio_pliego !== null && f.precio_contrato !== null,
  );
  const mostrarComparacion =
    detalle !== null && (hayFilasComparables || facturasTodas.length > 0);
  const totalContratoLinea =
    detalle?.contratos?.[0]?.monto ?? comparacionPrecios.total_contrato;
  const resumenContrato = resumenComparacionContrato(
    comparacionPrecios.filas,
    detalle?.contratos?.[0] ?? null,
    facturasTodas,
  );

  const camposAdjudicacion: Campo[] = [
    ...(detalle?.proveedor_adjudicado != null &&
    detalle.proveedor_adjudicado !== ""
      ? [
          {
            etiqueta: "Proveedor adjudicado",
            valor:
              detalle.proveedor_ruc != null && detalle.proveedor_ruc !== ""
                ? `${detalle.proveedor_adjudicado}\nRUC ${detalle.proveedor_ruc}`
                : detalle.proveedor_adjudicado,
          },
        ]
      : []),
    ...(detalle?.monto_adjudicado != null
      ? [
          {
            etiqueta: "Monto adjudicado",
            valor: formatearUSD(detalle.monto_adjudicado),
          },
        ]
      : []),
    ...(detalle?.fecha_adjudicacion != null &&
    detalle.fecha_adjudicacion !== ""
      ? [
          {
            etiqueta: "Fecha de adjudicación",
            valor: formatearFechaHora(detalle.fecha_adjudicacion),
          },
        ]
      : []),
  ];

  // Última subida SOCE (máximo lexicográfico: las fechas vienen
  // normalizadas `AAAA-MM-DDTHH:mm:ss` desde el backend).
  const ultimaCargaSorce: string | null =
    docsSorce === null
      ? null
      : docsSorce.reduce<string | null>(
          (maxima, doc) =>
            doc.fecha != null && doc.fecha !== "" && (maxima === null || doc.fecha > maxima)
              ? doc.fecha
              : maxima,
          null,
        );
  const cargandoSorce =
    cargandoDocsSorce || (docsSorce === null && errorDocsSorce === null);
  const cargandoPreguntasVista =
    cargandoPreguntas || (preguntas === null && errorPreguntas === null);
  const paginaPreguntasVista = paginarEntradas(
    preguntas ?? [],
    paginaPreguntas,
    5,
  );

  // Botones de respaldo al SOCE (sesión): ingreso al portal y pestaña
  // pública de documentos anexos del proceso.
  const botonesSoce = (
    <div className="mt-2 flex flex-wrap gap-2">
      <button
        type="button"
        disabled={abriendoDocUrl === SOCE_INGRESO}
        onClick={() => void abrirDocumento(SOCE_INGRESO)}
        className={CLASE_BOTON_SECUNDARIO}
      >
        {abriendoDocUrl === SOCE_INGRESO ? "Abriendo…" : "Ingresar al SOCE"}
      </button>
      <button
        type="button"
        disabled={abriendoDocUrl === urlSercopTab(codigoSercop)}
        onClick={() => void abrirDocumento(urlSercopTab(codigoSercop))}
        className={CLASE_BOTON_SECUNDARIO}
      >
        {abriendoDocUrl === urlSercopTab(codigoSercop)
          ? "Abriendo…"
          : "Abrir documentos anexos en el SOCE"}
      </button>
    </div>
  );

  return (
    <section
      aria-label="Detalle del proceso"
      className="flex min-h-0 flex-1 flex-col overflow-y-auto bg-white"
    >
      <div className="border-b border-slate-200 px-6 py-5">
        <button
          type="button"
          onClick={onCerrar}
          disabled={guardando}
          className="text-sm font-medium text-emerald-800 hover:underline disabled:cursor-not-allowed disabled:opacity-50"
        >
          ← Volver a resultados
        </button>

        <div className="mt-3 flex flex-wrap items-start justify-between gap-4">
          <div className="min-w-0 flex-1">
            <h2 className="text-2xl font-semibold break-words text-slate-900">
              {tituloProcesoVisible(
                detalle?.titulo ?? proceso.titulo,
                detalle?.ocid ?? proceso.ocid,
                proceso.productos?.[0] ?? null,
              )}
            </h2>
            <div className="mt-2 flex flex-wrap items-center gap-2">
              <span
                title={detalle?.ocid ?? proceso.ocid}
                className="rounded bg-slate-100 px-2 py-0.5 font-mono text-xs text-slate-700"
              >
                {codigoMostrado}
              </span>
              <span className="rounded-full bg-slate-100 px-2.5 py-1 text-xs font-medium text-slate-700">
                {etiquetaTipoProceso({
                  tipo_proceso: detalle?.tipo_proceso ?? proceso.tipo_proceso,
                  metodo: detalle?.metodo ?? proceso.metodo,
                })}
              </span>
              {(detalle?.metodo ?? proceso.metodo) != null ? (
                <span className="rounded-full bg-slate-100 px-2.5 py-1 text-xs font-medium text-slate-700">
                  {etiquetaMetodo(detalle?.metodo ?? proceso.metodo)}
                </span>
              ) : null}
              {estadoCrudo !== null ? (
                <span className="rounded-full bg-emerald-50 px-2.5 py-1 text-xs font-medium text-emerald-800">
                  {estadoCrudo}
                </span>
              ) : null}
              {esCatalogo ? (
                <span className="rounded-full bg-amber-100 px-2.5 py-1 text-xs font-medium text-amber-900">
                  Catálogo electrónico
                </span>
              ) : null}
              {outcome?.obsoleto ? (
                <span className="rounded-full bg-amber-100 px-2.5 py-1 text-xs font-medium text-amber-900">
                  Datos guardados
                  {outcome.guardada_en != null
                    ? ` · ${formatearFechaHora(outcome.guardada_en)}`
                    : ""}
                </span>
              ) : null}
            </div>
          </div>
          <div className="text-right">
            <p className="text-xs font-medium tracking-wide text-slate-500 uppercase">
              Monto
            </p>
            <p className="text-2xl font-semibold text-slate-900">
              {formatearUSD(montoPrincipal)}
            </p>
          </div>
        </div>

        <div className="mt-4 flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={abriendoPortal}
            onClick={() => void abrirPortal()}
            className="rounded-md bg-emerald-800 px-4 py-2 text-sm font-semibold text-white hover:bg-emerald-700 disabled:cursor-not-allowed disabled:opacity-50"
          >
            Abrir proceso en el portal
          </button>
          {!esCatalogo ? (
            <button
              type="button"
              disabled={abriendoPortal}
              onClick={() =>
                void abrirSoceDirectaConFallback(urlSercopTab(codigoSercop))
              }
              className={CLASE_BOTON_SECUNDARIO}
            >
              Ver en SERCOP
            </button>
          ) : null}
          <button
            type="button"
            disabled={guardando || yaGuardado || detalle === null}
            onClick={() => void guardarEnPipeline()}
            className="rounded-md bg-slate-900 px-4 py-2 text-sm font-semibold text-white hover:bg-slate-700 disabled:cursor-not-allowed disabled:opacity-50"
          >
            {yaGuardado
              ? "Guardado en oportunidades"
              : guardando
                ? "Guardando…"
                : "Guardar en oportunidades"}
          </button>
          {onAnalizarProceso != null ? (
            <button
              type="button"
              onClick={() =>
                onAnalizarProceso(detalle?.ocid ?? proceso.ocid)
              }
              className={CLASE_BOTON_SECUNDARIO}
            >
              Analizar con IA
            </button>
          ) : null}
        </div>
        <p className="mt-2 text-xs text-slate-600">
          Se abre la ficha del proceso en la plataforma de datos abiertos
          del SERCOP.
        </p>
        {errorEnlace !== null ? (
          <div className="mt-2">
            <StateBanner tipo="error" mensaje={errorEnlace} />
          </div>
        ) : null}
        {feedback !== null ? (
          <div className="mt-2">
            <StateBanner tipo="exito" mensaje={feedback} />
          </div>
        ) : null}
        {errorGuardar !== null ? (
          <div className="mt-2">
            <StateBanner tipo="error" mensaje={errorGuardar.mensaje} />
          </div>
        ) : null}
      </div>

      <div className="flex flex-col gap-8 px-6 py-6">
        {cargando ? (
          <div aria-busy="true" className="flex flex-col gap-3">
            <p className="text-sm text-slate-600">Cargando detalle…</p>
            <div className="h-4 w-3/4 animate-pulse rounded bg-slate-200" />
            <div className="h-4 w-1/2 animate-pulse rounded bg-slate-200" />
            <div className="h-4 w-2/3 animate-pulse rounded bg-slate-200" />
          </div>
        ) : error !== null ? (
          <StateBanner
            tipo="error"
            mensaje={error.mensaje}
            accionLabel="Reintentar"
            onAccion={() => setIntento((n) => n + 1)}
          />
        ) : detalle !== null ? (
          <>
            <section aria-label="Datos del proceso">
              <h3 className={CLASE_TITULO_SECCION}>Datos del proceso</h3>
              <dl className="mt-3 grid gap-x-6 gap-y-3 sm:grid-cols-2">
                {camposDatos.map((campo) => (
                  <div key={campo.etiqueta}>
                    <dt className={CLASE_ETIQUETA_CAMPO}>{campo.etiqueta}</dt>
                    <dd className={`${CLASE_VALOR_CAMPO} whitespace-pre-line`}>
                      {campo.valor}
                    </dd>
                  </div>
                ))}
              </dl>
              {!esCatalogo ? (
                <button
                  type="button"
                  disabled={abriendoPortal}
                  onClick={() =>
                    void abrirSoceDirectaConFallback(
                      urlSercopInfo(codigoSercop),
                    )
                  }
                  className={`${CLASE_BOTON_SECUNDARIO} mt-3`}
                >
                  Ver datos del pliego en SERCOP
                </button>
              ) : null}

              {detalle.proveedor_ruc != null &&
              detalle.proveedor_ruc !== "" ? (
                <div className="mt-3 rounded-lg border border-slate-200 p-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <h4 className="text-sm font-medium text-slate-700">
                      Datos del proveedor en el SRI
                    </h4>
                    <button
                      type="button"
                      disabled={cargandoSri}
                      onClick={() => void consultarSri()}
                      className={CLASE_BOTON_SECUNDARIO}
                    >
                      {cargandoSri ? "Consultando…" : "Consultar SRI"}
                    </button>
                  </div>
                  {errorSri !== null ? (
                    <p className="mt-2 text-sm text-red-800">{errorSri}</p>
                  ) : null}
                  {datosSri !== null ? (
                    <dl className="mt-2 grid gap-x-6 gap-y-2 text-sm sm:grid-cols-2">
                      <div>
                        <dt className={CLASE_ETIQUETA_CAMPO}>Razón social</dt>
                        <dd className={CLASE_VALOR_CAMPO}>{datosSri.name}</dd>
                      </div>
                      <div>
                        <dt className={CLASE_ETIQUETA_CAMPO}>RUC</dt>
                        <dd className={CLASE_VALOR_CAMPO}>{datosSri.ruc}</dd>
                      </div>
                      <div>
                        <dt className={CLASE_ETIQUETA_CAMPO}>Estado</dt>
                        <dd className={CLASE_VALOR_CAMPO}>{datosSri.status}</dd>
                      </div>
                      <div>
                        <dt className={CLASE_ETIQUETA_CAMPO}>Tipo · Régimen</dt>
                        <dd className={CLASE_VALOR_CAMPO}>
                          {datosSri.type} · {datosSri.regime}
                        </dd>
                      </div>
                      <div className="sm:col-span-2">
                        <dt className={CLASE_ETIQUETA_CAMPO}>Actividad</dt>
                        <dd className={CLASE_VALOR_CAMPO}>{datosSri.activity}</dd>
                      </div>
                      <div>
                        <dt className={CLASE_ETIQUETA_CAMPO}>
                          Representantes legales
                        </dt>
                        <dd className={CLASE_VALOR_CAMPO}>
                          {datosSri.legalRepresentatives
                            .map((r) => r.name)
                            .join(", ") || "—"}
                        </dd>
                      </div>
                      <div>
                        <dt className={CLASE_ETIQUETA_CAMPO}>
                          Inicio de actividades
                        </dt>
                        <dd className={CLASE_VALOR_CAMPO}>
                          {datosSri.dates.started ?? "—"}
                        </dd>
                      </div>
                      <div>
                        <dt className={CLASE_ETIQUETA_CAMPO}>Sucursales</dt>
                        <dd className={CLASE_VALOR_CAMPO}>
                          {datosSri.branches.total} ({datosSri.branches.open}{" "}
                          abiertas)
                        </dd>
                      </div>
                      <div>
                        <dt className={CLASE_ETIQUETA_CAMPO}>Sede</dt>
                        <dd className={CLASE_VALOR_CAMPO}>
                          {datosSri.branches.headOffice?.location ?? "—"}
                        </dd>
                      </div>
                      <div className="sm:col-span-2">
                        <dt className={CLASE_ETIQUETA_CAMPO}>Marcas del SRI</dt>
                        <dd className={CLASE_VALOR_CAMPO}>
                          {[
                            datosSri.ghostTaxpayer
                              ? "Contribuyente fantasma"
                              : null,
                            datosSri.nonexistentTransactions
                              ? "Transacciones inexistentes"
                              : null,
                            datosSri.specialTaxpayer
                              ? "Contribuyente especial"
                              : null,
                          ]
                            .filter((x) => x !== null)
                            .join(", ") || "Sin marcas"}
                        </dd>
                      </div>
                    </dl>
                  ) : null}
                </div>
              ) : null}
            </section>

            {esCatalogo ? (
              fechasCatalogo.length > 0 ? (
                <section aria-label="Fechas">
                  <h3 className={CLASE_TITULO_SECCION}>Fechas</h3>
                  <dl className="mt-3 grid gap-x-6 gap-y-3 sm:grid-cols-2">
                    {fechasCatalogo.map((campo) => (
                      <div key={campo.etiqueta}>
                        <dt className={CLASE_ETIQUETA_CAMPO}>
                          {campo.etiqueta}
                        </dt>
                        <dd className={CLASE_VALOR_CAMPO}>{campo.valor}</dd>
                      </div>
                    ))}
                  </dl>
                </section>
              ) : null
            ) : cronograma.length > 0 ? (
              <section aria-label="Cronograma">
                <h3 className={CLASE_TITULO_SECCION}>Cronograma</h3>
                <ol className="mt-3 flex flex-col">
                  {cronograma.map((hito, i) => {
                    const esPasado = hito.ts <= ahoraMs;
                    const esProximo = i === indiceProximoHito;
                    return (
                      <li
                        key={`${hito.etiqueta}-${i}`}
                        className="flex items-center gap-3 py-1.5"
                      >
                        <span
                          aria-hidden="true"
                          className={
                            esPasado
                              ? "flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-emerald-600 text-[10px] font-bold text-white"
                              : esProximo
                                ? "flex h-5 w-5 shrink-0 items-center justify-center rounded-full border-2 border-emerald-600 bg-white ring-2 ring-emerald-200"
                                : "flex h-5 w-5 shrink-0 items-center justify-center rounded-full border border-slate-300 bg-white"
                          }
                        >
                          {esPasado ? "✓" : ""}
                        </span>
                        <span className="w-40 shrink-0 font-mono text-xs text-slate-600">
                          {formatearFechaHoraCorta(hito.iso)}
                        </span>
                        <span
                          className={
                            esProximo
                              ? "text-sm font-semibold text-slate-900"
                              : "text-sm text-slate-700"
                          }
                        >
                          {hito.etiqueta}
                        </span>
                        {esProximo ? (
                          <span className="rounded-full bg-emerald-50 px-2 py-0.5 text-xs font-medium text-emerald-800">
                            Próximo hito
                          </span>
                        ) : null}
                      </li>
                    );
                  })}
                </ol>
                <button
                  type="button"
                  disabled={abriendoPortal}
                  onClick={() =>
                    void abrirEnlaceSercop(urlSercopPreguntas(codigoSercop))
                  }
                  className={`${CLASE_BOTON_SECUNDARIO} mt-3`}
                >
                  Ir a preguntas y respuestas (SOCE)
                </button>
              </section>
            ) : null}

            {!esCatalogo ? (
            <section aria-label="Preguntas y respuestas">
              <h3 className={CLASE_TITULO_SECCION}>
                Preguntas y respuestas
              </h3>
              {cargandoPreguntasVista ? (
                <p aria-busy="true" className="mt-2 text-sm text-slate-600">
                  Cargando preguntas del SOCE…
                </p>
              ) : errorPreguntas !== null ? (
                <>
                  <p className="mt-2 text-sm text-slate-600">
                    {errorPreguntas}
                  </p>
                  <button
                    type="button"
                    disabled={abriendoDocUrl === urlSercopPreguntas(codigoSercop)}
                    onClick={() =>
                      void abrirDocumento(urlSercopPreguntas(codigoSercop))
                    }
                    className={`${CLASE_BOTON_SECUNDARIO} mt-2`}
                  >
                    {abriendoDocUrl === urlSercopPreguntas(codigoSercop)
                      ? "Abriendo…"
                      : "Abrir preguntas en el SOCE"}
                  </button>
                </>
              ) : preguntas !== null && preguntas.length === 0 ? (
                <>
                  <p className="mt-2 text-sm text-slate-600">
                    No se pudieron verificar preguntas para este código
                    en el SOCE todavía (puede que el proceso no tenga
                    ninguna o que el código no se haya podido contrastar
                    en el portal). Ábrelas con el botón.
                  </p>
                  <button
                    type="button"
                    disabled={abriendoDocUrl === urlSercopPreguntas(codigoSercop)}
                    onClick={() =>
                      void abrirDocumento(urlSercopPreguntas(codigoSercop))
                    }
                    className={`${CLASE_BOTON_SECUNDARIO} mt-2`}
                  >
                    {abriendoDocUrl === urlSercopPreguntas(codigoSercop)
                      ? "Abriendo…"
                      : "Abrir preguntas en el SOCE"}
                  </button>
                </>
              ) : preguntas !== null ? (
                <>
                  <ul className="mt-3 flex flex-col gap-3">
                    {paginaPreguntasVista.segmento.map((pr, i) => {
                      const numero =
                        (paginaPreguntasVista.pagina_actual - 1) * 5 + i + 1;
                      return (
                        <li
                          key={`${pr.fecha_pregunta ?? "sin-fecha"}-${numero}-${pr.pregunta.slice(0, 24)}`}
                          className="rounded-lg border border-slate-200 bg-slate-50 p-3"
                        >
                          <div className="flex flex-wrap items-baseline justify-between gap-2">
                            <span className="text-sm font-semibold text-slate-900">
                              Pregunta {numero}
                            </span>
                            {pr.fecha_pregunta != null &&
                            pr.fecha_pregunta !== "" ? (
                              <span className="text-xs text-slate-500">
                                {formatearFechaHoraCorta(pr.fecha_pregunta)}
                              </span>
                            ) : null}
                          </div>
                          <p className="mt-1 text-sm break-words whitespace-pre-line text-slate-800">
                            {pr.pregunta}
                          </p>
                          <p className="mt-3 text-xs font-semibold tracking-wide text-slate-500 uppercase">
                            Respuesta
                          </p>
                          {pr.respuesta != null && pr.respuesta !== "" ? (
                            <p className="mt-1 text-sm break-words whitespace-pre-line text-slate-800">
                              {pr.respuesta}
                            </p>
                          ) : (
                            <p className="mt-1 text-sm text-slate-500 italic">
                              Sin respuesta todavía
                            </p>
                          )}
                          {pr.fecha_respuesta != null &&
                          pr.fecha_respuesta !== "" ? (
                            <p className="mt-1 text-xs text-slate-500">
                              Respondida:{" "}
                              {formatearFechaHoraCorta(pr.fecha_respuesta)}
                            </p>
                          ) : null}
                          {pr.archivos.length > 0 ? (
                            <div className="mt-2 flex flex-wrap gap-2">
                              {pr.archivos.map((ar) => (
                                <span
                                  key={`${ar.nombre}-${ar.url ?? "sin-url"}`}
                                  className="inline-flex items-center gap-2 rounded-full bg-white px-2.5 py-1 text-xs text-slate-700 ring-1 ring-slate-200"
                                >
                                  <span className="max-w-64 truncate">
                                    {ar.nombre}
                                  </span>
                                  {ar.url != null && ar.url !== "" ? (
                                    <button
                                      type="button"
                                      disabled={abriendoDocUrl === ar.url}
                                      onClick={() =>
                                        void abrirDocumento(ar.url as string)
                                      }
                                      className="font-semibold text-emerald-800 hover:underline disabled:cursor-not-allowed disabled:opacity-50"
                                    >
                                      {abriendoDocUrl === ar.url
                                        ? "Abriendo…"
                                        : "Descargar"}
                                    </button>
                                  ) : null}
                                </span>
                              ))}
                            </div>
                          ) : null}
                        </li>
                      );
                    })}
                  </ul>
                  {paginaPreguntasVista.total_paginas > 1 ? (
                    <div className="mt-3 flex items-center gap-2">
                      <button
                        type="button"
                        disabled={paginaPreguntasVista.pagina_actual <= 1}
                        onClick={() =>
                          setPaginaPreguntas(
                            paginaPreguntasVista.pagina_actual - 1,
                          )
                        }
                        className={CLASE_BOTON_SECUNDARIO}
                      >
                        Anterior
                      </button>
                      <span className="text-sm text-slate-700">
                        Página {paginaPreguntasVista.pagina_actual} de{" "}
                        {paginaPreguntasVista.total_paginas}
                      </span>
                      <button
                        type="button"
                        disabled={
                          paginaPreguntasVista.pagina_actual >=
                          paginaPreguntasVista.total_paginas
                        }
                        onClick={() =>
                          setPaginaPreguntas(
                            paginaPreguntasVista.pagina_actual + 1,
                          )
                        }
                        className={CLASE_BOTON_SECUNDARIO}
                      >
                        Siguiente
                      </button>
                    </div>
                  ) : null}
                </>
              ) : null}
            </section>
            ) : null}

            {detalle.items.length > 0 ? (
              <section aria-label="Ítems del proceso">
                <h3 className={CLASE_TITULO_SECCION}>Ítems del proceso</h3>
                <div className="mt-3 overflow-x-auto">
                  <table className="w-full text-sm">
                    <thead>
                      <tr>
                        <th scope="col" className={CLASE_TH}>
                          Descripción
                        </th>
                        <th scope="col" className={CLASE_TH}>
                          CPC
                        </th>
                        <th
                          scope="col"
                          className={`${CLASE_TH} text-right`}
                        >
                          Cantidad
                        </th>
                        <th
                          scope="col"
                          className={`${CLASE_TH} pr-0 text-right`}
                        >
                          Precio unitario
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {detalle.items.map((item, i) => (
                        <tr
                          key={`${item.codigo_cpc ?? "item"}-${i}`}
                          className="border-b border-slate-100 align-top"
                        >
                          <td className="py-1.5 pr-2 text-slate-900">
                            {item.descripcion ?? "—"}
                          </td>
                          <td className="py-1.5 pr-2 whitespace-nowrap text-slate-700">
                            {item.codigo_cpc ?? "—"}
                          </td>
                          <td className="py-1.5 pr-2 text-right whitespace-nowrap text-slate-700">
                            {item.cantidad === null
                              ? "—"
                              : item.cantidad.toLocaleString("en-US")}
                          </td>
                          <td className="py-1.5 text-right whitespace-nowrap text-slate-700">
                            {formatearUSD(item.precio_unitario)}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </section>
            ) : null}

            {detalle.items.length === 0 &&
            productosSorce !== null &&
            productosSorce.length > 0 ? (
              <section aria-label="Productos del proceso (SOCE)">
                <h3 className={CLASE_TITULO_SECCION}>Ítems del proceso</h3>
                <p className="mt-1 text-xs text-slate-500">
                  Productos según la ficha del portal (SOCE).
                </p>
                <div className="mt-3 overflow-x-auto">
                  <table className="w-full text-sm">
                    <thead>
                      <tr>
                        <th scope="col" className={CLASE_TH}>
                          Descripción
                        </th>
                        <th scope="col" className={CLASE_TH}>
                          CPC
                        </th>
                        <th
                          scope="col"
                          className={`${CLASE_TH} text-right`}
                        >
                          Cantidad
                        </th>
                        <th
                          scope="col"
                          className={`${CLASE_TH} text-right`}
                        >
                          Precio unitario
                        </th>
                        <th
                          scope="col"
                          className={`${CLASE_TH} pr-0 text-right`}
                        >
                          Subtotal
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {productosSorce.map((prod, i) => (
                        <tr
                          key={`${prod.cpc ?? "prod"}-${i}`}
                          className="border-b border-slate-100 align-top"
                        >
                          <td className="py-1.5 pr-2 text-slate-900">
                            {prod.descripcion ?? "—"}
                          </td>
                          <td className="py-1.5 pr-2 whitespace-nowrap text-slate-700">
                            {prod.cpc ?? "—"}
                          </td>
                          <td className="py-1.5 pr-2 text-right whitespace-nowrap text-slate-700">
                            {prod.cantidad === null
                              ? "—"
                              : prod.cantidad.toLocaleString("en-US")}
                            {prod.unidad !== null && prod.unidad !== ""
                              ? ` ${prod.unidad}`
                              : ""}
                          </td>
                          <td className="py-1.5 pr-2 text-right whitespace-nowrap text-slate-700">
                            {formatearUSD(prod.precio_unitario)}
                          </td>
                          <td className="py-1.5 text-right whitespace-nowrap text-slate-700">
                            {formatearUSD(prod.subtotal)}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </section>
            ) : null}

            {mostrarComparacion ? (
              <section aria-label="Comparación de precios">
                <h3 className={CLASE_TITULO_SECCION}>
                  Comparación de precios
                </h3>
                {hayFilasComparables ? (
                  <div className="mt-3 overflow-x-auto">
                    <table className="w-full text-sm">
                      <thead>
                        <tr>
                          <th scope="col" className={CLASE_TH}>
                            Ítem
                          </th>
                          <th
                            scope="col"
                            className={`${CLASE_TH} text-right`}
                          >
                            Pliego
                          </th>
                          <th
                            scope="col"
                            className={`${CLASE_TH} text-right`}
                          >
                            Contrato
                          </th>
                          <th
                            scope="col"
                            className={`${CLASE_TH} pr-0 text-right`}
                          >
                            Diferencia
                          </th>
                        </tr>
                      </thead>
                      <tbody>
                        {comparacionPrecios.filas.map((fila, i) => {
                          const pctTexto =
                            fila.diferencia_pct === null
                              ? "—"
                              : `${fila.diferencia_pct >= 0 ? "+" : "-"}${Math.abs(fila.diferencia_pct).toFixed(1)}%`;
                          return (
                            <tr
                              key={`${fila.cpc ?? "item"}-${i}`}
                              className="border-b border-slate-100 align-top"
                            >
                              <td className="py-1.5 pr-2 text-slate-900">
                                <span className="block">
                                  {fila.descripcion ?? "—"}
                                </span>
                                {fila.cpc !== null && fila.cpc !== "" ? (
                                  <span className="block text-xs text-slate-500">
                                    CPC {fila.cpc}
                                  </span>
                                ) : null}
                              </td>
                              <td className="py-1.5 pr-2 text-right whitespace-nowrap text-slate-700">
                                {fila.subtotal_pliego !== null ? (
                                  <span className="block">
                                    {formatearUSD(fila.subtotal_pliego)}
                                  </span>
                                ) : null}
                                <span className="block text-xs text-slate-500">
                                  {fila.cantidad_pliego === null
                                    ? "—"
                                    : fila.cantidad_pliego.toLocaleString(
                                        "en-US",
                                      )}{" "}
                                  × {formatearUSD(fila.precio_pliego)}
                                </span>
                              </td>
                              <td className="py-1.5 pr-2 text-right whitespace-nowrap text-slate-700">
                                {fila.subtotal_contrato !== null ? (
                                  <span className="block">
                                    {formatearUSD(fila.subtotal_contrato)}
                                  </span>
                                ) : null}
                                <span className="block text-xs text-slate-500">
                                  {fila.cantidad_contrato === null
                                    ? "—"
                                    : fila.cantidad_contrato.toLocaleString(
                                        "en-US",
                                      )}{" "}
                                  × {formatearUSD(fila.precio_contrato)}
                                </span>
                              </td>
                              <td className="py-1.5 text-right whitespace-nowrap text-slate-700">
                                {pctTexto}
                              </td>
                            </tr>
                          );
                        })}
                      </tbody>
                    </table>
                  </div>
                ) : null}
                <div className="mt-2 flex flex-col gap-1 text-sm text-slate-700">
                  {detalle.monto_usd !== null &&
                  detalle.monto_usd !== undefined ? (
                    <p>
                      Presupuesto referencial: {formatearUSD(detalle.monto_usd)}
                    </p>
                  ) : null}
                  {totalContratoLinea !== null &&
                  totalContratoLinea !== undefined ? (
                    <p>
                      Total contrato: {formatearUSD(totalContratoLinea)}
                    </p>
                  ) : null}
                  {detalle.monto_adjudicado !== null &&
                  detalle.monto_adjudicado !== undefined ? (
                    <p>
                      Total adjudicado:{" "}
                      {formatearUSD(detalle.monto_adjudicado)}
                    </p>
                  ) : null}
                </div>
                {facturasConMonto.length > 0 ? (
                  <ul className="mt-2 flex flex-col gap-1 text-sm text-slate-700">
                    {facturasConMonto.map((f, i) => (
                      <li key={`${f.id ?? "factura"}-${i}`}>
                        Factura {f.id ?? "s/n"}: {formatearUSD(f.monto)} ·{" "}
                        {f.fecha !== null && f.fecha !== ""
                          ? formatearFecha(f.fecha)
                          : "—"}{" "}
                        · {f.estado ?? "—"}
                      </li>
                    ))}
                  </ul>
                ) : null}
                {detalle.contratos?.[0] != null ? (
                  <div className="mt-3 flex flex-col gap-1 text-sm text-slate-700">
                    {detalle.contratos[0].fecha_firma !== null &&
                    detalle.contratos[0].fecha_firma !== "" ? (
                      <p>
                        Contrato firmado{" "}
                        {formatearFecha(detalle.contratos[0].fecha_firma)}
                      </p>
                    ) : null}
                    {resumenContrato.numDivergencias > 0 ? (
                      <>
                        <p>
                          Divergencias con el pliego:{" "}
                          {resumenContrato.numDivergencias} ítem(s) con
                          precio distinto
                        </p>
                        <ul className="list-disc space-y-0.5 pl-5 text-slate-600">
                          {resumenContrato.divergencias
                            .slice(0, 5)
                            .map((d, i) => (
                              <li key={`${d.descripcion ?? "item"}-${i}`}>
                                {d.descripcion ?? "Ítem"}: pliego{" "}
                                {formatearUSD(d.precioPliego)} → contrato{" "}
                                {formatearUSD(d.precioContrato)}
                              </li>
                            ))}
                        </ul>
                      </>
                    ) : (
                      <p>
                        Sin divergencias de precio con el pliego en los
                        ítems comparados.
                      </p>
                    )}
                    {resumenContrato.pctFacturado !== null ? (
                      <p>
                        Facturado: {formatearUSD(resumenContrato.totalFacturado)}{" "}
                        de {formatearUSD(resumenContrato.totalContrato)} (
                        {resumenContrato.pctFacturado.toFixed(1)}%)
                      </p>
                    ) : null}
                  </div>
                ) : null}
              </section>
            ) : null}

            {camposAdjudicacion.length > 0 ? (
              <section aria-label="Adjudicación">
                <h3 className={CLASE_TITULO_SECCION}>Adjudicación</h3>
                <dl className="mt-3 grid gap-x-6 gap-y-3 sm:grid-cols-2">
                  {camposAdjudicacion.map((campo) => (
                    <div key={campo.etiqueta}>
                      <dt className={CLASE_ETIQUETA_CAMPO}>{campo.etiqueta}</dt>
                      <dd className={`${CLASE_VALOR_CAMPO} whitespace-pre-line`}>
                        {campo.valor}
                      </dd>
                    </div>
                  ))}
                </dl>
                {reportePrecios !== null && !mostrarComparacion ? (
                  <p className="mt-3 text-sm text-slate-700">
                    {reportePrecios}
                  </p>
                ) : null}
              </section>
            ) : null}

            {(detalle.participantes ?? []).length > 0 ? (
              <section aria-label="Participantes">
                <h3 className={CLASE_TITULO_SECCION}>Participantes</h3>
                <div className="mt-3 overflow-x-auto">
                  <table className="w-full text-sm">
                    <thead>
                      <tr>
                        <th scope="col" className={CLASE_TH}>
                          Nombre
                        </th>
                        <th scope="col" className={CLASE_TH}>
                          Roles
                        </th>
                        <th scope="col" className={CLASE_TH}>
                          RUC
                        </th>
                        <th scope="col" className={`${CLASE_TH} pr-0`}>
                          Provincia · Cantón
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {(detalle.participantes ?? []).map((p, i) => (
                        <tr
                          key={`${p.nombre}-${i}`}
                          className="border-b border-slate-100 align-top"
                        >
                          <td className="py-1.5 pr-2 text-slate-900">
                            {p.nombre}
                          </td>
                          <td className="py-1.5 pr-2 whitespace-nowrap text-slate-700">
                            {p.roles.map((r) => etiquetaRol(r)).join(", ")}
                          </td>
                          <td className="py-1.5 pr-2 whitespace-nowrap text-slate-700">
                            {p.ruc ?? "—"}
                          </td>
                          <td className="py-1.5 whitespace-nowrap text-slate-700">
                            {ubicacion(p.provincia, p.canton) || "—"}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </section>
            ) : null}

            {(detalle.contratos ?? []).length > 0 ? (
              <section aria-label="Contratos">
                <h3 className={CLASE_TITULO_SECCION}>Contratos</h3>
                <div className="mt-3 overflow-x-auto">
                  <table className="w-full text-sm">
                    <thead>
                      <tr>
                        <th scope="col" className={CLASE_TH}>
                          Estado
                        </th>
                        <th scope="col" className={`${CLASE_TH} text-right`}>
                          Monto
                        </th>
                        <th scope="col" className={CLASE_TH}>
                          Firma
                        </th>
                        <th scope="col" className={`${CLASE_TH} pr-0`}>
                          Vigencia
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {(detalle.contratos ?? []).map((c, i) => {
                        const vigenciaPartes: string[] = [];
                        if (c.inicio != null && c.inicio !== "") {
                          vigenciaPartes.push(formatearFecha(c.inicio));
                        }
                        if (c.fin != null && c.fin !== "") {
                          vigenciaPartes.push(formatearFecha(c.fin));
                        }
                        const vigencia =
                          vigenciaPartes.join(" – ") ||
                          (c.duracion_dias != null
                            ? `${c.duracion_dias} días`
                            : "—");
                        return (
                          <tr
                            key={`${c.id ?? "contrato"}-${i}`}
                            className="border-b border-slate-100 align-top"
                          >
                            <td className="py-1.5 pr-2 text-slate-900">
                              {etiquetaEstadoContrato(c.estado)}
                            </td>
                            <td className="py-1.5 pr-2 text-right whitespace-nowrap text-slate-700">
                              {formatearUSD(c.monto)}
                            </td>
                            <td className="py-1.5 pr-2 whitespace-nowrap text-slate-700">
                              {c.fecha_firma != null && c.fecha_firma !== ""
                                ? formatearFecha(c.fecha_firma)
                                : "—"}
                            </td>
                            <td className="py-1.5 whitespace-nowrap text-slate-700">
                              {vigencia}
                              {c.duracion_dias != null &&
                              vigenciaPartes.length > 0
                                ? ` · ${c.duracion_dias} días`
                                : ""}
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              </section>
            ) : null}

            <section aria-label="Documentos del proceso">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <h3 className={CLASE_TITULO_SECCION}>
                  Documentos del proceso
                </h3>
                {!esCatalogo ? (
                  <button
                    type="button"
                    disabled={analizandoPliego}
                    onClick={() => void analizarPliegoCompleto()}
                    className={CLASE_BOTON_PRIMARIO}
                  >
                    {analizandoPliego
                      ? "Analizando…"
                      : "Ver requisitos y analizar el pliego completo"}
                  </button>
                ) : null}
              </div>
              {analizandoPliego ? (
                <p role="status" className="mt-2 text-sm text-slate-600">
                  Analizando pliego completo (documentos del SOCE + datos
                  del proceso + base legal)… puede tardar según el modelo
                  local.
                </p>
              ) : null}
              {errorPliego !== null ? (
                <div className="mt-2">
                  <StateBanner tipo="error" mensaje={errorPliego.mensaje} />
                </div>
              ) : null}
              {analisisPliego !== null && !analizandoPliego ? (
                <div className="mt-3 rounded-lg border border-emerald-200 bg-white p-4 shadow-sm">
                  <h4 className="text-base font-semibold text-slate-900">
                    Análisis del pliego completo
                  </h4>
                  <AnalisisPanel analisis={analisisPliego} />
                </div>
              ) : null}
              {errorEnlace !== null ? (
                <div className="mt-2">
                  <StateBanner tipo="error" mensaje={errorEnlace} />
                </div>
              ) : null}
              {/* Certificación presupuestaria: respaldo del monto del proceso. */}
              {!esCatalogo ? (
                <div className="mt-3 rounded-lg border border-emerald-200 bg-emerald-50 p-3">
                  <h4 className="text-sm font-semibold text-emerald-950">
                    Certificación presupuestaria
                  </h4>
                  <p className="mt-1 text-xs text-emerald-900">
                    Afecta al presupuesto de{" "}
                    {detalle?.entidad ?? proceso.entidad ?? "la entidad"} ·
                    proceso {codigoSercop} · monto{" "}
                    {formatearUSD(detalle?.monto_usd ?? proceso.monto_usd)}
                  </p>
                  {certificaciones.length > 0 ? (
                    <ul className="mt-2 flex flex-col divide-y divide-emerald-100">
                      {certificaciones.map((d) => (
                        <li
                          key={d.url}
                          className="flex flex-wrap items-center gap-2 py-1"
                        >
                          <span
                            title={d.url}
                            className="min-w-0 flex-1 truncate text-sm text-emerald-950"
                          >
                            {d.titulo}
                          </span>
                          {d.fecha !== null && d.fecha !== "" ? (
                            <span className="text-xs text-emerald-800">
                              {formatearFecha(d.fecha)}
                            </span>
                          ) : null}
                          {esUrlSoce(d.url) ? (
                            <button
                              type="button"
                              onClick={() =>
                                setDocPrevio({ nombre: d.titulo, url: d.url })
                              }
                              className="text-xs font-semibold text-emerald-800 hover:underline"
                            >
                              Previsualizar
                            </button>
                          ) : null}
                          <button
                            type="button"
                            disabled={abriendoDocUrl === d.url}
                            onClick={() => void abrirDocumento(d.url)}
                            className="text-xs font-semibold text-emerald-800 hover:underline disabled:cursor-not-allowed disabled:opacity-50"
                          >
                            {abriendoDocUrl === d.url
                              ? "Abriendo…"
                              : "Descargar"}
                          </button>
                        </li>
                      ))}
                    </ul>
                  ) : (
                    <p className="mt-2 text-xs text-emerald-900">
                      No se encontró entre los documentos publicados. Debe
                      constar en el expediente antes de la convocatoria y
                      respalda el monto del proceso.
                    </p>
                  )}
                </div>
              ) : null}
              {(detalle.documentos ?? []).length > 0 ? (
                  <ul className="mt-2 flex flex-col divide-y divide-slate-100">
                    {(detalle.documentos ?? []).map((doc) => (
                      <li
                        key={doc.url}
                        className="flex flex-wrap items-center gap-2 py-2"
                      >
                        <span
                          title={doc.url}
                          className="min-w-0 flex-1 truncate text-sm text-slate-800"
                        >
                          {doc.titulo}
                        </span>
                        {doc.formato !== null && doc.formato !== "" ? (
                          <span className="text-xs text-slate-500">
                            {doc.formato}
                          </span>
                        ) : null}
                        {doc.fecha !== null && doc.fecha !== "" ? (
                          <span className="text-xs text-slate-500">
                            {formatearFecha(doc.fecha)}
                          </span>
                        ) : null}
                        {esUrlSoce(doc.url) ? (
                          <button
                            type="button"
                            onClick={() =>
                              setDocPrevio({ nombre: doc.titulo, url: doc.url })
                            }
                            className="text-xs font-semibold text-emerald-800 hover:underline"
                          >
                            Previsualizar
                          </button>
                        ) : null}
                        <button
                          type="button"
                          disabled={abriendoDocUrl === doc.url}
                          onClick={() => void abrirDocumento(doc.url)}
                          className="text-xs font-semibold text-emerald-800 hover:underline disabled:cursor-not-allowed disabled:opacity-50"
                        >
                          {abriendoDocUrl === doc.url
                            ? "Abriendo…"
                            : "Descargar"}
                        </button>
                      </li>
                    ))}
                  </ul>
              ) : null}

              {esCatalogo ? (
                <p className="mt-4 text-sm text-slate-600">
                  El catálogo electrónico no tiene documentos anexos en el
                  SOCE. La información del proceso está en los datos
                  abiertos.
                </p>
              ) : (
              <div className="mt-4">
                <h4 className="text-sm font-medium text-slate-700">
                  Documentos anexos (SOCE)
                  {docsSorce !== null ? ` (${docsSorce.length})` : ""}
                </h4>
                {ultimaCargaSorce !== null ? (
                  <p className="mt-1 text-xs text-slate-500">
                    Última carga: {formatearFecha(ultimaCargaSorce)}
                  </p>
                ) : null}
                {cargandoSorce ? (
                  <p
                    aria-busy="true"
                    className="mt-2 text-sm text-slate-600"
                  >
                    Cargando documentos anexos del SOCE…
                  </p>
                ) : errorDocsSorce !== null ? (
                  <>
                    <p className="mt-2 text-sm text-slate-600">
                      {errorDocsSorce}
                    </p>
                    {botonesSoce}
                  </>
                ) : docsSorce !== null && docsSorce.length === 0 ? (
                  <>
                    <p className="mt-2 text-sm text-slate-600">
                      No se pudieron verificar documentos anexos públicos
                      para este código en el SOCE (el portal puede no
                      exponerlos con este código o requerir sesión). Usa
                      los botones para abrirlos o buscar el proceso.
                    </p>
                    {botonesSoce}
                  </>
                ) : docsSorce !== null ? (
                  <ul className="mt-2 flex flex-col divide-y divide-slate-100">
                    {agruparDocumentosPartes(docsSorce).map((grupo) => {
                      const doc = grupo[0];
                      const partesMeta = [
                        doc.categoria,
                        doc.fecha !== null && doc.fecha !== ""
                          ? formatearFecha(doc.fecha)
                          : null,
                        doc.subido_por,
                      ].filter(
                        (v): v is string => v != null && v.trim() !== "",
                      );
                      const meta = partesMeta.join(" · ");
                      return (
                        <li
                          key={doc.url}
                          className="flex flex-wrap items-center gap-2 py-2"
                        >
                          <span
                            aria-hidden="true"
                            className="rounded bg-slate-100 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-slate-600"
                          >
                            {insigniaExtension(doc.nombre)}
                          </span>
                          <span
                            title={doc.url}
                            className="min-w-0 flex-1"
                          >
                            <span className="block truncate text-sm text-slate-800">
                              {grupo.length > 1
                                ? `${doc.nombre} … ${grupo[grupo.length - 1].nombre} (${grupo.length} partes)`
                                : doc.nombre}
                            </span>
                            {meta !== "" ? (
                              <span className="block text-xs text-slate-500">
                                {meta}
                              </span>
                            ) : null}
                          </span>
                          <button
                            type="button"
                            onClick={() =>
                              setDocPrevio({
                                nombre:
                                  grupo.length > 1
                                    ? `${doc.nombre} … (${grupo.length} partes)`
                                    : doc.nombre,
                                categoria: doc.categoria,
                                url: doc.url,
                                urls: grupo.map((d) => d.url),
                              })
                            }
                            className="text-xs font-semibold text-emerald-800 hover:underline"
                          >
                            Previsualizar
                          </button>
                          <button
                            type="button"
                            disabled={abriendoDocUrl === doc.url}
                            onClick={() => void abrirDocumento(doc.url)}
                            className="text-xs font-semibold text-emerald-800 hover:underline disabled:cursor-not-allowed disabled:opacity-50"
                          >
                            {abriendoDocUrl === doc.url
                              ? "Abriendo…"
                              : "Descargar"}
                          </button>
                        </li>
                      );
                    })}
                  </ul>
                ) : null}
              </div>
              )}
            </section>
          </>
        ) : null}
      </div>
      <VistaPreviaDocumento
        doc={docPrevio}
        onCerrar={() => setDocPrevio(null)}
        onDescargar={(u) => void abrirDocumento(u)}
        codigoProceso={codigoSercop}
      />
    </section>
  );
}
