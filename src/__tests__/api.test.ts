import { beforeEach, describe, expect, it, vi, type Mock } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(), save: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/plugin-notification", () => ({
  isPermissionGranted: vi.fn(),
  requestPermission: vi.fn(),
  sendNotification: vi.fn(),
}));

import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import {
  PORTAL_BASE,
  aCommandError,
  abrirEnlace,
  addCpc,
  agregarDocumentosAnalisis,
  agregarDocumentosLegales,
  analizarDocumento,
  analizarPliego,
  attachFile,
  analizarDocumentoRemoto,
  buscarInfimasSoce,
  buscarNecesidadesSoce,
  guardarIaRemota,
  iaRemotaPresenteIncompleta,
  leerIaRemota,
  PRESETS_IA,
  previsualizarDocumento,
  probarIaRemota,
  fichaSoce,
  productosSoce,
  urlSoceDirecta,
  URL_SOCE_IC,
  URL_SOCE_NCO,
  checkAlerts,
  deleteAttachment,
  detectarIA,
  documentosProceso,
  eliminarDocumentoAnalisis,
  eliminarDocumentoLegal,
  exportBackup,
  getCpcSettings,
  getInfoLocal,
  getProcess,
  idNumericoSonce,
  importBackup,
  listAttachments,
  listFavorites,
  listarDocumentosAnalisis,
  listarDocumentosLegales,
  moveCard,
  notificarNovedades,
  openAttachment,
  preguntasRespuestas,
  reiniciarApp,
  searchProcesses,
  cotejarDocumentos,
  seleccionarDocumentosAnalisis,
  seleccionarDocumentosRevision,
  toggleFavorite,
  verTextoDocumento,
  seleccionarArchivoAdjunto,
  seleccionarArchivoRespaldo,
  seleccionarDestinoRespaldo,
  setCpcSettings,
  urlProcesoEnPortal,
  urlSercopInfo,
  urlSercopPreguntas,
  urlSercopTab,
} from "../lib/api";

const mockInvoke = invoke as unknown as Mock;
const mockDialogOpen = open as unknown as Mock;
const mockDialogSave = save as unknown as Mock;
const mockOpenUrl = openUrl as unknown as Mock;
const mockIsPermissionGranted = isPermissionGranted as unknown as Mock;
const mockRequestPermission = requestPermission as unknown as Mock;
const mockSendNotification = sendNotification as unknown as Mock;

beforeEach(() => {
  mockInvoke.mockReset();
  mockDialogOpen.mockReset();
  mockDialogSave.mockReset();
  mockOpenUrl.mockReset();
  mockIsPermissionGranted.mockReset();
  mockRequestPermission.mockReset();
  mockSendNotification.mockReset();
});

describe("searchProcesses", () => {
  it("resuelve y llama a search_processes con { params }", async () => {
    const outcome = {
      pagina: { procesos: [], pagina: 1 },
      desde_cache: false,
      obsoleto: false,
      guardada_en: null,
    };
    mockInvoke.mockResolvedValue(outcome);

    const params = { year: 2026, page: 1, search: null, buyer: null, supplier: null };
    const result = await searchProcesses(params);

    expect(result).toEqual(outcome);
    expect(mockInvoke).toHaveBeenCalledTimes(1);
    expect(mockInvoke).toHaveBeenCalledWith("search_processes", { params });
  });

  it("rechaza con el CommandError del backend sin parsear strings", async () => {
    mockInvoke.mockRejectedValue({
      codigo: "RATE_LIMIT",
      mensaje: "Demasiadas solicitudes al SERCOP. Espera unos minutos e inténtalo de nuevo.",
    });

    await expect(
      searchProcesses({ year: 2026 }),
    ).rejects.toMatchObject({ codigo: "RATE_LIMIT" });
  });
});

describe("getProcess", () => {
  it("llama a get_process con { ocid }", async () => {
    mockInvoke.mockResolvedValue({
      detalle: { ocid: "ocid-1" },
      desde_cache: false,
      obsoleto: false,
      guardada_en: null,
    });

    await getProcess("ocid-1");

    expect(mockInvoke).toHaveBeenCalledWith("get_process", { ocid: "ocid-1" });
  });
});

describe("documentosProceso", () => {
  it("llama a documentos_proceso con { codigo } y resuelve la lista SOCE", async () => {
    const docs = [
      {
        nombre: "contratacion_pli_subinv.ushay",
        categoria: "Archivo Pliego USHAY",
        fecha: "2026-12-10T15:00:01",
        subido_por: "jmontalvo86",
        razon_social: "HOSPITAL GENERAL DR. LIBORIO PANCHANA SOTOMAYOR",
        url: "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/PC/bajarArchivo.cpe?Archivo=gAL9AXx1tYRRC0zarUdNMwV-l1J4T7HMmJG09hdQvqk,",
      },
    ];
    mockInvoke.mockResolvedValue(docs);

    const result = await documentosProceso("SIE-HGLPS-2026-020-2038476");

    expect(result).toEqual(docs);
    expect(mockInvoke).toHaveBeenCalledTimes(1);
    expect(mockInvoke).toHaveBeenCalledWith("documentos_proceso", {
      codigo: "SIE-HGLPS-2026-020-2038476",
    });
  });

  it("rechaza con el CommandError del backend sin parsear strings", async () => {
    mockInvoke.mockRejectedValue({
      codigo: "INVALID_CODE",
      mensaje: "No se pudo obtener el código numérico del proceso.",
    });

    await expect(documentosProceso("SINNUMERO")).rejects.toMatchObject({
      codigo: "INVALID_CODE",
    });
  });
});

