import { beforeEach, describe, expect, it, vi, type Mock } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { invoke } from "@tauri-apps/api/core";
import {
  addCpc,
  getProcess,
  moveCard,
  searchProcesses,
} from "../lib/api";

const mockInvoke = invoke as unknown as Mock;

beforeEach(() => {
  mockInvoke.mockReset();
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
