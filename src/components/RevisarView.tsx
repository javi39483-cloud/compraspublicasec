import { useEffect, useState } from "react";
import {
  aCommandError,
  agregarDocumentosAnalisis,
  agregarDocumentosLegales,
  analizarDocumento,
  checklistUshay,
  cotejarDocumentos,
  desempaquetarUshay,
  desempaquetarUshayRutas,
  detectarIA,
  elegirRutaGuardadoDocumento,
  eliminarDocumentoAnalisis,
  eliminarDocumentoLegal,
  firmarDocumentoP12,
  generarPerfilIntegridad,
  guardarCertificadoFirmado,
  guardarTextoArchivo,
  iaRemotaPresenteIncompleta,
  leerIaRemota,
  listarDocumentosAnalisis,
  listarDocumentosLegales,
  seleccionarDocumentosAnalisis,
  seleccionarCertificadoP12,
  seleccionarDocumentosRevision,
  verificarIntegridad,
  verTextoDocumento,
  verTextoDocumentoLegal,
} from "../lib/api";
import { formatearFechaHora, formatearTamano } from "../lib/format";
import { sugerirTipoDocumento } from "../lib/searchFilters";
import { esUshayConSecciones, seccionesUshay } from "../lib/ushay";
import type {
  AnalisisIA,
  CertificadoIntegridad,
  CommandError,
  DocEntrada,
  InfoIA,
  ResultadoFirma,
  TipoDocumento,
} from "../lib/types";
import { AnalisisPanel } from "./AnalisisPanel";
import { CLASE_BOTON_PRIMARIO, CLASE_BOTON_SECUNDARIO } from "./clases";
import { StateBanner, type TipoBanner } from "./StateBanner";

const FOCO =
  "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-emerald-700";
const MENSAJE_RECARGA_FALLIDA =
  "La acción se aplicó, pero no se pudo refrescar la lista.";

interface Aviso {
  tipo: TipoBanner;
  mensaje: string;
}

/** Modelo por defecto: el primer Qwen de la lista, o el primero que haya. */
function modeloPorDefecto(modelos: string[]): string {
  const qwen = modelos.find((m) => m.toLowerCase().includes("qwen"));
  return qwen ?? modelos[0] ?? "";
}

const REQUERIDOS_CHECKLIST_LOCAL: TipoDocumento[] = [
  "Pliego",
  "PAC",
  "Informe de Necesidad",
  "Estudio de Mercado",
  "Términos de Referencia",
  "Especificaciones Técnicas",
  "Certificación Presupuestaria",
  "Resolución",
  "Garantía",
  "Oferta",
];

/** Tipos del expediente que faltan entre los nombres dados: lo calcula el
 * backend (misma lista que el análisis); si no responde, se calcula local. */
async function faltantesChecklist(nombres: string[]): Promise<string[]> {
  try {
    return await checklistUshay(nombres);
  } catch {
    const tipos = new Set(nombres.map((n) => sugerirTipoDocumento(n)));
    return REQUERIDOS_CHECKLIST_LOCAL.filter((t) => !tipos.has(t));
  }
}

/**
 * Vista «Documentos»: documentos del usuario (copias locales bajo
 * `app_data/analisis/`) con texto extraído en esta PC y análisis opcional
 * con un modelo Qwen local vía Ollama (loopback). Sin Ollama se muestra
 * el aviso honesto y se puede seguir leyendo el texto extraído; el
 * análisis degrada a un resumen básico extractivo (sin IA ni citas).
 * La sección «Cotejar documentos» contrasta el pliego contra el Informe
 * de Necesidad, el Estudio de Mercado, las Especificaciones Técnicas y
 * los Términos de Referencia elegidos en disco (sin persistir).
 * La base legal local es opcional: sin ella el análisis no cita normas.
 *
 * Todos los textos del usuario/modelo se renderizan como texto React,
 * nunca HTML.
 */

const TIPOS_COTEJO: TipoDocumento[] = [
  "Pliego",
  "PAC",
  "Informe de Necesidad",
  "Estudio de Mercado",
  "Especificaciones Técnicas",
  "Términos de Referencia",
  "Certificación Presupuestaria",
  "Resolución",
  "Garantía",
  "Oferta",
  "Otro",
];

const TIPOS_REFERENCIA_COTEJO: TipoDocumento[] = [
  "Informe de Necesidad",
  "Estudio de Mercado",
  "Especificaciones Técnicas",
  "Términos de Referencia",
];

interface EntradaCotejo {
  ruta: string;
  nombre: string;
  tipo: TipoDocumento;
}

function nombreDeRuta(ruta: string): string {
  const partes = ruta.split(/[\\/]/);
  return partes[partes.length - 1] || ruta;
}
interface RevisarViewProps {
  /** Código de proceso precargado (desde «Analizar con IA» de la ficha). */
  initialCodigoProceso?: string;
}