describe("preguntasRespuestas", () => {
  it("llama a preguntas_respuestas con { codigo } y resuelve la lista", async () => {
    const lista = [
      {
        pregunta: "¿Aclara el plazo?",
        respuesta: "Sí, según el pliego.",
        fecha_pregunta: "2026-01-01T10:00:00",
        fecha_respuesta: "2026-01-02T10:00:00",
        archivos: [{ nombre: "pliegos.pdf", url: "https://www.compraspublicas.gob.ec/PC/bajarArchivo.cpe?Archivo=T," }],
      },
    ];
    mockInvoke.mockResolvedValue(lista);

    const result = await preguntasRespuestas("SIE-HGLPS-2026-020-2038476");

    expect(result).toEqual(lista);
    expect(mockInvoke).toHaveBeenCalledTimes(1);
    expect(mockInvoke).toHaveBeenCalledWith("preguntas_respuestas", {
      codigo: "SIE-HGLPS-2026-020-2038476",
    });
  });

  it("rechaza con el CommandError del backend sin parsear strings", async () => {
    mockInvoke.mockRejectedValue({
      codigo: "INVALID_CODE",
      mensaje: "No se pudo obtener el código numérico del proceso.",
    });

    await expect(preguntasRespuestas("SINNUMERO")).rejects.toMatchObject({
      codigo: "INVALID_CODE",
    });
  });
});

describe("buscarNecesidadesSoce / buscarInfimasSoce (SOCE NCO e IC)", () => {
  it("buscarNecesidadesSoce llama a buscar_necesidades_soce con { consulta }", async () => {
    const filas = [
      {
        codigo: "NIC-0968503790001-2026-12345",
        tipo_necesidad: "Ínfimas Cuantías",
        fecha_publicacion: "2026-12-15T22:00:00",
        provincia: "GUAYAS",
        canton: "DAULE",
        descripcion: "SERVICIO DE MANTENIMIENTO",
        estado: "En Curso",
        fecha_limite_proformas: "2026-12-16T22:10:00",
        entidad: "CENTRO DE ESPECIALIDADES DAULE",
        direccion_entrega: "AV. PRINCIPAL SN",
        contacto: "Funcionario: Ana",
      },
    ];
    mockInvoke.mockResolvedValue(filas);

    const result = await buscarNecesidadesSoce({
      texto: "SERVICIO",
      entidad: null,
      provincia: null,
      canton: null,
      estado: null,
    });

    expect(result).toEqual(filas);
    expect(mockInvoke).toHaveBeenCalledWith("buscar_necesidades_soce", {
      consulta: { texto: "SERVICIO", entidad: null, provincia: null, canton: null, estado: null },
    });
  });

  it("buscarInfimasSoce envía la consulta tal cual y resuelve las filas IC", async () => {
    const filas = [
      {
        numero_factura: "001-101-000003189",
        fecha_factura: "2026-12-11",
        cpc: "28229.00.1",
        descripcion_cpc: "GUANTE DE TRABAJO",
        razon_social: "ULLOA TERAN ERLINDA",
        objeto_compra: "MATERIALES DE ASEO Y LIMPIEZA",
        cantidad: 2,
        costo_unitario: 802.89,
        valor: 1605.78,
        justificativo: "Memorando",
        tipo_compra: "Otros Bienes",
        responsable: null,
      },
    ];
    mockInvoke.mockResolvedValue(filas);
    const consulta = {
      factura: null,
      cpc: "28229",
      objeto: "LIMPIEZA",
      tipo_compra: "7030",
    };

    const result = await buscarInfimasSoce(consulta);

    expect(result).toEqual(filas);
    expect(mockInvoke).toHaveBeenCalledWith("buscar_infimas_soce", {
      consulta,
    });
  });

  it("rechaza con el CommandError del backend sin parsear strings", async () => {
    mockInvoke.mockRejectedValue({
      codigo: "SOCE_ERROR",
      mensaje: "No se pudo buscar en el SOCE. Inténtalo de nuevo.",
    });
    await expect(
      buscarNecesidadesSoce({ texto: "SERVICIO", entidad: null, provincia: null, canton: null, estado: null }),
    ).rejects.toMatchObject({ codigo: "SOCE_ERROR" });
    await expect(
      buscarInfimasSoce({ factura: null, cpc: null, objeto: "X", tipo_compra: null }),
    ).rejects.toMatchObject({ codigo: "SOCE_ERROR" });
  });

  it("las URLs de las páginas SOCE son las públicas verificadas", () => {
    expect(URL_SOCE_NCO).toBe(
      "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/NCO/FrmNCOListado.cpe",
    );
    expect(URL_SOCE_IC).toBe(
      "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/IC/buscarInfima.cpe",
    );
  });
});

describe("urlSoceDirecta / productosSoce / fichaSoce (portal por código)", () => {
  it("urlSoceDirecta llama a url_soce_directa con { codigo } y resuelve la URL", async () => {
    mockInvoke.mockResolvedValue(
      "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/PC/informacionProcesoContratacion2.cpe?idSoliCompra=TOK%2C",
    );
    const url = await urlSoceDirecta("SIE-HPDA-2025-026-2728");
    expect(url).toContain("informacionProcesoContratacion2.cpe");
    expect(mockInvoke).toHaveBeenCalledWith("url_soce_directa", {
      codigo: "SIE-HPDA-2025-026-2728",
    });
  });

  it("productosSoce y fichaSoce llaman a sus comandos con { codigo }", async () => {
    mockInvoke.mockResolvedValue([
      {
        lote: "Lote 1",
        cpc: "8533001110",
        descripcion: "LIMPIEZA DE HOSPITALES",
        cantidad: 1,
        unidad: "Unidad",
        precio_unitario: 172076.7,
        subtotal: 172076.7,
      },
    ]);
    const productos = await productosSoce("SIE-HGLPS-2026-020-2038476");
    expect(productos[0]?.cpc).toBe("8533001110");
    expect(mockInvoke).toHaveBeenCalledWith("productos_soce", {
      codigo: "SIE-HGLPS-2026-020-2038476",
    });

    mockInvoke.mockClear();
    mockInvoke.mockResolvedValue({
      estado: "Preguntas, Respuestas y Aclaraciones",
      presupuesto_referencial: 172076.7,
    });
    const ficha = await fichaSoce("SIE-HGLPS-2026-020-2038476");
    expect(ficha.estado).toBe("Preguntas, Respuestas y Aclaraciones");
    expect(mockInvoke).toHaveBeenCalledWith("ficha_soce", {
      codigo: "SIE-HGLPS-2026-020-2038476",
    });
  });
});

