import { beforeEach, describe, expect, it, vi, type Mock } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  PORTAL_OFICIAL,
  aCommandError,
  abrirEnlace,
  addCpc,
  getProcess,
  moveCard,
  searchProcesses,
} from "../lib/api";

const mockInvoke = invoke as unknown as Mock;
const mockOpenUrl = openUrl as unknown as Mock;

beforeEach(() => {
  mockInvoke.mockReset();
  mockOpenUrl.mockReset();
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

describe("abrirEnlace", () => {
  it("llama a openUrl con la URL dada (constante del portal)", async () => {
    mockOpenUrl.mockResolvedValue(undefined);

    await abrirEnlace(PORTAL_OFICIAL);

    expect(PORTAL_OFICIAL).toBe(
      "https://portal.compraspublicas.gob.ec/sercop/datos_abiertos/",
    );
    expect(mockOpenUrl).toHaveBeenCalledTimes(1);
    expect(mockOpenUrl).toHaveBeenCalledWith(PORTAL_OFICIAL);
    expect(mockInvoke).not.toHaveBeenCalled();
  });

  it("propaga el rechazo del opener sin parsear strings", async () => {
    mockOpenUrl.mockRejectedValue(new Error("permission denied"));

    await expect(abrirEnlace(PORTAL_OFICIAL)).rejects.toThrow(
      "permission denied",
    );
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