export function RevisarView({ initialCodigoProceso }: RevisarViewProps) {
  const [documentos, setDocumentos] = useState<DocEntrada[]>([]);
  const [legales, setLegales] = useState<DocEntrada[]>([]);
  const [cargando, setCargando] = useState(true);
  const [error, setError] = useState<CommandError | null>(null);
  const [aviso, setAviso] = useState<Aviso | null>(null);

  const [infoIA, setInfoIA] = useState<InfoIA | null>(null);
  const [cargandoIA, setCargandoIA] = useState(false);
  const [modeloSel, setModeloSel] = useState("");
  const [codigoProceso, setCodigoProceso] = useState(
    initialCodigoProceso ?? "",
  );

  const [agregandoDoc, setAgregandoDoc] = useState(false);
  const [agregandoLegal, setAgregandoLegal] = useState(false);
  const [analizandoId, setAnalizandoId] = useState<string | null>(null);
  const [analisis, setAnalisis] = useState<AnalisisIA | null>(null);
  const [analisisNombre, setAnalisisNombre] = useState("");
  const [analisisDocId, setAnalisisDocId] = useState<string | null>(null);

  const [confirmandoId, setConfirmandoId] = useState<string | null>(null);
  const [confirmandoLegalId, setConfirmandoLegalId] = useState<string | null>(
    null,
  );

  const [textoNombre, setTextoNombre] = useState<string | null>(null);
  const [textoDocId, setTextoDocId] = useState<string | null>(null);
  const [textoContenido, setTextoContenido] = useState("");
  const [filtroUshay, setFiltroUshay] = useState("");
  const [desempaquetandoId, setDesempaquetandoId] = useState<string | null>(
    null,
  );
  const [desempaquetandoCotejo, setDesempaquetandoCotejo] = useState<
    string | null
  >(null);
  const [certificado, setCertificado] = useState<{
    nombre: string;
    cert: CertificadoIntegridad;
  } | null>(null);
  // Firma electrónica del certificado con un .p12 (no se guarda la clave).
  const [p12Ruta, setP12Ruta] = useState<string | null>(null);
  const [p12Clave, setP12Clave] = useState("");
  const [firmando, setFirmando] = useState(false);
  const [firma, setFirma] = useState<ResultadoFirma | null>(null);
  const [firmaError, setFirmaError] = useState<string | null>(null);
  const [firmaAviso, setFirmaAviso] = useState<string | null>(null);
  const [firmaDocId, setFirmaDocId] = useState("");
  const [lugarFirma, setLugarFirma] = useState("");
  const [firmaContenido, setFirmaContenido] = useState<string | null>(null);
  const [integridadDocId, setIntegridadDocId] = useState("");
  const [verificandoIntegridad, setVerificandoIntegridad] = useState(false);
  // Generación del Perfil de Integridad desde un código de proceso.
  const [codigoPerfil, setCodigoPerfil] = useState("");
  const [oferentePerfil, setOferentePerfil] = useState("");
  const [rucPerfil, setRucPerfil] = useState("");
  const [calidadPerfil, setCalidadPerfil] = useState(
    "por mis propios derechos",
  );
  const [generandoPerfil, setGenerandoPerfil] = useState(false);
  const [perfilGenerado, setPerfilGenerado] = useState<string | null>(null);
  const [avisoPerfil, setAvisoPerfil] = useState<string | null>(null);
  const [cargandoTexto, setCargandoTexto] = useState(false);

  // Cotejo multi-documento (rutas en disco; no se copian ni persisten).
  const [cotejoDocs, setCotejoDocs] = useState<EntradaCotejo[]>([]);
  const [agregandoCotejo, setAgregandoCotejo] = useState(false);
  const [cotejando, setCotejando] = useState(false);
  const [resultadoCotejo, setResultadoCotejo] = useState<AnalisisIA | null>(
    null,
  );
  const [errorCotejo, setErrorCotejo] = useState<CommandError | null>(null);

  async function cargarDocumentos(): Promise<void> {
    setCargando(true);
    setError(null);
    try {
      const [docs, legs] = await Promise.all([
        listarDocumentosAnalisis(),
        listarDocumentosLegales(),
      ]);
      setDocumentos(docs);
      setLegales(legs);
    } catch (e) {
      setError(
        aCommandError(
          e,
          "No se pudieron cargar tus documentos. Inténtalo de nuevo.",
        ),
      );
    } finally {
      setCargando(false);
    }
  }

  async function cargarIA(): Promise<void> {
    setCargandoIA(true);
    try {
      const info = await detectarIA();
      setInfoIA(info);
      if (info.disponible) {
        setModeloSel((prev) =>
          prev !== "" && info.modelos.includes(prev)
            ? prev
            : modeloPorDefecto(info.modelos),
        );
      } else {
        setModeloSel("");
      }
    } catch (e) {
      setError(
        aCommandError(
          e,
          "No se pudo detectar la IA local. Puedes seguir leyendo el texto de tus documentos.",
        ),
      );
    } finally {
      setCargandoIA(false);
    }
  }

  useEffect(() => {
    void cargarDocumentos();
    void cargarIA();
    // Solo al montar: las demás cargas son acciones explícitas.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /** Recarga tras una mutación ya aplicada; si falla, avisa sin culparla. */
  async function recargarTrasMutacion(
    recargar: () => Promise<DocEntrada[]>,
    aplicar: (valor: DocEntrada[]) => void,
  ): Promise<boolean> {
    try {
      aplicar(await recargar());
      return true;
    } catch {
      setAviso({ tipo: "aviso", mensaje: MENSAJE_RECARGA_FALLIDA });
      return false;
    }
  }

  async function agregar(esLegal: boolean): Promise<void> {
    if (esLegal ? agregandoLegal : agregandoDoc) return;
    let rutas: string[];
    try {
      rutas = await seleccionarDocumentosAnalisis();
    } catch (e) {
      setError(
        aCommandError(e, "No se pudo abrir el selector de archivos."),
      );
      return;
    }
    if (rutas.length === 0) return; // Cancelado en el selector: silencio.
    if (esLegal) {
      setAgregandoLegal(true);
    } else {
      setAgregandoDoc(true);
    }
    setError(null);
    setAviso(null);
    try {
      const agregados = esLegal
        ? await agregarDocumentosLegales(rutas)
        : await agregarDocumentosAnalisis(rutas);
      // Un .ushay trae todo el expediente: se desempaqueta al ingresarlo
      // para tener cada documento interno disponible por separado.
      let internos = 0;
      const nombresInternos: string[] = [];
      if (!esLegal) {
        for (const doc of agregados) {
          if (doc.nombre_original.toLowerCase().endsWith(".ushay")) {
            try {
              const nuevos = await desempaquetarUshay([doc.id]);
              internos += nuevos.length;
              nombresInternos.push(...nuevos.map((d) => d.nombre_original));
            } catch {
              // El USHAY queda agregado aunque no se pueda desempaquetar.
            }
          }
        }
      }
      const ok = esLegal
        ? await recargarTrasMutacion(listarDocumentosLegales, setLegales)
        : await recargarTrasMutacion(listarDocumentosAnalisis, setDocumentos);
      if (ok) {
        const base =
          agregados.length === 1
            ? "1 documento agregado."
            : `${agregados.length} documentos agregados.`;
        let mensaje = base;
        if (internos > 0) {
          mensaje = `${base} Se desempaquetaron ${internos} documentos internos del USHAY.`;
          const faltan = await faltantesChecklist(nombresInternos);
          mensaje +=
            faltan.length > 0
              ? ` No constan: ${faltan.join(", ")}.`
              : " Consta el expediente completo.";
        }
        setAviso({ tipo: "exito", mensaje });
      }
    } catch (e) {
      setError(
        aCommandError(
          e,
          esLegal
            ? "No se pudieron agregar los documentos normativos. Inténtalo de nuevo."
            : "No se pudieron agregar los documentos. Inténtalo de nuevo.",
        ),
      );
    } finally {
      if (esLegal) {
        setAgregandoLegal(false);
      } else {
        setAgregandoDoc(false);
      }
    }
  }

  async function analizar(doc: DocEntrada): Promise<void> {
    if (analizandoId !== null) return;
    setAnalizandoId(doc.id);
    setError(null);
    setAviso(null);
    try {
      const resultado = await analizarDocumento(
        doc.id,
        modeloSel === "" ? undefined : modeloSel,
        codigoProceso.trim() || undefined,
        leerIaRemota(),
      );
      setAnalisis(resultado);
      setAnalisisNombre(doc.nombre_original);
      setAnalisisDocId(doc.id);
      await recargarTrasMutacion(listarDocumentosAnalisis, setDocumentos);
    } catch (e) {
      setError(
        aCommandError(e, "No se pudo analizar el documento. Inténtalo de nuevo."),
      );
    } finally {
      setAnalizandoId(null);
    }
  }

  async function verTexto(doc: DocEntrada, legal = false): Promise<void> {
    setTextoNombre(doc.nombre_original);
    setTextoDocId(legal ? null : doc.id);
    setTextoContenido("");
    setFiltroUshay("");
    setCargandoTexto(true);
    setError(null);
    try {
      setTextoContenido(
        await (legal
          ? verTextoDocumentoLegal(doc.id)
          : verTextoDocumento(doc.id)),
      );
    } catch (e) {
      setError(
        aCommandError(e, "No se pudo cargar el texto del documento."),
      );
    } finally {
      setCargandoTexto(false);
    }
  }

  /** Revisa el perfil de integridad del documento y muestra el certificado. */
  async function verificarIntegridadDoc(doc: DocEntrada): Promise<void> {
    setError(null);
    setP12Ruta(null);
    setP12Clave("");
    setFirma(null);
    setFirmaError(null);
    setFirmaAviso(null);
    try {
      const cert = await verificarIntegridad(doc.id);
      setCertificado({ nombre: doc.nombre_original, cert });
    } catch (e) {
      setError(
        aCommandError(e, "No se pudo verificar el perfil de integridad."),
      );
    }
  }

  /** Revisa el perfil de integridad del documento elegido en su sección. */
  async function revisarIntegridadSeleccionada(): Promise<void> {
    const doc = documentos.find((d) => d.id === integridadDocId);
    if (doc === undefined || verificandoIntegridad) return;
    setVerificandoIntegridad(true);
    setError(null);
    setP12Ruta(null);
    setP12Clave("");
    setFirma(null);
    setFirmaError(null);
    setFirmaAviso(null);
    try {
      const cert = await verificarIntegridad(doc.id);
      setCertificado({ nombre: doc.nombre_original, cert });
    } catch (e) {
      setError(
        aCommandError(e, "No se pudo revisar el perfil de integridad."),
      );
    } finally {
      setVerificandoIntegridad(false);
    }
  }

  /** Genera el Perfil de Integridad prellenado desde el código indicado. */
  async function generarPerfil(): Promise<void> {
    if (generandoPerfil) return;
    setGenerandoPerfil(true);
    setError(null);
    setAvisoPerfil(null);
    try {
      setPerfilGenerado(
        await generarPerfilIntegridad(
          codigoPerfil,
          oferentePerfil,
          rucPerfil,
          calidadPerfil,
        ),
      );
    } catch (e) {
      setError(
        aCommandError(e, "No se pudo generar el perfil de integridad."),
      );
    } finally {
      setGenerandoPerfil(false);
    }
  }

  /** Guarda el perfil generado con el nombre sugerido del proceso. */
  async function guardarPerfilGenerado(): Promise<void> {
    if (perfilGenerado === null) return;
    try {
      const limpio = (t: string) =>
        t.replace(/[\\/:*?"<>|]+/g, "-").replace(/\s+/g, " ").trim();
      const sugerido = `Perfil-Integridad - ${limpio(codigoPerfil) || "proceso"}`;
      const ruta = await elegirRutaGuardadoDocumento(sugerido);
      if (ruta === null) return;
      await guardarTextoArchivo(ruta, perfilGenerado);
      setAvisoPerfil(`Guardado en: ${ruta}`);
    } catch (e) {
      setError(aCommandError(e, "No se pudo guardar el perfil generado."));
    }
  }

  /** Contenido exacto que se firma electrónicamente: el certificado. */
  function contenidoCertificado(): string {
    if (certificado === null) return "";
    return [
      "CERTIFICADO DE INTEGRIDAD DEL OFERENTE",
      `Documento: ${certificado.nombre}`,
      certificado.cert.veredicto,
      ...certificado.cert.items.map(
        (i) => `${i.ok ? "OK" : "FALLA"} - ${i.criterio}: ${i.detalle}`,
      ),
      `Fecha de emisión: ${new Date().toISOString()}`,
    ].join("\n");
  }

  async function elegirP12(): Promise<void> {
    try {
      const ruta = await seleccionarCertificadoP12();
      if (ruta === null) return;
      setP12Ruta(ruta);
      setFirma(null);
      setFirmaError(null);
      setFirmaAviso(null);
    } catch (e) {
      setFirmaError(
        aCommandError(e, "No se pudo abrir el selector de certificado.")
          .mensaje,
      );
    }
  }

  async function firmarCertificado(): Promise<void> {
    if (p12Ruta === null || p12Clave === "" || firmando) return;
    setFirmando(true);
    setFirmaError(null);
    setFirmaAviso(null);
    try {
      setFirma(await firmarDocumentoP12(p12Ruta, p12Clave, contenidoCertificado()));
    } catch (e) {
      setFirma(null);
      setFirmaError(
        aCommandError(e, "No se pudo firmar el certificado.").mensaje,
      );
    } finally {
      setFirmando(false);
    }
  }

  /** Firma el texto del documento elegido con el .p12 cargado. */
  async function firmarDocumentoSeleccionado(): Promise<void> {
    if (firmaDocId === "" || p12Ruta === null || p12Clave === "" || firmando) {
      return;
    }
    setFirmando(true);
    setFirmaError(null);
    setFirmaAviso(null);
    try {
      const texto = await verTextoDocumento(firmaDocId);
      // La firma cubre el documento MÁS el bloque de firma con el lugar y
      // la fecha indicados (queda dentro de lo firmado).
      const contenido = `${texto}\n\nFirmado electrónicamente en ${
        lugarFirma.trim() === "" ? "[LUGAR]" : lugarFirma.trim()
      }, Ecuador, a ${new Date().toLocaleDateString("es-EC")}.`;
      setFirma(await firmarDocumentoP12(p12Ruta, p12Clave, contenido));
      setFirmaContenido(contenido);
    } catch (e) {
      setFirma(null);
      setFirmaContenido(null);
      setFirmaError(aCommandError(e, "No se pudo firmar el documento.").mensaje);
    } finally {
      setFirmando(false);
    }
  }

  /** Guarda el documento firmado como JSON en la ruta elegida. */
  async function guardarFirmaDocumento(): Promise<void> {
    if (firma === null) return;
    try {
      const doc = documentos.find((d) => d.id === firmaDocId);
      const ruta = await guardarCertificadoFirmado(
        JSON.stringify(
          {
            documento: doc?.nombre_original ?? "",
            contenido: firmaContenido,
            firma,
          },
          null,
          2,
        ),
      );
      if (ruta !== null) setFirmaAviso(`Guardado en: ${ruta}`);
    } catch (e) {
      setFirmaError(aCommandError(e, "No se pudo guardar la firma.").mensaje);
    }
  }

  async function guardarFirmado(): Promise<void> {
    if (firma === null) return;
    try {
      const ruta = await guardarCertificadoFirmado(
        JSON.stringify(
          {
            certificado: certificado?.cert ?? null,
            contenido: contenidoCertificado(),
            firma,
          },
          null,
          2,
        ),
      );
      if (ruta !== null) setFirmaAviso(`Guardado en: ${ruta}`);
    } catch (e) {
      setFirmaError(
        aCommandError(e, "No se pudo guardar el certificado firmado.")
          .mensaje,
      );
    }
  }

  /** Visualiza en una sola ventana varios USHAY consecutivos del mismo
   * expediente: concatena sus textos con un encabezado por archivo. */
  async function verGrupoUshay(inicio: number, total: number): Promise<void> {
    const grupo = documentos.slice(inicio, inicio + total);
    setTextoNombre(
      `${total} documentos USHAY (${grupo.map((d) => d.nombre_original).join(", ")})`,
    );
    setTextoContenido("");
    setFiltroUshay("");
    setTextoDocId(null);
    setCargandoTexto(true);
    setError(null);
    try {
      const textos: string[] = [];
      for (const doc of grupo) {
        const t = await verTextoDocumento(doc.id);
        textos.push(`== ${doc.nombre_original} ==\n${t}`);
      }
      setTextoContenido(textos.join("\n\n"));
    } catch (e) {
      setError(aCommandError(e, "No se pudo cargar el texto de los USHAY."));
    } finally {
      setCargandoTexto(false);
    }
  }

  /** Desempaqueta uno o varios .ushay (partes): sus documentos internos
   * pasan a la lista. */
  async function desempaquetar(ids: string[]): Promise<void> {
    if (ids.length === 0 || desempaquetandoId !== null) return;
    setDesempaquetandoId(ids[0]);
    setError(null);
    try {
      const nuevos = await desempaquetarUshay(ids);
      await recargarTrasMutacion(listarDocumentosAnalisis, setDocumentos);
      // Checklist del expediente sobre lo desempaquetado (Fase 4).
      const faltan = await faltantesChecklist(
        nuevos.map((d) => d.nombre_original),
      );
      const base =
        nuevos.length === 1
          ? "1 documento interno agregado desde el USHAY."
          : `${nuevos.length} documentos internos agregados desde el USHAY.`;
      setAviso({
        tipo: "exito",
        mensaje:
          faltan.length > 0
            ? `${base} No constan: ${faltan.join(", ")}.`
            : `${base} Consta el expediente completo.`,
      });
    } catch (e) {
      setError(
        aCommandError(
          e,
          "No se pudo desempaquetar el USHAY. Inténtalo de nuevo.",
        ),
      );
    } finally {
      setDesempaquetandoId(null);
    }
  }

  /** Agrega un .ushay al cotejo extrayendo sus documentos internos. */
  async function desempaquetarCotejo(ruta: string): Promise<void> {
    setDesempaquetandoCotejo(ruta);
    setErrorCotejo(null);
    try {
      const internos = await desempaquetarUshayRutas(ruta);
      setCotejoDocs((prev) => {
        const vistas = new Set(prev.map((d) => d.ruta));
        const nuevos = internos
          .filter((d) => !vistas.has(d.ruta))
          .map((d) => ({
            ruta: d.ruta,
            nombre: d.nombre,
            tipo: sugerirTipoDocumento(d.nombre),
          }));
        return [...prev, ...nuevos];
      });
      setResultadoCotejo(null);
    } catch (e) {
      setErrorCotejo(
        aCommandError(e, "No se pudo desempaquetar el USHAY para el cotejo."),
      );
    } finally {
      setDesempaquetandoCotejo(null);
    }
  }

  async function agregarCotejo(): Promise<void> {
    if (agregandoCotejo) return;
    let rutas: string[];
    try {
      rutas = await seleccionarDocumentosRevision();
    } catch (e) {
      setErrorCotejo(
        aCommandError(e, "No se pudo abrir el selector de archivos."),
      );
      return;
    }
    if (rutas.length === 0) return; // Cancelado en el selector: silencio.
    setAgregandoCotejo(true);
    setErrorCotejo(null);
    try {
      const vistas = new Set(cotejoDocs.map((d) => d.ruta));
      const nuevos = rutas
        .filter((ruta) => !vistas.has(ruta))
        .map((ruta) => {
          const nombre = nombreDeRuta(ruta);
          return { ruta, nombre, tipo: sugerirTipoDocumento(nombre) };
        });
      setCotejoDocs((prev) => [...prev, ...nuevos]);
      setResultadoCotejo(null);
      // Un .ushay trae el expediente completo: se desempaqueta al ingresarlo
      // para que sus documentos internos estén disponibles en el cotejo.
      for (const doc of nuevos) {
        if (doc.nombre.toLowerCase().endsWith(".ushay")) {
          await desempaquetarCotejo(doc.ruta);
        }
      }
    } finally {
      setAgregandoCotejo(false);
    }
  }

  function cambiarTipoCotejo(ruta: string, tipo: TipoDocumento): void {
    setCotejoDocs((prev) =>
      prev.map((d) => (d.ruta === ruta ? { ...d, tipo } : d)),
    );
    setResultadoCotejo(null);
  }

  function quitarCotejo(ruta: string): void {
    setCotejoDocs((prev) => prev.filter((d) => d.ruta !== ruta));
    setResultadoCotejo(null);
  }

  async function cotejar(): Promise<void> {
    if (cotejando || !cotejoHabilitado) return;
    setCotejando(true);
    setErrorCotejo(null);
    try {
      const resultado = await cotejarDocumentos(
        cotejoDocs.map((d) => ({ ruta: d.ruta, tipo: d.tipo })),
        modeloSel === "" ? undefined : modeloSel,
        leerIaRemota(),
      );
      setResultadoCotejo(resultado);
    } catch (e) {
      setErrorCotejo(
        aCommandError(e, "No se pudo cotejar los documentos. Inténtalo de nuevo."),
      );
    } finally {
      setCotejando(false);
    }
  }

  async function eliminarDoc(doc: DocEntrada): Promise<void> {
    setError(null);
    setAviso(null);
    try {
      await eliminarDocumentoAnalisis(doc.id);
      setConfirmandoId(null);
      if (analisisDocId === doc.id) {
        setAnalisis(null);
        setAnalisisNombre("");
        setAnalisisDocId(null);
      }
      await recargarTrasMutacion(listarDocumentosAnalisis, setDocumentos);
    } catch (e) {
      setError(
        aCommandError(e, "No se pudo eliminar el documento. Inténtalo de nuevo."),
      );
    }
  }

  async function eliminarLegal(doc: DocEntrada): Promise<void> {
    setError(null);
    setAviso(null);
    try {
      await eliminarDocumentoLegal(doc.id);
      setConfirmandoLegalId(null);
      await recargarTrasMutacion(listarDocumentosLegales, setLegales);
    } catch (e) {
      setError(
        aCommandError(
          e,
          "No se pudo eliminar el documento normativo. Inténtalo de nuevo.",
        ),
      );
    }
  }

  const modeloMostrado =
    infoIA !== null && infoIA.modelos.includes(modeloSel)
      ? modeloSel
      : modeloPorDefecto(infoIA?.modelos ?? []);
  const iaRemotaActual = leerIaRemota();

  const hayPliegoCotejo = cotejoDocs.some((d) => d.tipo === "Pliego");
  const hayReferenciaCotejo = cotejoDocs.some((d) =>
    TIPOS_REFERENCIA_COTEJO.includes(d.tipo),
  );
  const hayUshayCotejo = cotejoDocs.some((d) =>
    d.nombre.toLowerCase().endsWith(".ushay"),
  );
  const cotejoHabilitado =
    cotejoDocs.length >= 2 && hayPliegoCotejo && hayReferenciaCotejo;
  const motivoCotejo =
    cotejoDocs.length === 0
      ? "Agrega al menos el pliego y un documento de referencia para cotejarlos."
      : !hayPliegoCotejo
        ? "Falta marcar al menos un documento como Pliego."
        : !hayReferenciaCotejo
          ? hayUshayCotejo
            ? "El USHAY contiene el expediente: usa «Desempaquetar» para agregar sus documentos internos y ver qué falta."
            : "Falta al menos un documento de referencia (Informe de Necesidad, Estudio de Mercado, Especificaciones Técnicas o Términos de Referencia)."
          : null;

  // Contenido de un .ushay: el texto extraído trae una sección por entrada
  // interna (`== nombre ==`), así que se puede revisar todo por partes.
  // Grupos de USHAY consecutivos (un expediente suele venir en 3-10
  // archivos seguidos): se visualizan juntos en una sola ventana.
  const gruposUshay = new Map<number, { inicio: number; total: number }>();
  {
    let inicio = 0;
    const esUshay = (i: number) =>
      documentos[i]?.nombre_original.toLowerCase().endsWith(".ushay") ?? false;
    while (inicio < documentos.length) {
      if (!esUshay(inicio)) {
        inicio += 1;
        continue;
      }
      let fin = inicio;
      while (fin + 1 < documentos.length && esUshay(fin + 1)) fin += 1;
      const total = fin - inicio + 1;
      for (let i = inicio; i <= fin; i++) {
        gruposUshay.set(i, { inicio, total });
      }
      inicio = fin + 1;
    }
  }

  const seccionesTexto = seccionesUshay(textoContenido);
  const esUshay =
    textoContenido !== "" && esUshayConSecciones(seccionesTexto);
  const filtroUshayNorm = filtroUshay.trim().toLowerCase();
  const seccionesVisibles =
    filtroUshayNorm === ""
      ? seccionesTexto
      : seccionesTexto.filter(
          (s) =>
            s.nombre.toLowerCase().includes(filtroUshayNorm) ||
            s.contenido.toLowerCase().includes(filtroUshayNorm),
        );

  return (
    <section className="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <div className="px-6 pt-5">
        <h2 className="text-xl font-semibold text-slate-900">Documentos</h2>
        <p className="mt-1 text-sm text-slate-600">
          Revisa documentos del proceso localmente con IA (Qwen en tu PC vía
          Ollama) y coteja el pliego contra el Informe de Necesidad, el
          Estudio de Mercado, las Especificaciones Técnicas y los Términos
          de Referencia. Nada sale de tu equipo.
        </p>
      </div>

      <div className="flex flex-col gap-3 px-6 pt-4">
        {error !== null ? (
          <StateBanner
            tipo="error"
            mensaje={error.mensaje}
            accionLabel="Reintentar"
            onAccion={() => void cargarDocumentos()}
            accionDeshabilitada={cargando}
          />
        ) : null}
        {aviso !== null ? (
          <StateBanner tipo={aviso.tipo} mensaje={aviso.mensaje} />
        ) : null}
        {cargando ? (
          <p role="status" className="text-sm text-slate-600">
            Cargando…
          </p>
        ) : null}
      </div>

      {/* Estado de la IA local */}
      <div className="px-6 pt-4">
        <div className="rounded-lg border border-slate-200 bg-slate-50 p-4">
          <h3 className="text-base font-semibold text-slate-900">
            IA local (Ollama)
          </h3>
          {cargandoIA ? (
            <p role="status" className="mt-2 text-sm text-slate-600">
              Detectando IA local…
            </p>
          ) : infoIA !== null && infoIA.disponible ? (
            <div className="mt-2 flex flex-col gap-3">
              <StateBanner
                tipo="exito"
                mensaje={`Modelo local detectado: ${modeloMostrado}. ${infoIA.detalle}.`}
              />
              {infoIA.modelos.length > 0 ? (
                <div className="flex flex-wrap items-end gap-2">
                  <div>
                    <label
                      htmlFor="modelo-ia"
                      className="block text-xs font-medium text-slate-600"
                    >
                      Modelo para el análisis
                    </label>
                    <select
                      id="modelo-ia"
                      value={modeloMostrado}
                      onChange={(e) => setModeloSel(e.currentTarget.value)}
                      className="mt-1 rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900"
                    >
                      {infoIA.modelos.map((m) => (
                        <option key={m} value={m}>
                          {m}
                        </option>
                      ))}
                    </select>
                  </div>
                  <button
                    type="button"
                    disabled={cargandoIA}
                    onClick={() => void cargarIA()}
                    className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
                  >
                    Volver a detectar
                  </button>
                </div>
              ) : null}
            </div>
          ) : infoIA !== null ? (
            <div className="mt-2">
              <StateBanner
                tipo="aviso"
                mensaje="No se detectó Ollama en esta PC (127.0.0.1:11434). Instala Ollama (ollama.com) y descarga un modelo Qwen, p. ej. `ollama pull qwen3:4b`. Mientras tanto puedes ver y extraer el texto de tus documentos."
                accionLabel="Volver a detectar"
                onAccion={() => void cargarIA()}
                accionDeshabilitada={cargandoIA}
              />
            </div>
          ) : (
            <div className="mt-2">
              <button
                type="button"
                disabled={cargandoIA}
                onClick={() => void cargarIA()}
                className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
              >
                Detectar IA local
              </button>
            </div>
          )}

          <div className="mt-4 border-t border-slate-200 pt-3">
            <label
              htmlFor="codigo-proceso-analisis"
              className="block text-xs font-medium text-slate-600"
            >
              Código del proceso (opcional)
            </label>
            <input
              id="codigo-proceso-analisis"
              type="text"
              placeholder="Ej.: SIE-GADCM-2025-005-21126"
              value={codigoProceso}
              disabled={analizandoId !== null}
              onChange={(e) => setCodigoProceso(e.currentTarget.value)}
              className="mt-1 w-full max-w-md rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 disabled:cursor-not-allowed disabled:bg-slate-100"
            />
            <p className="mt-1 text-xs text-slate-500">
              Si lo indicas, el análisis contrastará el documento con la
              entidad, montos e ítems oficiales de ese proceso.
            </p>
            {iaRemotaActual !== null ? (
              <p className="mt-1 text-xs text-slate-500">
                Se usará tu API remota ({iaRemotaActual.modelo}); el campo
                de modelo local se ignora.
              </p>
            ) : iaRemotaPresenteIncompleta() ? (
              <p className="mt-1 text-xs text-slate-500">
                Configuración de API incompleta: revisa URL, clave y modelo
                en Ajustes.
              </p>
            ) : null}
          </div>
        </div>
      </div>

      {/* Mis documentos */}
      <div className="px-6 pt-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h3 className="text-base font-semibold text-slate-900">
            Mis documentos
          </h3>
          <button
            type="button"
            disabled={agregandoDoc || cargando}
            onClick={() => void agregar(false)}
            className={`${CLASE_BOTON_PRIMARIO} ${FOCO}`}
          >
            {agregandoDoc ? "Agregando…" : "Agregar documentos"}
          </button>
        </div>

        {analizandoId !== null ? (
          <p role="status" className="mt-2 text-sm text-slate-600">
            Analizando con la IA local… puede tardar unos minutos en
            documentos largos.
          </p>
        ) : null}

        {cargando ? null : documentos.length === 0 ? (
          <div className="mt-3">
            <StateBanner
              tipo="info"
              mensaje="Todavía no hay documentos. Agrega el pliego o los TDR (PDF, DOCX, XLSX o TXT) descargados del proceso para extraer su texto y analizarlo."
            />
          </div>
        ) : (
          <ul className="mt-3 divide-y divide-slate-100 overflow-hidden rounded-lg border border-slate-200">
            {documentos.map((doc, indice) => (
              <li
                key={doc.id}
                className="flex flex-wrap items-center gap-3 px-4 py-3"
              >
                <div className="min-w-0 flex-1">
                  <span
                    title={doc.nombre_original}
                    className="block truncate text-sm font-medium text-slate-800"
                  >
                    {doc.nombre_original}
                  </span>
                  <span className="mt-0.5 block text-xs text-slate-500">
                    {formatearTamano(doc.tamano)} ·{" "}
                    {formatearFechaHora(doc.agregado_en)}
                    {doc.texto_chars > 0 ? (
                      <> · {doc.texto_chars} caracteres de texto</>
                    ) : (
                      <>
                        {" "}
                        ·{" "}
                        <span className="font-medium text-amber-700">
                          Sin texto extraíble
                        </span>
                      </>
                    )}
                    {doc.tiene_analisis ? (
                      <>
                        {" "}
                        ·{" "}
                        <span className="rounded bg-emerald-100 px-1.5 py-0.5 font-medium text-emerald-900">
                          Con análisis
                        </span>
                      </>
                    ) : null}
                  </span>
                </div>
                <button
                  type="button"
                  disabled={analizandoId === doc.id || cargando}
                  onClick={() => void analizar(doc)}
                  className={`${CLASE_BOTON_PRIMARIO} ${FOCO}`}
                >
                  {analizandoId === doc.id ? "Analizando…" : "Analizar con IA"}
                </button>
                {(() => {
                  const grupo = gruposUshay.get(indice);
                  if (grupo === undefined) {
                    return (
                      <button
                        type="button"
                        disabled={cargandoTexto}
                        onClick={() => void verTexto(doc)}
                        className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
                      >
                        Ver texto
                      </button>
                    );
                  }
                  // Solo el primero del grupo ofrece la visualización única.
                  if (indice !== grupo.inicio) return null;
                  const idsGrupo = documentos
                    .slice(grupo.inicio, grupo.inicio + grupo.total)
                    .map((d) => d.id);
                  return (
                    <>
                      <button
                        type="button"
                        disabled={cargandoTexto}
                        onClick={() =>
                          grupo.total > 1
                            ? void verGrupoUshay(grupo.inicio, grupo.total)
                            : void verTexto(doc)
                        }
                        className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
                      >
                        {grupo.total > 1
                          ? `Ver contenido (${grupo.total} USHAY)`
                          : "Ver contenido"}
                      </button>
                      {grupo.total > 1 ? (
                        <button
                          type="button"
                          disabled={desempaquetandoId !== null}
                          onClick={() => void desempaquetar(idsGrupo)}
                          className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
                        >
                          Desempaquetar ({grupo.total})
                        </button>
                      ) : null}
                    </>
                  );
                })()}
                {doc.nombre_original.toLowerCase().endsWith(".ushay") ? (
                  <button
                    type="button"
                    disabled={desempaquetandoId === doc.id}
                    onClick={() => void desempaquetar([doc.id])}
                    className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
                  >
                    {desempaquetandoId === doc.id
                      ? "Desempaquetando…"
                      : "Desempaquetar"}
                  </button>
                ) : null}
                {/* Solo para documentos que parecen Perfil de Integridad. */}
                {/integridad|lico-?2026-?001|perfil/i.test(
                  doc.nombre_original,
                ) ? (
                  <button
                    type="button"
                    onClick={() => void verificarIntegridadDoc(doc)}
                    className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
                  >
                    Integridad
                  </button>
                ) : null}
                {confirmandoId === doc.id ? (
                  <>
                    <span className="text-xs text-slate-600">
                      ¿Eliminar el documento?
                    </span>
                    <button
                      type="button"
                      onClick={() => void eliminarDoc(doc)}
                      className={`text-xs font-semibold text-red-700 hover:underline ${FOCO}`}
                    >
                      Sí
                    </button>
                    <button
                      type="button"
                      onClick={() => setConfirmandoId(null)}
                      className={`text-xs font-medium text-slate-600 hover:underline ${FOCO}`}
                    >
                      No
                    </button>
                  </>
                ) : (
                  <button
                    type="button"
                    onClick={() => setConfirmandoId(doc.id)}
                    className={`text-xs font-medium text-red-700 hover:underline ${FOCO}`}
                  >
                    Eliminar
                  </button>
                )}
              </li>
            ))}
          </ul>
        )}
      </div>

      {/* Perfil de Integridad: apartado propio con el mínimo oficial. */}
      <div className="px-6 pt-5">
        <div className="rounded-lg border border-slate-200 bg-slate-50 p-4">
          <h3 className="text-base font-semibold text-slate-900">
            Perfil de Integridad
          </h3>
          <p className="mt-1 text-sm text-slate-600">
            Revisa los datos mínimos del perfil del oferente (Res. SERCOP
            R.E-SERCOP-2026-0008, modelo LICO-2026-001) y firma el certificado
            con tu certificado .p12.
          </p>
          <div className="mt-3 flex flex-wrap items-center gap-2">
            <select
              aria-label="Documento para revisar integridad"
              value={integridadDocId}
              onChange={(e) => setIntegridadDocId(e.currentTarget.value)}
              className="min-w-64 flex-1 rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900"
            >
              <option value="">Elige un documento cargado…</option>
              {documentos.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.nombre_original}
                </option>
              ))}
            </select>
            <button
              type="button"
              disabled={integridadDocId === "" || verificandoIntegridad}
              onClick={() => void revisarIntegridadSeleccionada()}
              className={CLASE_BOTON_PRIMARIO}
            >
              {verificandoIntegridad ? "Revisando…" : "Revisar perfil"}
            </button>
          </div>

          <div className="mt-4 border-t border-slate-200 pt-3">
            <h4 className="text-sm font-semibold text-slate-900">
              Generar el perfil desde un código
            </h4>
            <p className="mt-1 text-xs text-slate-500">
              Busca el proceso en el SERCOP y prellena el modelo
              LICO-2026-001 con entidad, objeto y código.
            </p>
            <div className="mt-2 grid grid-cols-1 gap-2 sm:grid-cols-2">
              <label className="text-xs font-medium text-slate-600">
                Código del proceso o NIC
                <input
                  value={codigoPerfil}
                  onChange={(e) => setCodigoPerfil(e.currentTarget.value)}
                  placeholder="Ej.: SIE-GADMQ-2026-… o NIC-…"
                  className="mt-1 w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900"
                />
              </label>
              <label className="text-xs font-medium text-slate-600">
                Oferente
                <input
                  value={oferentePerfil}
                  onChange={(e) => setOferentePerfil(e.currentTarget.value)}
                  placeholder="Nombre o razón social"
                  className="mt-1 w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900"
                />
              </label>
              <label className="text-xs font-medium text-slate-600">
                RUC
                <input
                  value={rucPerfil}
                  onChange={(e) => setRucPerfil(e.currentTarget.value)}
                  placeholder="1760002190001"
                  className="mt-1 w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900"
                />
              </label>
              <label className="text-xs font-medium text-slate-600">
                Calidad del suscriptor
                <select
                  value={calidadPerfil}
                  onChange={(e) => setCalidadPerfil(e.currentTarget.value)}
                  className="mt-1 w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900"
                >
                  <option value="por mis propios derechos">
                    Persona natural (por mis propios derechos)
                  </option>
                  <option value="en calidad de representante legal o apoderado">
                    Representante legal / apoderado
                  </option>
                  <option value="en calidad de procurador común">
                    Procurador común (consorcio)
                  </option>
                </select>
              </label>
            </div>
            <button
              type="button"
              disabled={generandoPerfil}
              onClick={() => void generarPerfil()}
              className={`${CLASE_BOTON_SECUNDARIO} mt-2`}
            >
              {generandoPerfil ? "Generando…" : "Generar perfil"}
            </button>
            {perfilGenerado !== null ? (
              <div className="mt-2">
                <pre className="max-h-[40vh] overflow-auto rounded-md border border-slate-200 bg-white p-3 text-xs whitespace-pre-wrap text-slate-800">
                  {perfilGenerado}
                </pre>
                <button
                  type="button"
                  onClick={() => void guardarPerfilGenerado()}
                  className={`${CLASE_BOTON_SECUNDARIO} mt-2`}
                >
                  Guardar perfil…
                </button>
                {avisoPerfil !== null ? (
                  <p className="mt-1 text-xs text-emerald-800">{avisoPerfil}</p>
                ) : null}
              </div>
            ) : null}
          </div>
        </div>
      </div>

      {/* Firma electrónica de documentos */}
      <div className="px-6 pt-5">
        <div className="rounded-lg border border-slate-200 bg-slate-50 p-4">
          <h3 className="text-base font-semibold text-slate-900">
            Firma electrónica de documentos
          </h3>
          <p className="mt-1 text-sm text-slate-600">
            Firma el texto de un documento cargado con tu certificado .p12
            (la clave no se guarda).
          </p>
          <div className="mt-3 flex flex-wrap items-center gap-2">
            <select
              aria-label="Documento a firmar"
              value={firmaDocId}
              onChange={(e) => setFirmaDocId(e.currentTarget.value)}
              className="min-w-64 flex-1 rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900"
            >
              <option value="">Elige un documento cargado…</option>
              {documentos.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.nombre_original}
                </option>
              ))}
            </select>
            <button
              type="button"
              onClick={() => void elegirP12()}
              className={CLASE_BOTON_SECUNDARIO}
            >
              Elegir certificado…
            </button>
            {p12Ruta !== null ? (
              <span
                title={p12Ruta}
                className="min-w-0 truncate text-xs text-slate-600"
              >
                {p12Ruta.split(/[\\/]/).pop()}
              </span>
            ) : null}
          </div>
          <input
            type="text"
            value={lugarFirma}
            onChange={(e) => setLugarFirma(e.currentTarget.value)}
            placeholder="Lugar de la firma (ej.: Quito)"
            className="mt-2 w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 sm:max-w-md"
          />
          <input
            type="password"
            value={p12Clave}
            onChange={(e) => setP12Clave(e.currentTarget.value)}
            placeholder="Contraseña del certificado"
            className="mt-2 w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 sm:max-w-md"
          />
          <button
            type="button"
            disabled={
              firmaDocId === "" ||
              p12Ruta === null ||
              p12Clave === "" ||
              firmando
            }
            onClick={() => void firmarDocumentoSeleccionado()}
            className={`${CLASE_BOTON_PRIMARIO} mt-2`}
          >
            {firmando ? "Firmando…" : "Firmar documento"}
          </button>
          {firmaError !== null ? (
            <div className="mt-2">
              <StateBanner tipo="error" mensaje={firmaError} />
            </div>
          ) : null}
          {firma !== null ? (
            <div className="mt-2 rounded-md border border-emerald-200 bg-emerald-50 p-2 text-xs text-emerald-950">
              <p className="font-semibold">Firmado correctamente</p>
              <p>Firmante: {firma.firmante}</p>
              <p>
                Válido: {firma.valido_desde} - {firma.valido_hasta}{" "}
                {firma.vigente ? "(vigente)" : "(⚠ vencido)"}
              </p>
              <p className="break-all">Huella: {firma.huella_sha256}</p>
              {firmaContenido !== null ? (
                <pre className="mt-2 max-h-[30vh] overflow-auto rounded bg-white p-2 text-xs whitespace-pre-wrap text-slate-800">
                  {firmaContenido}
                </pre>
              ) : null}
              <button
                type="button"
                onClick={() => void guardarFirmaDocumento()}
                className={`${CLASE_BOTON_SECUNDARIO} mt-2`}
              >
                Guardar firma…
              </button>
              {firmaAviso !== null ? <p className="mt-1">{firmaAviso}</p> : null}
            </div>
          ) : null}
        </div>
      </div>

      {/* Resultado del análisis */}
      {analisis !== null ? (
        <div className="px-6 pt-5">
          <div className="rounded-lg border border-emerald-200 bg-white p-4 shadow-sm">
            <h3 className="text-base font-semibold text-slate-900">
              Análisis: {analisisNombre}
            </h3>
            <AnalisisPanel analisis={analisis} />
          </div>
        </div>
      ) : null}

      {/* Cotejo multi-documento */}
      <div className="px-6 pt-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h3 className="text-base font-semibold text-slate-900">
            Cotejar documentos
          </h3>
          <button
            type="button"
            disabled={agregandoCotejo || cargando}
            onClick={() => void agregarCotejo()}
            className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
          >
            {agregandoCotejo ? "Agregando…" : "Agregar documentos"}
          </button>
        </div>
        <p className="mt-1 text-sm text-slate-600">
          Elige el pliego y los documentos de referencia desde tu disco para
          contrastarlos (presupuesto, plazos, objeto, especificaciones y
          requisitos). Los archivos no se copian ni se modifican.
        </p>

        {errorCotejo !== null ? (
          <div className="mt-3">
            <StateBanner tipo="error" mensaje={errorCotejo.mensaje} />
          </div>
        ) : null}

        {cotejoDocs.length > 0 ? (
          <ul className="mt-3 divide-y divide-slate-100 overflow-hidden rounded-lg border border-slate-200">
            {cotejoDocs.map((doc) => (
              <li
                key={doc.ruta}
                className="flex flex-wrap items-center gap-3 px-4 py-3"
              >
                <span
                  title={doc.nombre}
                  className="min-w-0 flex-1 truncate text-sm font-medium text-slate-800"
                >
                  {doc.nombre}
                </span>
                <label className="sr-only" htmlFor={`tipo-cotejo-${doc.ruta}`}>
                  Tipo de {doc.nombre}
                </label>
                <select
                  id={`tipo-cotejo-${doc.ruta}`}
                  value={doc.tipo}
                  disabled={cotejando}
                  onChange={(e) =>
                    cambiarTipoCotejo(
                      doc.ruta,
                      e.currentTarget.value as TipoDocumento,
                    )
                  }
                  className="rounded-md border border-slate-300 px-2 py-1.5 text-sm text-slate-900 disabled:cursor-not-allowed disabled:bg-slate-100"
                >
                  {TIPOS_COTEJO.map((t) => (
                    <option key={t} value={t}>
                      {t}
                    </option>
                  ))}
                </select>
                {doc.nombre.toLowerCase().endsWith(".ushay") ? (
                  <button
                    type="button"
                    disabled={cotejando || desempaquetandoCotejo !== null}
                    onClick={() => void desempaquetarCotejo(doc.ruta)}
                    className={`text-xs font-medium text-emerald-800 hover:underline disabled:cursor-not-allowed disabled:opacity-50 ${FOCO}`}
                  >
                    {desempaquetandoCotejo === doc.ruta
                      ? "Desempaquetando…"
                      : "Desempaquetar"}
                  </button>
                ) : null}
                <button
                  type="button"
                  disabled={cotejando || desempaquetandoCotejo !== null}
                  aria-label={`Quitar ${doc.nombre} de la lista`}
                  onClick={() => quitarCotejo(doc.ruta)}
                  className={`text-xs font-medium text-red-700 hover:underline disabled:cursor-not-allowed disabled:opacity-50 ${FOCO}`}
                >
                  Quitar
                </button>
              </li>
            ))}
          </ul>
        ) : null}

        <div className="mt-3 flex flex-wrap items-center gap-3">
          <button
            type="button"
            disabled={!cotejoHabilitado || cotejando}
            onClick={() => void cotejar()}
            className={`${CLASE_BOTON_PRIMARIO} ${FOCO}`}
          >
            {cotejando ? "Cotejando…" : "Cotejar documentos"}
          </button>
          {motivoCotejo !== null ? (
            <span className="text-xs text-slate-500">{motivoCotejo}</span>
          ) : null}
        </div>

        {cotejando ? (
          <p role="status" className="mt-2 text-sm text-slate-600">
            Cotejando documentos… puede tardar unos minutos en documentos
            largos.
          </p>
        ) : null}

        {resultadoCotejo !== null ? (
          <div className="mt-4 rounded-lg border border-emerald-200 bg-white p-4 shadow-sm">
            <h3 className="text-base font-semibold text-slate-900">
              Cotejo de documentos
            </h3>
            <AnalisisPanel analisis={resultadoCotejo} />
          </div>
        ) : null}
      </div>

      {/* Base legal opcional */}
      <div className="px-6 py-5">
        <div className="rounded-lg border border-slate-200 bg-slate-50 p-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h3 className="text-base font-semibold text-slate-900">
              Base legal (opcional)
            </h3>
            <button
              type="button"
              disabled={agregandoLegal || cargando}
              onClick={() => void agregar(true)}
              className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
            >
              {agregandoLegal ? "Agregando…" : "Agregar documentos normativos"}
            </button>
          </div>
          <p className="mt-1 text-sm text-slate-600">
            Documentos normativos para citar en el análisis (ley, reglamento,
            pronunciamientos SERCOP en PDF/DOCX/XLSX/TXT).
          </p>

          {cargando ? null : legales.length === 0 ? (
            <p className="mt-3 text-sm text-slate-500">
              Sin base legal cargada: el análisis funcionará sin citas
              legales. Agrega aquí la normativa que quieras citar.
            </p>
          ) : (
            <>
              <p className="mt-3 text-xs text-slate-500">
                {legales.length}{" "}
                {legales.length === 1
                  ? "documento normativo cargado"
                  : "documentos normativos cargados"}
                .
              </p>
              <ul className="mt-2 divide-y divide-slate-200 overflow-hidden rounded-lg border border-slate-200 bg-white">
                {legales.map((doc) => (
                  <li
                    key={doc.id}
                    className="flex flex-wrap items-center gap-3 px-4 py-2.5"
                  >
                    <span
                      title={doc.nombre_original}
                      className="min-w-0 flex-1 truncate text-sm text-slate-800"
                    >
                      {doc.nombre_original}
                    </span>
                    <span className="text-xs whitespace-nowrap text-slate-500">
                      {formatearTamano(doc.tamano)}
                    </span>
                    <button
                      type="button"
                      disabled={cargandoTexto}
                      onClick={() => void verTexto(doc, true)}
                      className={`text-xs font-medium text-emerald-800 hover:underline ${FOCO}`}
                    >
                      Ver texto
                    </button>
                    {confirmandoLegalId === doc.id ? (
                      <>
                        <span className="text-xs text-slate-600">
                          ¿Eliminar?
                        </span>
                        <button
                          type="button"
                          onClick={() => void eliminarLegal(doc)}
                          className={`text-xs font-semibold text-red-700 hover:underline ${FOCO}`}
                        >
                          Sí
                        </button>
                        <button
                          type="button"
                          onClick={() => setConfirmandoLegalId(null)}
                          className={`text-xs font-medium text-slate-600 hover:underline ${FOCO}`}
                        >
                          No
                        </button>
                      </>
                    ) : (
                      <button
                        type="button"
                        onClick={() => setConfirmandoLegalId(doc.id)}
                        className={`text-xs font-medium text-red-700 hover:underline ${FOCO}`}
                      >
                        Eliminar
                      </button>
                    )}
                  </li>
                ))}
              </ul>
            </>
          )}

          <p className="mt-3 text-xs text-slate-500">
            Los respaldos ZIP de la app no incluyen estos documentos ni tus
            análisis; están solo en esta PC.
          </p>
        </div>
      </div>

      {/* Modal: texto extraído */}
      {textoNombre !== null ? (
        <div
          role="dialog"
          aria-modal="true"
          aria-label={`Texto de ${textoNombre}`}
          className="modal-seguro fixed inset-0 z-50 flex items-end justify-center bg-slate-950/50 sm:items-center sm:p-4"
        >
          <div className="flex h-full w-full flex-col bg-white p-4 shadow-xl sm:h-auto sm:max-h-[90vh] sm:max-w-3xl sm:rounded-xl sm:p-5">
            <div className="flex items-center justify-between gap-3">
              <h3 className="min-w-0 truncate text-lg font-semibold text-slate-900">
                {textoNombre}
              </h3>
              <div className="flex shrink-0 gap-2">
                {textoDocId !== null &&
                textoNombre.toLowerCase().endsWith(".ushay") ? (
                  <button
                    type="button"
                    disabled={desempaquetandoId === textoDocId}
                    onClick={() => void desempaquetar([textoDocId])}
                    className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
                  >
                    {desempaquetandoId === textoDocId
                      ? "Desempaquetando…"
                      : "Desempaquetar"}
                  </button>
                ) : null}
                <button
                  type="button"
                  onClick={() => setTextoNombre(null)}
                  className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
                >
                  Cerrar
                </button>
              </div>
            </div>
            {cargandoTexto ? (
              <p role="status" className="mt-3 text-sm text-slate-600">
                Cargando texto…
              </p>
            ) : textoContenido === "" ? (
              <p className="mt-3 text-sm text-slate-600">(sin texto)</p>
            ) : esUshay ? (
              <div className="mt-3 flex min-h-0 flex-1 flex-col gap-2">
                <p className="text-sm text-slate-600">
                  El documento contiene {seccionesTexto.length}{" "}
                  {seccionesTexto.length === 1 ? "sección" : "secciones"}{" "}
                  internas (expediente USHAY). Abre cada una para revisarla.
                </p>
                <input
                  type="search"
                  placeholder="Filtrar por nombre o contenido…"
                  value={filtroUshay}
                  onChange={(e) => setFiltroUshay(e.currentTarget.value)}
                  className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900"
                />
                <div className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto">
                  {seccionesVisibles.length === 0 ? (
                    <p className="text-sm text-slate-600">
                      Ninguna sección coincide con el filtro.
                    </p>
                  ) : (
                    seccionesVisibles.map((s, i) => (
                      <details
                        key={`${i}-${s.nombre}`}
                        open={i === 0}
                        className="shrink-0 rounded-md border border-slate-200"
                      >
                        <summary className="cursor-pointer px-3 py-2 text-sm font-medium text-slate-800">
                          {s.nombre}
                          <span className="ml-2 text-xs font-normal text-slate-500">
                            · {s.contenido.length} caracteres
                          </span>
                        </summary>
                        <pre className="max-h-[45vh] overflow-auto border-t border-slate-200 bg-slate-50 p-3 text-xs leading-relaxed whitespace-pre-wrap text-slate-800">
                          {s.contenido === "" ? "(vacío)" : s.contenido}
                        </pre>
                      </details>
                    ))
                  )}
                </div>
              </div>
            ) : (
              <pre className="mt-3 min-h-0 flex-1 overflow-auto rounded-md bg-slate-50 p-3 text-xs leading-relaxed whitespace-pre-wrap text-slate-800">
                {textoContenido}
              </pre>
            )}
          </div>
        </div>
      ) : null}
      {/* Modal: certificado de integridad */}
      {certificado !== null ? (
        <div
          role="dialog"
          aria-modal="true"
          aria-label={`Certificado de integridad de ${certificado.nombre}`}
          className="modal-seguro fixed inset-0 z-50 flex items-end justify-center bg-slate-950/50 sm:items-center sm:p-4"
        >
          <div className="flex h-full w-full flex-col bg-white p-4 shadow-xl sm:h-auto sm:max-h-[90vh] sm:max-w-2xl sm:rounded-xl sm:p-5">
            <div className="flex items-center justify-between gap-3">
              <h3 className="min-w-0 truncate text-lg font-semibold text-slate-900">
                Certificado de integridad
              </h3>
              <button
                type="button"
                onClick={() => setCertificado(null)}
                className={`${CLASE_BOTON_SECUNDARIO} ${FOCO}`}
              >
                Cerrar
              </button>
            </div>
            <p className="mt-1 truncate text-xs text-slate-500">
              {certificado.nombre}
            </p>
            <div
              className={`mt-3 rounded-md border px-3 py-2 text-sm font-medium ${
                certificado.cert.aprobado
                  ? "border-emerald-200 bg-emerald-50 text-emerald-950"
                  : "border-red-200 bg-red-50 text-red-900"
              }`}
            >
              {certificado.cert.veredicto}
            </div>
            <ul className="mt-3 min-h-0 flex-1 divide-y divide-slate-100 overflow-auto rounded-md border border-slate-200">
              {certificado.cert.items.map((it, i) => (
                <li
                  key={`${i}-${it.criterio}`}
                  className="flex gap-2 px-3 py-2 text-sm"
                >
                  <span
                    aria-hidden="true"
                    className={it.ok ? "text-emerald-700" : "text-red-700"}
                  >
                    {it.ok ? "✓" : "✗"}
                  </span>
                  <span className="min-w-0">
                    <span className="font-medium text-slate-900">
                      {it.criterio}
                    </span>
                    <span className="block text-xs text-slate-600">
                      {it.detalle}
                    </span>
                  </span>
                </li>
              ))}
            </ul>
            <div className="mt-3 rounded-md border border-slate-200 p-3">
              <h4 className="text-sm font-semibold text-slate-900">
                Firmar con certificado (.p12)
              </h4>
              <p className="mt-1 text-xs text-slate-500">
                El certificado y la contraseña se usan solo en esta PC; no se
                guardan.
              </p>
              <div className="mt-2 flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  onClick={() => void elegirP12()}
                  className={CLASE_BOTON_SECUNDARIO}
                >
                  Elegir certificado…
                </button>
                {p12Ruta !== null ? (
                  <span
                    title={p12Ruta}
                    className="min-w-0 truncate text-xs text-slate-600"
                  >
                    {p12Ruta.split(/[\\/]/).pop()}
                  </span>
                ) : null}
              </div>
              <input
                type="password"
                value={p12Clave}
                onChange={(e) => setP12Clave(e.currentTarget.value)}
                placeholder="Contraseña del certificado"
                className="mt-2 w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900"
              />
              <button
                type="button"
                disabled={p12Ruta === null || p12Clave === "" || firmando}
                onClick={() => void firmarCertificado()}
                className={`${CLASE_BOTON_PRIMARIO} mt-2`}
              >
                {firmando ? "Firmando…" : "Firmar certificado"}
              </button>
              {firmaError !== null ? (
                <div className="mt-2">
                  <StateBanner tipo="error" mensaje={firmaError} />
                </div>
              ) : null}
              {firma !== null ? (
                <div className="mt-2 rounded-md border border-emerald-200 bg-emerald-50 p-2 text-xs text-emerald-950">
                  <p className="font-semibold">Firmado correctamente</p>
                  <p>Firmante: {firma.firmante}</p>
                  <p>Emisor: {firma.emisor}</p>
                  <p>
                    Válido: {firma.valido_desde} - {firma.valido_hasta}{" "}
                    {firma.vigente ? "(vigente)" : "(⚠ vencido)"}
                  </p>
                  <p>Algoritmo: {firma.algoritmo}</p>
                  <p className="break-all">Huella SHA-256: {firma.huella_sha256}</p>
                  <p className="mt-1 break-all font-mono">
                    Firma: {firma.firma_base64.slice(0, 90)}…
                  </p>
                  <button
                    type="button"
                    onClick={() => void guardarFirmado()}
                    className={`${CLASE_BOTON_SECUNDARIO} mt-2`}
                  >
                    Guardar certificado firmado…
                  </button>
                  {firmaAviso !== null ? (
                    <p className="mt-1">{firmaAviso}</p>
                  ) : null}
                </div>
              ) : null}
            </div>
          </div>
        </div>
      ) : null}
    </section>
  );
}