describe("analizarPliego", () => {
  const ANALISIS = {
    resumen: "R",
    puntos_clave: [],
    riesgos: [],
    plazos: [],
    montos: [],
    modelo: "extractivo (sin IA)",
    generado_en: "2026-12-15T00:00:00Z",
    fundamento: false,
    con_contexto_proceso: true,
    requisitos_minimos: [],
    comparacion_contrato: [],
    hallazgos: [],
    veredicto: "SIN ERRORES GRAVES DETECTADOS",
    aspectos_correctos: [],
    contraste_documentos: [],
    checklist_faltantes: [],
  };

  it("sin modelo envía null explícito; con modelo lo pasa tal cual", async () => {
    mockInvoke.mockResolvedValue(ANALISIS);

    const result = await analizarPliego("SIE-HGLPS-2026-020-2038476");

    expect(result).toEqual(ANALISIS);
    expect(mockInvoke).toHaveBeenCalledWith("analizar_pliego", {
      codigo: "SIE-HGLPS-2026-020-2038476",
      modelo: null,
      iaRemota: null,
    });

    mockInvoke.mockClear();
    await analizarPliego("SIE-HGLPS-2026-020-2038476", "qwen3:8b");
    expect(mockInvoke).toHaveBeenCalledWith("analizar_pliego", {
      codigo: "SIE-HGLPS-2026-020-2038476",
      modelo: "qwen3:8b",
      iaRemota: null,
    });
  });
});

describe("addCpc", () => {
  it("llama a add_cpc con { cpc }", async () => {
    mockInvoke.mockResolvedValue(undefined);

    await addCpc("12345");

    expect(mockInvoke).toHaveBeenCalledWith("add_cpc", { cpc: "12345" });
  });
});

describe("moveCard", () => {
  it("llama a move_card con { id, columna }", async () => {
    mockInvoke.mockResolvedValue({ id: 7, columna: "ganado" });

    await moveCard(7, "ganado");

    expect(mockInvoke).toHaveBeenCalledWith("move_card", { id: 7, columna: "ganado" });
  });
});

describe("urlProcesoEnPortal + PORTAL_BASE", () => {
  it("construye la ficha exacta con encodeURIComponent", () => {
    expect(PORTAL_BASE).toBe(
      "https://datosabiertos.compraspublicas.gob.ec/PLATAFORMA",
    );
    expect(urlProcesoEnPortal("ocds-5wno2w-CE-20260002969199-2455")).toBe(
      "https://datosabiertos.compraspublicas.gob.ec/PLATAFORMA/ocds/ocds-5wno2w-CE-20260002969199-2455",
    );
    expect(urlProcesoEnPortal("a b/c?d")).toBe(
      "https://datosabiertos.compraspublicas.gob.ec/PLATAFORMA/ocds/a%20b%2Fc%3Fd",
    );
  });
});

describe("abrirEnlace", () => {
  it("llama a openUrl con una URL válida del portal", async () => {
    mockOpenUrl.mockResolvedValue(undefined);
    const url = urlProcesoEnPortal("ocds-5wno2w-CE-1");

    await abrirEnlace(url);

    expect(mockOpenUrl).toHaveBeenCalledTimes(1);
    expect(mockOpenUrl).toHaveBeenCalledWith(url);
    expect(mockInvoke).not.toHaveBeenCalled();
  });

  it("rechaza hosts ajenos y http sin llamar a openUrl", async () => {
    await expect(abrirEnlace("https://evil.example.com/x")).rejects.toThrow(
      "URL no permitida",
    );
    await expect(
      abrirEnlace("http://datosabiertos.compraspublicas.gob.ec/x"),
    ).rejects.toThrow("URL no permitida");
    await expect(abrirEnlace("no-es-url")).rejects.toThrow("URL no permitida");
    expect(mockOpenUrl).not.toHaveBeenCalled();
  });

  it("propaga el rechazo del opener sin parsear strings", async () => {
    mockOpenUrl.mockRejectedValue(new Error("permission denied"));

    await expect(
      abrirEnlace(urlProcesoEnPortal("ocds-5wno2w-CE-1")),
    ).rejects.toThrow("permission denied");
  });
});

