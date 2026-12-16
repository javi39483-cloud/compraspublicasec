import { useEffect, useMemo, useRef, useState } from "react";
import {
  aCommandError,
  abrirEnlace,
  buscarInfimasSoce,
  buscarNecesidadesSoce,
  listFavorites,
  searchProcesses,
  toggleFavorite,
  URL_SOCE_IC,
  URL_SOCE_NCO,
} from "../lib/api";
import {
  TIPOS_DIRECTOS,
  codigoProcesoVisible,
  tituloProcesoVisible,
  esCatalogoElectronico,
  etiquetaTipoProceso,
  formatearFecha,
  formatearFechaHora,
  formatearUSD,
} from "../lib/format";
import { cantonesDeProvincia, PROVINCIAS_EC } from "../lib/geoEcuador";
import {
  coincideEstado,
  construirParams,
  esTerminoCpc,
  filtrarInfimas,
  hayFiltrosCliente,
  isoLocalDiasAtras,
  normalizarClave,
  ordenarInfimas,
  primerProductoCoincidente,
  tipoParaSegmentoInfimas,
  TIPO_CATALOGO_DIRECTA,
  type FiltroEstado,
  type FiltrosInfimas,
  type OrdenInfimas,
} from "../lib/searchFilters";
import type {
  CommandError,
  Favorite,
  InfimaSoce,
  NecesidadSoce,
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

/**
 * Segmento de la vista: directas OCDS (ínfimas, catálogo o todas) o las
 * búsquedas públicas del SOCE (necesidades NIC e ínfimas registradas IC),
 * con estado y carga propios, fuera de la paginación OCDS.
 */
type SegmentoInfimas = "infimas" | "catalogo" | "todas" | "nic" | "ic";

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
  const [segmento, setSegmento] = useState<SegmentoInfimas>("infimas");

  // Filtros del SERVIDOR (se consultan al SERCOP al buscar/paginar).
  const [ano, setAno] = useState(String(ANO_ACTUAL));
  const [texto, setTexto] = useState("");
  const [entidad, setEntidad] = useState("");
  const [tipoFiltro, setTipoFiltro] = useState("");
  const [estadoFiltroInfimas, setEstadoFiltroInfimas] =
    useState<FiltroEstado>("todos");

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

  // Búsquedas SOCE (segmentos NIC e IC): estado local propio, sin tocar
  // los params/paginación OCDS (`ultimosParams`).
  const [descNic, setDescNic] = useState("");
  const [estadoNic, setEstadoNic] = useState("todos");
  const [resultadosNic, setResultadosNic] = useState<NecesidadSoce[] | null>(
    null,
  );
  const [cargandoNic, setCargandoNic] = useState(false);
  const [errorNic, setErrorNic] = useState<CommandError | null>(null);
  const nicSeqRef = useRef(0);
  const [palabraClaveIc, setPalabraClaveIc] = useState("");
  const [cpcIc, setCpcIc] = useState("");
  const [facturaIc, setFacturaIc] = useState("");
  const [tipoIc, setTipoIc] = useState("");
  const [resultadosIc, setResultadosIc] = useState<InfimaSoce[] | null>(null);
  const [cargandoIc, setCargandoIc] = useState(false);
  const [errorIc, setErrorIc] = useState<CommandError | null>(null);
  const icSeqRef = useRef(0);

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
    cambios?: {
      texto?: string;
      entidad?: string;
      tipo?: string;
      segmento?: SegmentoInfimas;
    },
  ): SearchParams | null {
    const segCrudo = cambios?.segmento ?? segmento;
    // Los segmentos SOCE no pasan por aquí (tienen su propia búsqueda);
    // ante cualquier valor no-OCDS se trata como ínfimas por seguridad.
    const seg =
      segCrudo === "catalogo" || segCrudo === "todas" ? segCrudo : "infimas";
    return construirParams(
      {
        ano,
        texto: cambios?.texto ?? texto,
        entidad: cambios?.entidad ?? entidad,
        proveedor: "",
        // Tipo de servidor por segmento: catálogo fijo; ínfimas/todas con
        // el elegido o ninguno (sin default «Contratacion directa»: en
        // vivo filtraba casi todo). Ver `tipoParaSegmentoInfimas`.
        tipo: tipoParaSegmentoInfimas(seg, cambios?.tipo ?? tipoFiltro) ?? "",
        metodo: "direct",
      },
      paginaDestino,
    );
  }

  /** Cambio de segmento: re-consulta la página 1 con los params del segmento. */
  function cambiarSegmento(nuevo: SegmentoInfimas): void {
    setSegmento(nuevo);
    // Segmentos SOCE (NIC/IC): sin fetch automático; se busca al pulsar
    // Buscar (NIC exige ≥5 caracteres de descripción, como el portal).
    if (nuevo === "nic" || nuevo === "ic") return;
    const params = paramsDesdeEntradas(1, { segmento: nuevo });
    if (params === null) {
      setErrorLocal("Revisa el año (entre 2015 y el actual).");
      return;
    }
    void buscar(1, params, nuevo);
  }

  async function buscar(
    paginaDestino: number,
    paramsExplicitos?: SearchParams,
    segmentoExplicito?: SegmentoInfimas,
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

      // Auto-relleno: en el segmento Ínfimas (tras excluir CE en cliente)
      // o con el filtro de estado activo (cualquier segmento OCDS), si
      // quedan menos de 5 visibles se siguen trayendo páginas siguientes
      // (máx. 5 fetches extra) y se acumulan sobre la misma página
      // fusionada hasta juntar 5 visibles o agotar páginas.
      // `pagina`/`ultimosParams` quedan en la última página traída, así
      // «Siguiente» continúa desde ahí. Ambos filtros (CE + estado) se
      // componen al contar visibles.
      const seg = segmentoExplicito ?? segmento;
      const excluirCeAuto = seg === "infimas";
      if (excluirCeAuto || estadoFiltroInfimas !== "todos") {
        const filtrosVacios: FiltrosInfimas = {
          provincia: "",
          canton: "",
          fechaDesde: "",
          fechaHasta: "",
          montoMin: "",
          montoMax: "",
        };
        const filtrosClienteActual: FiltrosInfimas = {
          provincia,
          canton,
          fechaDesde,
          fechaHasta,
          montoMin,
          montoMax,
        };
        const visiblesDe = (items: readonly ProcesoResumen[]): number =>
          filtrarInfimas(items, filtrosClienteActual, excluirCeAuto).filter(
            (p) => coincideEstado(p.estado, estadoFiltroInfimas),
          ).length;
        let acumuladas: ProcesoResumen[] = [...outcome.pagina.procesos];
        let paginaActual = outcome.pagina.pagina;
        const totalPaginas = outcome.pagina.paginas;
        const total = outcome.pagina.total;
        let fetchesExtra = 0;
        while (
          visiblesDe(acumuladas) < 5 &&
          fetchesExtra < 5 &&
          total !== null &&
          total > 0 &&
          (totalPaginas === null || paginaActual < totalPaginas)
        ) {
          if (seq !== seqRef.current) return;
          const paginaSiguiente = paginaActual + 1;
          let extra: SearchOutcome;
          try {
            extra = await searchProcesses({
              ...params,
              page: paginaSiguiente,
            });
          } catch {
            break; // se conserva lo ya acumulado; sin romper la búsqueda
          }
          if (seq !== seqRef.current) return;
          fetchesExtra += 1;
          paginaActual = extra.pagina.pagina;
          const nuevos = excluirCeAuto
            ? filtrarInfimas(extra.pagina.procesos, filtrosVacios, true)
            : extra.pagina.procesos;
          if (nuevos.length > 0) {
            acumuladas = [...acumuladas, ...nuevos];
            const fusion = acumuladas;
            setResultado((prev) =>
              prev === null
                ? prev
                : {
                    ...prev,
                    pagina: { ...prev.pagina, procesos: fusion },
                  },
            );
          }
          if (extra.pagina.procesos.length === 0) break;
        }
        if (fetchesExtra > 0 && seq === seqRef.current) {
          setPagina(paginaActual);
          setUltimosParams({ ...params, page: paginaActual });
        }
      }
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
      void buscar(
        paginaDestino,
        { ...ultimosParams, page: paginaDestino },
        segmento,
      );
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

  /** Búsqueda NIC en el SOCE (≥5 caracteres, como exige el portal). */
  async function buscarNic(): Promise<void> {
    const descripcion = descNic.trim();
    if (descripcion.length < 5 || cargandoNic) return;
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
   * criterio). La palabra clave manda: si parece CPC (dígitos ≥4 o con
   * puntos) va como `cpc`; si no, como `objeto`. CPC/factura ingresados
   * en los campos secundarios se conservan (si la palabra clave es CPC
   * y también hay CPC en su campo, manda la palabra clave).
   */
  async function buscarIc(): Promise<void> {
    const clave = palabraClaveIc.trim();
    const claveEsCpc = clave !== "" && esTerminoCpc(clave);
    const consulta = {
      factura: facturaIc.trim() === "" ? null : facturaIc.trim(),
      cpc: claveEsCpc
        ? clave
        : cpcIc.trim() === ""
          ? null
          : cpcIc.trim(),
      objeto: claveEsCpc || clave === "" ? null : clave,
      tipo_compra: tipoIc === "" ? null : tipoIc,
    };
    if (
      consulta.factura === null &&
      consulta.cpc === null &&
      consulta.objeto === null
    ) {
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
  // Opciones de provincia/cantón del dataset completo (no de la página):
  // el filtrado sigue siendo sobre los ítems de la(s) página(s) traída(s).
  const cantones = cantonesDeProvincia(provincia);
  const filtrosCliente: FiltrosInfimas = {
    provincia,
    canton,
    fechaDesde,
    fechaHasta,
    montoMin,
    montoMax,
  };
  // En el segmento Ínfima y directas las compras de catálogo
  // electrónico que traiga el servidor se apartan también en cliente.
  const excluirCatalogo = segmento === "infimas";
  const visibles = ordenarInfimas(
    filtrarInfimas(procesosPagina, filtrosCliente, excluirCatalogo).filter(
      (p) => coincideEstado(p.estado, estadoFiltroInfimas),
    ),
    orden,
  );
  const clienteActivo =
    hayFiltrosCliente(filtrosCliente) ||
    excluirCatalogo ||
    estadoFiltroInfimas !== "todos";
  const total = resultado?.pagina.total ?? null;
  const sinResultadosServidor =
    resultado !== null && procesosPagina.length === 0;
  const sinResultadosCliente =
    resultado !== null && procesosPagina.length > 0 && visibles.length === 0;
  // Filas NIC visibles según provincia/cantón elegidos (dataset completo;
  // comparación sin caso) y la palabra clave tal como se buscó (código
  // NIC- parcial o descripción, normalizada sin diacríticos).
  const nicFiltradas = (resultadosNic ?? []).filter((n) => {
    const terminoNic = normalizarClave(descNic);
    const coincideTermino =
      terminoNic === "" ||
      n.codigo.toLowerCase().includes(descNic.trim().toLowerCase()) ||
      normalizarClave(n.descripcion ?? "").includes(terminoNic);
    return (
      coincideTermino &&
      (estadoNic === "todos" ||
        (n.estado ?? "").trim().toLowerCase() ===
          estadoNic.trim().toLowerCase()) &&
      (provincia === "" ||
        (n.provincia ?? "").trim().toLowerCase() ===
          provincia.trim().toLowerCase()) &&
      (canton === "" ||
        (n.canton ?? "").trim().toLowerCase() ===
          canton.trim().toLowerCase())
    );
  });
  // Estados distintos presentes en las filas NIC traídas (para el select
  // de estado del segmento: se adapta a lo que el SOCE devuelva).
  const estadosNic = [
    ...new Set(
      (resultadosNic ?? [])
        .map((n) => n.estado?.trim() ?? "")
        .filter((e) => e !== ""),
    ),
  ].sort((a, b) => a.localeCompare(b, "es"));
  // Filas IC visibles según la palabra clave (sobre lo ya traído del
  // servidor): objeto, descripción CPC, CPC, factura o razón social.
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

  function cambiarProvincia(valor: string): void {
    setProvincia(valor);
    // Cascada: si el cantón vigente no existe en la nueva provincia, se limpia.
    if (canton !== "" && !cantonesDeProvincia(valor).includes(canton)) {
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
    setEstadoFiltroInfimas("todos");
    limpiarCliente();
    setOrden("recientes");
    setMasFiltrosAbiertos(false);
    setSeleccionado(null);
    const tipoSegmento = tipoParaSegmentoInfimas(
      segmento === "catalogo" || segmento === "todas" ? segmento : "infimas",
      "",
    );
    void buscar(1, {
      year: ANO_ACTUAL,
      page: 1,
      metodo: "direct",
      ...(tipoSegmento !== undefined ? { tipo: tipoSegmento } : {}),
    });
  }

  function reintentar(): void {
    if (ultimosParams !== null) {
      void buscar(ultimosParams.page ?? pagina, ultimosParams, segmento);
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
  if (tipoFiltro !== "" && segmento !== "catalogo") {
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
    if (
      excluirCatalogo &&
      estadoFiltroInfimas === "todos" &&
      !hayFiltrosCliente(filtrosCliente) &&
      visibles.length === 0 &&
      procesosPagina.length > 0 &&
      total !== null &&
      total > 0
    ) {
      // La página trajo resultados pero la exclusión cliente de CE los
      // apartó todos: decirlo en el conteo en vez de un «0» genérico.
      textoConteo =
        "En estas páginas solo hay catálogo electrónico — pulsa Siguiente para seguir buscando ínfimas.";
    } else if (clienteActivo) {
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
            {tituloProcesoVisible(p.titulo, p.ocid)}
          </button>
        </div>
        {(() => {
          const prod = primerProductoCoincidente(p.productos, texto);
          return prod !== null ? (
            <p className="mt-1 text-xs text-slate-500">Producto: {prod}</p>
          ) : null;
        })()}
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
            <div className="px-6 pt-4">
              <div
                className="inline-flex flex-wrap rounded-md border border-slate-300 p-0.5"
                role="group"
                aria-label="Segmento de contratación directa"
              >
                {(
                  [
                    ["infimas", "Ínfima y directas"],
                    ["catalogo", "Catálogo electrónico"],
                    ["todas", "Todas las directas"],
                    ["nic", "Necesidades NIC (SOCE)"],
                    ["ic", "Ínfimas SOCE (IC)"],
                  ] as [SegmentoInfimas, string][]
                ).map(([valor, etiqueta]) => (
                  <button
                    key={valor}
                    type="button"
                    aria-pressed={segmento === valor}
                    disabled={cargando || cargandoNic || cargandoIc}
                    onClick={() => cambiarSegmento(valor)}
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
                Aquí se listan contrataciones adjudicadas por vía directa
                desde los datos abiertos oficiales. Las necesidades de
                ínfima cuantía (códigos NIC-…) y las facturas de ínfimas
                también se buscan aquí desde el portal público del SOCE
                (segmentos «Necesidades NIC (SOCE)» e «Ínfimas SOCE
                (IC)»); para cotizar en una necesidad necesitas tu cuenta
                del SOCE.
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
                        Descripción de la necesidad
                      </label>
                      <input
                        id="nic-desc"
                        type="text"
                        maxLength={200}
                        placeholder="Ej.: SERVICIO DE LIMPIEZA"
                        value={descNic}
                        disabled={cargandoNic}
                        onChange={(e) => setDescNic(e.currentTarget.value)}
                        className={claseInput}
                      />
                      <p className="mt-1 text-xs text-slate-500">
                        Escribe la descripción (mín. 5) o pega el código
                        NIC-…
                      </p>
                    </div>
                    <button
                      type="submit"
                      disabled={cargandoNic || descNic.trim().length < 5}
                      className={CLASE_BOTON_PRIMARIO}
                    >
                      {cargandoNic ? "Buscando…" : "Buscar"}
                    </button>
                  </div>
                </form>
                <div className="mt-3 grid max-w-3xl grid-cols-2 gap-3 lg:grid-cols-3">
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
                        mensaje="Sin resultados para esa búsqueda en el SOCE. Prueba con un texto más corto o distinto."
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
            ) : segmento === "ic" ? (
              <section aria-label="Ínfimas SOCE (IC)" className="px-6 pt-4">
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
                  </div>
                  <div className="mt-3 flex flex-wrap items-center gap-2">
                    <button
                      type="submit"
                      disabled={
                        cargandoIc ||
                        (palabraClaveIc.trim() === "" &&
                          cpcIc.trim() === "" &&
                          facturaIc.trim() === "")
                      }
                      className={CLASE_BOTON_PRIMARIO}
                    >
                      {cargandoIc ? "Buscando…" : "Buscar"}
                    </button>
                    <p className="text-xs text-slate-500">
                      Ingresa al menos uno: palabra clave (si parece un CPC
                      se busca por CPC; si no, por objeto), CPC o número de
                      factura. La búsqueda usa por defecto los últimos 6
                      meses (la ventana del portal).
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
                        mensaje="Sin resultados para esa búsqueda en el SOCE. Prueba con otro objeto, CPC o número de factura."
                      />
                    ) : (
                      <>
                        <p className="text-sm text-slate-600">
                          {icFiltradas.length} ínfimas en esta búsqueda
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
                  público del SOCE (ventana de los últimos 6 meses).
                </p>
              </section>
            ) : (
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
                    Palabra clave (título, objeto o producto)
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
                  <p className="mt-1 text-xs text-slate-500">
                    Con o sin tildes da igual: «vehiculos» también encuentra
                    «VEHÍCULOS».
                  </p>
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
                    value={
                      segmento === "catalogo" ? TIPO_CATALOGO_DIRECTA : tipoFiltro
                    }
                    disabled={cargando || segmento === "catalogo"}
                    onChange={(e) => setTipoFiltro(e.currentTarget.value)}
                    className={claseInput}
                  >
                    {segmento === "catalogo" ? (
                      <option value={TIPO_CATALOGO_DIRECTA}>
                        {TIPO_CATALOGO_DIRECTA}
                      </option>
                    ) : (
                      <>
                        <option value="">Todos los tipos</option>
                        {TIPOS_DIRECTOS.map((t) => (
                          <option key={t} value={t}>
                            {t}
                          </option>
                        ))}
                      </>
                    )}
                  </select>
                </div>
                <div>
                  <label htmlFor="inf-estado" className={claseEtiqueta}>
                    Estado
                  </label>
                  <select
                    id="inf-estado"
                    value={estadoFiltroInfimas}
                    disabled={cargando}
                    onChange={(e) =>
                      setEstadoFiltroInfimas(
                        e.currentTarget.value as FiltroEstado,
                      )
                    }
                    className={claseInput}
                  >
                    <option value="todos">Todos los estados</option>
                    <option value="en_curso">En curso</option>
                    <option value="finalizados">Finalizados</option>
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
                    {PROVINCIAS_EC.map((p) => (
                      <option key={p.provincia} value={p.provincia}>
                        {p.provincia}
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
                    disabled={cargando || provincia === ""}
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
                  mensaje={
                    excluirCatalogo &&
                    estadoFiltroInfimas === "todos" &&
                    !hayFiltrosCliente(filtrosCliente)
                      ? "En estas páginas solo hay catálogo electrónico — pulsa Siguiente para seguir buscando ínfimas."
                      : "Ninguna ínfima de esta página coincide con los filtros de provincia, cantón, fechas o montos. Ajusta los filtros o ve a otra página."
                  }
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
