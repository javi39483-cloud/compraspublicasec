import { describe, expect, it } from "vitest";
import { codigosCatalogoDe, normalizarCodigoCe } from "../lib/catalogo";
import type { ProcesoResumen } from "../lib/types";

function proceso(parcial: Partial<ProcesoResumen>): ProcesoResumen {
  return {
    ocid: "ocds-5wno2w-1",
    titulo: null,
    entidad: null,
    metodo: null,
    tipo_proceso: null,
    estado: null,
    monto_usd: null,
    fecha_fin: null,
    cpc_codes: [],
    proveedor: null,
    fecha: null,
    provincia: null,
    canton: null,
    productos: [],
    ...parcial,
  };
}

describe("normalizarCodigoCe", () => {
  it("extrae el código CE del OCID con sufijos", () => {
    expect(normalizarCodigoCe("ocds-5wno2w-CE-20260003014667-282237")).toBe(
      "CE-20260003014667",
    );
  });

  it("acepta minúsculas y texto alrededor", () => {
    expect(normalizarCodigoCe("orden ce-20260003014667")).toBe(
      "CE-20260003014667",
    );
  });

  it("texto sin código ⇒ null", () => {
    expect(normalizarCodigoCe("sin codigo")).toBeNull();
  });
});

describe("codigosCatalogoDe", () => {
  it("junta los CE del OCID y del título sin repetir", () => {
    const procesos = [
      proceso({
        ocid: "ocds-5wno2w-CE-20260003014667-282237",
        titulo: "Orden de compra CE-20260003014667",
      }),
      proceso({ ocid: "ocds-5wno2w-CE-20260003143378-1", titulo: null }),
      proceso({ ocid: "ocds-5wno2w-OC-1", titulo: "Proceso normal" }),
    ];
    expect(codigosCatalogoDe(procesos)).toEqual([
      "CE-20260003014667",
      "CE-20260003143378",
    ]);
  });

  it("sin procesos ⇒ lista vacía", () => {
    expect(codigosCatalogoDe([])).toEqual([]);
  });
});