describe("urls SOCE por código de proceso", () => {
  const CODIGO = "SIE-HGLPS-2026-020-2038476";

  it("urlSercopTab: lleva el ID numérico con la coma codificada (%2C) al final", () => {
    expect(urlSercopTab(CODIGO)).toBe(
      "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/ProcesoContratacion/tab.php?tab=6&id=2038476%2C",
    );
  });

  it("urlSercopInfo: plantilla exacta de datos del pliego con el ID numérico y %2C", () => {
    expect(urlSercopInfo(CODIGO)).toBe(
      "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/PC/informacionProcesoContratacion2.cpe?idSoliCompra=2038476%2C",
    );
  });

  it("urlSercopPreguntas: plantilla exacta de preguntas con el ID numérico, %2C y pagina=1", () => {
    expect(urlSercopPreguntas(CODIGO)).toBe(
      "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/PC/pregunta.cpe?id=2038476%2C&pagina=1",
    );
  });

  it("idNumericoSonce: último segmento dígito o el código tal cual", () => {
    expect(idNumericoSonce(CODIGO)).toBe("2038476");
    expect(idNumericoSonce("CE-20260002969199-2455")).toBe("2455");
    expect(idNumericoSonce("2038476")).toBe("2038476");
    expect(idNumericoSonce(" SIE-ABC ")).toBe("SIE-ABC");
  });

  it("sufijo de 4-5 dígitos ⇒ URL SOCE directa; CE-…, <4 dígitos o ausente ⇒ fallback a datos abiertos", () => {
    const busqueda = (codigo: string) =>
      `${PORTAL_BASE}/busqueda?search=${encodeURIComponent(codigo)}`;
    // Acceso directo al portal por código (sin sesión), como al abrir el
    // resultado de un buscador: 2728 (4) y 21126 (5) arman la plantilla.
    expect(urlSercopTab("SIE-HPDA-2025-026-2728")).toBe(
      "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/ProcesoContratacion/tab.php?tab=6&id=2728%2C",
    );
    expect(urlSercopPreguntas("SIE-HPDA-2025-026-2728")).toContain(
      "pregunta.cpe?id=2728%2C&pagina=1",
    );
    expect(urlSercopInfo("SIE-GADCM-2025-005-21126")).toBe(
      "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/PC/informacionProcesoContratacion2.cpe?idSoliCompra=21126%2C",
    );
    // CE-… nunca va al SOCE (sin pestañas), aunque el sufijo tenga 4 dígitos.
    expect(urlSercopTab("CE-20260002969199-2455")).toBe(
      busqueda("CE-20260002969199-2455"),
    );
    // Sin sufijo confiable (020 = 3 dígitos) o sin segmento numérico.
    expect(urlSercopTab("SIE-HGLPS-2026-020")).toBe(
      busqueda("SIE-HGLPS-2026-020"),
    );
    expect(urlSercopTab("SIE-X-2026-001-123")).toBe(
      busqueda("SIE-X-2026-001-123"),
    );
    expect(urlSercopPreguntas("ABC 123")).toBe(
      `${PORTAL_BASE}/busqueda?search=ABC%20123`,
    );
  });

  it("borde: sufijo de exactamente 6 dígitos sí usa la plantilla SOCE", () => {
    expect(urlSercopTab("SIE-X-2026-001-123456")).toBe(
      "https://www.compraspublicas.gob.ec/ProcesoContratacion/compras/ProcesoContratacion/tab.php?tab=6&id=123456%2C",
    );
    expect(urlSercopPreguntas("SIE-X-2026-001-123456")).toContain(
      "pregunta.cpe?id=123456%2C&pagina=1",
    );
  });

  it("abrirEnlace acepta las URLs www.compraspublicas.gob.ec del SOCE", async () => {
    mockOpenUrl.mockResolvedValue(undefined);

    await abrirEnlace(urlSercopTab(CODIGO));

    expect(mockOpenUrl).toHaveBeenCalledTimes(1);
    expect(mockOpenUrl).toHaveBeenCalledWith(urlSercopTab(CODIGO));
  });
});

describe("checkAlerts", () => {
  it("llama a check_alerts sin argumentos y resuelve el outcome", async () => {
    const outcome = {
      nuevas: 2,
      revisados: 5,
      motivo: null,
      detenido_por: null,
    };
    mockInvoke.mockResolvedValue(outcome);

    const result = await checkAlerts();

    expect(result).toEqual(outcome);
    expect(mockInvoke).toHaveBeenCalledTimes(1);
    expect(mockInvoke).toHaveBeenCalledWith("check_alerts");
  });
});

describe("cpc settings", () => {
  it("getCpcSettings llama a get_cpc_settings sin argumentos", async () => {
    const settings = {
      max_paginas: 3,
      intervalo_minutos: 60,
      ultima_revision: null,
    };
    mockInvoke.mockResolvedValue(settings);

    const result = await getCpcSettings();

    expect(result).toEqual(settings);
    expect(mockInvoke).toHaveBeenCalledWith("get_cpc_settings");
  });

  it("setCpcSettings envía camelCase con null explícito en lo omitido", async () => {
    const settings = {
      max_paginas: 5,
      intervalo_minutos: 60,
      ultima_revision: null,
    };
    mockInvoke.mockResolvedValue(settings);

    const result = await setCpcSettings({ maxPaginas: 5 });

    expect(result).toEqual(settings);
    // Tauri mapea `maxPaginas`/`intervaloMinutos` (JS) → `max_paginas`/
    // `intervalo_minutos` (Rust); lo omitido va como null explícito.
    expect(mockInvoke).toHaveBeenCalledWith("set_cpc_settings", {
      maxPaginas: 5,
      intervaloMinutos: null,
    });

    mockInvoke.mockClear();
    await setCpcSettings({ maxPaginas: 2, intervaloMinutos: 120 });
    expect(mockInvoke).toHaveBeenCalledWith("set_cpc_settings", {
      maxPaginas: 2,
      intervaloMinutos: 120,
    });
  });
});

describe("notificarNovedades", () => {
  it("con permiso concedido envía (singular) sin pedir permiso", async () => {
    mockIsPermissionGranted.mockResolvedValue(true);

    await notificarNovedades(1);

    expect(mockRequestPermission).not.toHaveBeenCalled();
    expect(mockSendNotification).toHaveBeenCalledTimes(1);
    expect(mockSendNotification).toHaveBeenCalledWith({
      title: "COMPRASPUBLICASEC",
      body: "1 contrato nuevo coincide con tus CPC.",
    });
  });

  it("sin permiso lo pide y envía solo si la solicitud concede (plural)", async () => {
    mockIsPermissionGranted.mockResolvedValue(false);
    mockRequestPermission.mockResolvedValue("granted");

    await notificarNovedades(3);

    expect(mockRequestPermission).toHaveBeenCalledTimes(1);
    expect(mockSendNotification).toHaveBeenCalledTimes(1);
    const arg = mockSendNotification.mock.calls[0]?.[0] as {
      title: string;
      body: string;
    };
    expect(arg.title).toBe("COMPRASPUBLICASEC");
    expect(arg.body).toContain("3");
    expect(arg.body).toContain("contratos nuevos coinciden con tus CPC.");
  });

  it("si la solicitud es denegada no envía nada", async () => {
    mockIsPermissionGranted.mockResolvedValue(false);
    mockRequestPermission.mockResolvedValue("denied");

    await notificarNovedades(2);

    expect(mockSendNotification).not.toHaveBeenCalled();
  });

  it("traga cualquier error de notificación sin romper el flujo", async () => {
    mockIsPermissionGranted.mockResolvedValue(true);
    mockSendNotification.mockImplementation(() => {
      throw new Error("sin notificaciones");
    });

    await expect(notificarNovedades(2)).resolves.toBeUndefined();

    mockIsPermissionGranted.mockReset();
    mockIsPermissionGranted.mockRejectedValue(new Error("fallo del plugin"));
    await expect(notificarNovedades(2)).resolves.toBeUndefined();
  });
});

describe("adjuntos (attach/list/open/delete)", () => {
  it("attachFile llama a attach_file con { cardId, rutaOrigen }", async () => {
    const att = { id: 3, card_id: 7, nombre_local: "a.pdf", ruta_relativa: "r", tamano: 10 };
    mockInvoke.mockResolvedValue(att);

    const result = await attachFile(7, "C:\\docs\\a.pdf");

    expect(result).toEqual(att);
    expect(mockInvoke).toHaveBeenCalledWith("attach_file", {
      cardId: 7,
      rutaOrigen: "C:\\docs\\a.pdf",
    });
  });

  it("listAttachments llama a list_attachments con { cardId }", async () => {
    mockInvoke.mockResolvedValue([]);

    await listAttachments(7);

    expect(mockInvoke).toHaveBeenCalledWith("list_attachments", { cardId: 7 });
  });

  it("openAttachment llama a open_attachment con { attachmentId }", async () => {
    mockInvoke.mockResolvedValue(undefined);

    await openAttachment(9);

    expect(mockInvoke).toHaveBeenCalledWith("open_attachment", {
      attachmentId: 9,
    });
  });

  it("deleteAttachment llama a delete_attachment con { attachmentId }", async () => {
    mockInvoke.mockResolvedValue(undefined);

    await deleteAttachment(9);

    expect(mockInvoke).toHaveBeenCalledWith("delete_attachment", {
      attachmentId: 9,
    });
  });
});

describe("favoritos (list/toggle)", () => {
  it("listFavorites llama a list_favorites sin argumentos", async () => {
    const favs = [
      {
        ocid: "ocid-1",
        titulo: "T",
        entidad: "E",
        monto_usd: 10,
        fecha: "2026-02-04T00:00:00-05:00",
        tipo_proceso: "Contratacion directa",
        creado_en: "2026-12-15T00:00:00Z",
      },
    ];
    mockInvoke.mockResolvedValue(favs);

    const result = await listFavorites();

    expect(result).toEqual(favs);
    expect(mockInvoke).toHaveBeenCalledTimes(1);
    expect(mockInvoke).toHaveBeenCalledWith("list_favorites");
  });

  it("toggleFavorite envía el snapshot completo con conversión camelCase", async () => {
    mockInvoke.mockResolvedValue(true);

    const result = await toggleFavorite({
      ocid: "ocid-1",
      titulo: "Orden de compra",
      entidad: "MINISTERIO X",
      montoUsd: 103723.2,
      fecha: "2026-02-04T00:00:00-05:00",
      tipoProceso: "Catálogo electrónico - Compra directa",
    });

    expect(result).toBe(true);
    expect(mockInvoke).toHaveBeenCalledWith("toggle_favorite", {
      ocid: "ocid-1",
      titulo: "Orden de compra",
      entidad: "MINISTERIO X",
      montoUsd: 103723.2,
      fecha: "2026-02-04T00:00:00-05:00",
      tipoProceso: "Catálogo electrónico - Compra directa",
    });
  });

  it("toggleFavorite mínimo: lo omitido va como null explícito", async () => {
    mockInvoke.mockResolvedValue(false);

    const result = await toggleFavorite({ ocid: "ocid-2" });

    expect(result).toBe(false);
    expect(mockInvoke).toHaveBeenCalledWith("toggle_favorite", {
      ocid: "ocid-2",
      titulo: null,
      entidad: null,
      montoUsd: null,
      fecha: null,
      tipoProceso: null,
    });
  });
});

describe("seleccionarArchivoAdjunto", () => {
  it("devuelve la ruta string y abre con multiple:false + filtros", async () => {
    mockDialogOpen.mockResolvedValue("C:\\docs\\contrato.pdf");

    const result = await seleccionarArchivoAdjunto();

    expect(result).toBe("C:\\docs\\contrato.pdf");
    expect(mockDialogOpen).toHaveBeenCalledTimes(1);
    expect(mockDialogOpen).toHaveBeenCalledWith({
      multiple: false,
      filters: [
        {
          name: "Documentos e imágenes",
          extensions: [
            "pdf",
            "doc",
            "docx",
            "xls",
            "xlsx",
            "png",
            "jpg",
            "jpeg",
            "txt",
          ],
        },
      ],
    });
  });

  it("cancelación (null) → null sin lanzar", async () => {
    mockDialogOpen.mockResolvedValue(null);

    await expect(seleccionarArchivoAdjunto()).resolves.toBeNull();
  });

  it("retorno en array (defensivo) → primer elemento string", async () => {
    mockDialogOpen.mockResolvedValue(["C:\\docs\\uno.pdf"]);

    await expect(seleccionarArchivoAdjunto()).resolves.toBe("C:\\docs\\uno.pdf");
  });

  it("retorno inesperado (objeto) → null", async () => {
    mockDialogOpen.mockResolvedValue({ paths: ["C:\\x.pdf"] });

    await expect(seleccionarArchivoAdjunto()).resolves.toBeNull();
  });
});

describe("respaldo (export/import/info/reiniciar)", () => {
  it("exportBackup llama a export_backup con { destino }", async () => {
    const outcome = { adjuntos_incluidos: 2, adjuntos_omitidos: 1, tamano_zip: 1234 };
    mockInvoke.mockResolvedValue(outcome);

    const result = await exportBackup("C:\\respaldo.zip");

    expect(result).toEqual(outcome);
    expect(mockInvoke).toHaveBeenCalledWith("export_backup", {
      destino: "C:\\respaldo.zip",
    });
  });

  it("importBackup llama a import_backup con { rutaZip }", async () => {
    const outcome = { creado_en: "2026-12-15T00:00:00Z", adjuntos: 2, tarjetas: 3 };
    mockInvoke.mockResolvedValue(outcome);

    const result = await importBackup("C:\\respaldo.zip");

    expect(result).toEqual(outcome);
    expect(mockInvoke).toHaveBeenCalledWith("import_backup", {
      rutaZip: "C:\\respaldo.zip",
    });
  });

  it("getInfoLocal llama a get_info_local sin argumentos", async () => {
    const info = {
      app_data: "C:\\datos",
      ruta_bd: "C:\\datos\\compraspublicasec.sqlite3",
      tamano_bd_bytes: 4096,
      tarjetas: 3,
      adjuntos: 2,
      tamano_adjuntos_bytes: 1024,
    };
    mockInvoke.mockResolvedValue(info);

    const result = await getInfoLocal();

    expect(result).toEqual(info);
    expect(mockInvoke).toHaveBeenCalledWith("get_info_local");
  });

  it("reiniciarApp llama a reiniciar_app sin argumentos", async () => {
    mockInvoke.mockResolvedValue(undefined);

    await reiniciarApp();

    expect(mockInvoke).toHaveBeenCalledWith("reiniciar_app");
  });
});

describe("selectores de respaldo", () => {
  it("seleccionarDestinoRespaldo devuelve la ruta string de save con filtros zip", async () => {
    mockDialogSave.mockResolvedValue("C:\\respaldo.zip");

    const result = await seleccionarDestinoRespaldo("compraspublicasec-respaldo.zip");

    expect(result).toBe("C:\\respaldo.zip");
    expect(mockDialogSave).toHaveBeenCalledTimes(1);
    expect(mockDialogSave).toHaveBeenCalledWith({
      defaultPath: "compraspublicasec-respaldo.zip",
      filters: [{ name: "Respaldo ZIP", extensions: ["zip"] }],
    });
  });

  it("seleccionarDestinoRespaldo: cancelación (null) → null sin lanzar", async () => {
    mockDialogSave.mockResolvedValue(null);

    await expect(
      seleccionarDestinoRespaldo("compraspublicasec-respaldo.zip"),
    ).resolves.toBeNull();
  });

  it("seleccionarArchivoRespaldo devuelve la ruta string vía open con filtro zip", async () => {
    mockDialogOpen.mockResolvedValue("C:\\respaldo.zip");

    const result = await seleccionarArchivoRespaldo();

    expect(result).toBe("C:\\respaldo.zip");
    expect(mockDialogOpen).toHaveBeenCalledWith({
      multiple: false,
      filters: [{ name: "Respaldo ZIP", extensions: ["zip"] }],
    });
  });

  it("seleccionarArchivoRespaldo: cancelación (null) → null sin lanzar", async () => {
    mockDialogOpen.mockResolvedValue(null);

    await expect(seleccionarArchivoRespaldo()).resolves.toBeNull();
  });
});

describe("revisión de documentos (agregar/listar/eliminar/ver texto)", () => {
  const ENTRADA = {
    id: "doc-1",
    nombre_original: "pliego.pdf",
    ruta_relativa: "analisis/doc-1/original.pdf",
    tamano: 1234,
    agregado_en: "2026-12-15T00:00:00Z",
    texto_chars: 500,
    tiene_analisis: false,
  };

  it("agregarDocumentosAnalisis llama a agregar_documentos_analisis con { rutas }", async () => {
    mockInvoke.mockResolvedValue([ENTRADA]);

    const result = await agregarDocumentosAnalisis(["C:\\docs\\pliego.pdf"]);

    expect(result).toEqual([ENTRADA]);
    expect(mockInvoke).toHaveBeenCalledWith("agregar_documentos_analisis", {
      rutas: ["C:\\docs\\pliego.pdf"],
    });
  });

  it("listarDocumentosAnalisis llama a listar_documentos_analisis sin argumentos", async () => {
    mockInvoke.mockResolvedValue([ENTRADA]);

    const result = await listarDocumentosAnalisis();

    expect(result).toEqual([ENTRADA]);
    expect(mockInvoke).toHaveBeenCalledWith("listar_documentos_analisis");
  });

  it("eliminarDocumentoAnalisis llama a eliminar_documento_analisis con { id }", async () => {
    mockInvoke.mockResolvedValue(undefined);

    await eliminarDocumentoAnalisis("doc-1");

    expect(mockInvoke).toHaveBeenCalledWith("eliminar_documento_analisis", {
      id: "doc-1",
    });
  });

  it("verTextoDocumento llama a ver_texto_documento con { id } y resuelve el texto", async () => {
    mockInvoke.mockResolvedValue("texto extraído");

    const result = await verTextoDocumento("doc-1");

    expect(result).toBe("texto extraído");
    expect(mockInvoke).toHaveBeenCalledWith("ver_texto_documento", {
      id: "doc-1",
    });
  });

  it("agregarDocumentosLegales llama a agregar_documentos_legales con { rutas }", async () => {
    mockInvoke.mockResolvedValue([ENTRADA]);

    await agregarDocumentosLegales(["C:\\docs\\ley.txt"]);

    expect(mockInvoke).toHaveBeenCalledWith("agregar_documentos_legales", {
      rutas: ["C:\\docs\\ley.txt"],
    });
  });

  it("listarDocumentosLegales llama a listar_documentos_legales sin argumentos", async () => {
    mockInvoke.mockResolvedValue([]);

    await listarDocumentosLegales();

    expect(mockInvoke).toHaveBeenCalledWith("listar_documentos_legales");
  });

  it("eliminarDocumentoLegal llama a eliminar_documento_legal con { id }", async () => {
    mockInvoke.mockResolvedValue(undefined);

    await eliminarDocumentoLegal("doc-9");

    expect(mockInvoke).toHaveBeenCalledWith("eliminar_documento_legal", {
      id: "doc-9",
    });
  });
});

describe("IA local (detectar/analizar)", () => {
  it("detectarIA llama a detectar_ia sin argumentos y resuelve InfoIA", async () => {
    const info = {
      disponible: true,
      modelos: ["qwen3:4b"],
      detalle: "Ollama local detectado con modelos Qwen",
    };
    mockInvoke.mockResolvedValue(info);

    const result = await detectarIA();

    expect(result).toEqual(info);
    expect(mockInvoke).toHaveBeenCalledWith("detectar_ia");
  });

  it("analizarDocumento sin modelo ni ocid envía null explícito en ambos", async () => {
    const analisis = {
      resumen: "R",
      puntos_clave: [],
      riesgos: [],
      plazos: [],
      montos: [],
      modelo: "qwen3:4b",
      generado_en: "2026-12-15T00:00:00Z",
      fundamento: false,
      con_contexto_proceso: false,
      requisitos_minimos: [],
      comparacion_contrato: [],
      hallazgos: [],
      veredicto: "SIN ERRORES GRAVES DETECTADOS",
      aspectos_correctos: [],
      contraste_documentos: [],
      checklist_faltantes: [],
    };
    mockInvoke.mockResolvedValue(analisis);

    const result = await analizarDocumento("doc-1");

    expect(result).toEqual(analisis);
    expect(mockInvoke).toHaveBeenCalledWith("analizar_documento", {
      id: "doc-1",
      modelo: null,
      ocid: null,
      iaRemota: null,
    });
  });

  it("analizarDocumento con modelo lo envía tal cual (ocid null)", async () => {
    mockInvoke.mockResolvedValue(undefined);

    await analizarDocumento("doc-1", "qwen3:8b");

    expect(mockInvoke).toHaveBeenCalledWith("analizar_documento", {
      id: "doc-1",
      modelo: "qwen3:8b",
      ocid: null,
      iaRemota: null,
    });
  });

  it("analizarDocumento con ocid pasa el código del proceso tal cual", async () => {
    const analisis = {
      resumen: "R",
      puntos_clave: [],
      riesgos: [],
      plazos: [],
      montos: [],
      modelo: "extractivo (sin IA)",
      generado_en: "2026-12-15T00:00:00Z",
      fundamento: false,
      con_contexto_proceso: true,
    };
    mockInvoke.mockResolvedValue(analisis);

    const result = await analizarDocumento(
      "doc-1",
      undefined,
      "SIE-GADCM-2025-005-21126",
    );

    expect(result).toEqual(analisis);
    expect(mockInvoke).toHaveBeenCalledWith("analizar_documento", {
      id: "doc-1",
      modelo: null,
      ocid: "SIE-GADCM-2025-005-21126",
      iaRemota: null,
    });

    mockInvoke.mockClear();
    await analizarDocumento("doc-1", "qwen3:4b", "ocds-5wno2w-SIE-TEST-001");
    expect(mockInvoke).toHaveBeenCalledWith("analizar_documento", {
      id: "doc-1",
      modelo: "qwen3:4b",
      ocid: "ocds-5wno2w-SIE-TEST-001",
      iaRemota: null,
    });
  });
});

describe("seleccionarDocumentosAnalisis", () => {
  it("abre con multiple:true + filtros y devuelve solo los strings del array", async () => {
    mockDialogOpen.mockResolvedValue(["C:\\docs\\a.pdf", "C:\\docs\\b.docx"]);

    const result = await seleccionarDocumentosAnalisis();

    expect(result).toEqual(["C:\\docs\\a.pdf", "C:\\docs\\b.docx"]);
    expect(mockDialogOpen).toHaveBeenCalledTimes(1);
    expect(mockDialogOpen).toHaveBeenCalledWith({
      multiple: true,
      filters: [
        { name: "Documentos", extensions: ["pdf", "docx", "doc", "xlsx", "xls", "txt"] },
      ],
    });
  });

  it("retorno en string (defensivo) → [ruta]", async () => {
    mockDialogOpen.mockResolvedValue("C:\\docs\\uno.txt");

    await expect(seleccionarDocumentosAnalisis()).resolves.toEqual([
      "C:\\docs\\uno.txt",
    ]);
  });

  it("array mixto → solo los strings", async () => {
    mockDialogOpen.mockResolvedValue(["C:\\docs\\a.txt", 42, null, "C:\\docs\\b.txt"]);

    await expect(seleccionarDocumentosAnalisis()).resolves.toEqual([
      "C:\\docs\\a.txt",
      "C:\\docs\\b.txt",
    ]);
  });

  it("cancelación (null) u objeto inesperado → [] sin lanzar", async () => {
    mockDialogOpen.mockResolvedValue(null);
    await expect(seleccionarDocumentosAnalisis()).resolves.toEqual([]);

    mockDialogOpen.mockResolvedValue({ paths: ["C:\\x.pdf"] });
    await expect(seleccionarDocumentosAnalisis()).resolves.toEqual([]);
  });
});

describe("seleccionarDocumentosRevision + cotejarDocumentos", () => {
  it("abre múltiple con filtros de documentos (incl. ushay) y filtra strings", async () => {
    mockDialogOpen.mockResolvedValue(["C:\\docs\\pliego.ushay", 7, "C:\\docs\\tdr.docx"]);

    const result = await seleccionarDocumentosRevision();

    expect(result).toEqual(["C:\\docs\\pliego.ushay", "C:\\docs\\tdr.docx"]);
    expect(mockDialogOpen).toHaveBeenCalledWith({
      multiple: true,
      filters: [
        {
          name: "Documentos",
          extensions: ["pdf", "docx", "doc", "xlsx", "xls", "txt", "ushay"],
        },
      ],
    });
  });

  it("cancelación → [] sin lanzar", async () => {
    mockDialogOpen.mockResolvedValue(null);
    await expect(seleccionarDocumentosRevision()).resolves.toEqual([]);
  });

  it("cotejarDocumentos invoca cotejar_documentos con nulls por defecto", async () => {
    const analisis = { resumen: "R" };
    mockInvoke.mockResolvedValue(analisis);

    const result = await cotejarDocumentos([
      { ruta: "C:\\docs\\pliego.ushay", tipo: "Pliego" },
      { ruta: "C:\\docs\\estudio.pdf", tipo: "Estudio de Mercado" },
    ]);

    expect(result).toEqual(analisis);
    expect(mockInvoke).toHaveBeenCalledWith("cotejar_documentos", {
      documentos: [
        { ruta: "C:\\docs\\pliego.ushay", tipo: "Pliego" },
        { ruta: "C:\\docs\\estudio.pdf", tipo: "Estudio de Mercado" },
      ],
      modelo: null,
      iaRemota: null,
    });
  });
});

describe("IA remota (almacenamiento, presets y wrappers)", () => {
  const almacenFalso = () => {
    const datos = new Map<string, string>();
    return {
      getItem: (k: string) => datos.get(k) ?? null,
      setItem: (k: string, v: string) => {
        datos.set(k, v);
      },
      removeItem: (k: string) => {
        datos.delete(k);
      },
      datos,
    };
  };

  it("leer/guardar roundtrip con almacenamiento inyectado; null limpia", () => {
    const store = almacenFalso();
    expect(leerIaRemota(store)).toBeNull();
    guardarIaRemota(
      { base_url: " https://api.example.com/v1 ", api_key: " sk-x ", modelo: " m1 " },
      store,
    );
    expect(leerIaRemota(store)).toEqual({
      base_url: "https://api.example.com/v1",
      api_key: "sk-x",
      modelo: "m1",
    });
    guardarIaRemota(null, store);
    expect(leerIaRemota(store)).toBeNull();
  });

  it("leerIaRemota exige base+clave+modelo no vacíos", () => {
    const store = almacenFalso();
    store.setItem("compraspublicasec.ia.base", "https://api.example.com/v1");
    store.setItem("compraspublicasec.ia.clave", "sk-x");
    expect(leerIaRemota(store)).toBeNull();
    expect(leerIaRemota(null)).toBeNull();
  });

  it("iaRemotaPresenteIncompleta detecta guardado parcial con storage inyectado", () => {
    const store = almacenFalso();
    expect(iaRemotaPresenteIncompleta(store)).toBe(false);
    store.setItem("compraspublicasec.ia.clave", "sk-x");
    expect(iaRemotaPresenteIncompleta(store)).toBe(true);
    store.setItem("compraspublicasec.ia.base", "https://api.example.com/v1");
    expect(leerIaRemota(store)).toBeNull();
    expect(iaRemotaPresenteIncompleta(store)).toBe(true);
    guardarIaRemota(
      { base_url: "https://api.example.com/v1", api_key: "sk-x", modelo: "m1" },
      store,
    );
    expect(iaRemotaPresenteIncompleta(store)).toBe(false);
    expect(iaRemotaPresenteIncompleta(null)).toBe(false);
  });

  it("PRESETS_IA trae las URLs exactas de los proveedores", () => {
    const porId = Object.fromEntries(PRESETS_IA.map((p) => [p.id, p]));
    expect(porId["openai"]?.baseUrl).toBe("https://api.openai.com/v1");
    expect(porId["openai"]?.modeloSugerido).toBe("gpt-4o-mini");
    expect(porId["deepseek"]?.baseUrl).toBe("https://api.deepseek.com/v1");
    expect(porId["openrouter"]?.baseUrl).toBe("https://openrouter.ai/api/v1");
    expect(porId["groq"]?.baseUrl).toBe("https://api.groq.com/openai/v1");
    expect(porId["personalizado"]?.baseUrl).toBe("");
  });

  it("probarIaRemota y previsualizarDocumento/analizarDocumentoRemoto invocan sus comandos", async () => {
    mockInvoke.mockResolvedValue("Conexión correcta: 3 modelos disponibles.");
    const cfg = {
      base_url: "https://api.example.com/v1",
      api_key: "sk-x",
      modelo: "m1",
    };
    await expect(probarIaRemota(cfg)).resolves.toContain("Conexión correcta");
    expect(mockInvoke).toHaveBeenCalledWith("probar_ia_remota", {
      config: cfg,
    });

    mockInvoke.mockClear();
    mockInvoke.mockResolvedValue({
      nombre: "pliego.pdf",
      extension: "pdf",
      texto: "hola",
      texto_truncado: false,
      pdf_base64: "JVBERi0=",
      imagen_data_url: null,
    });
    const vista = await previsualizarDocumento(
      "https://www.compraspublicas.gob.ec/x/pliego.pdf",
      "pliego.pdf",
    );
    expect(vista.pdf_base64).toBe("JVBERi0=");
    expect(mockInvoke).toHaveBeenCalledWith("previsualizar_documento", {
      url: "https://www.compraspublicas.gob.ec/x/pliego.pdf",
      nombre: "pliego.pdf",
    });

    mockInvoke.mockClear();
    mockInvoke.mockResolvedValue(undefined);
    await analizarDocumentoRemoto(
      "https://www.compraspublicas.gob.ec/x/pliego.pdf",
      "pliego.pdf",
      "SIE-X-1",
      undefined,
      cfg,
    );
    expect(mockInvoke).toHaveBeenCalledWith("analizar_documento_remoto", {
      url: "https://www.compraspublicas.gob.ec/x/pliego.pdf",
      nombre: "pliego.pdf",
      codigo: "SIE-X-1",
      modelo: null,
      iaRemota: cfg,
    });
  });
});

describe("aCommandError", () => {
  const FALLBACK = "Mensaje de respaldo.";

  it("pasa tal cual un CommandError del backend (codigo+mensaje string)", () => {
    const err = { codigo: "RATE_LIMIT", mensaje: "Demasiadas solicitudes." };
    expect(aCommandError(err, FALLBACK)).toEqual(err);
  });

  it("una instancia Error cae al fallback", () => {
    expect(aCommandError(new Error("boom"), FALLBACK)).toEqual({
      codigo: "ERROR",
      mensaje: FALLBACK,
    });
  });

  it("string plano u otros desconocidos caen al fallback", () => {
    for (const malo of ["texto suelto", null, undefined, 42, { codigo: 7 }]) {
      expect(aCommandError(malo, FALLBACK)).toEqual({
        codigo: "ERROR",
        mensaje: FALLBACK,
      });
    }
  });
});
