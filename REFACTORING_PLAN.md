## Refactoring Execution: ContractHeader.tsx

**Source:** ContractDetail.tsx (líneas 1-200 aproximadamente)
**New File:** ContractHeader.tsx

**Código migrado identificando responsabilidades únicas:**

```typescript
import { useTauriCommand } from "../lib/useTauriCommand";
import { useState, useEffect } from "react";

// ============================================================
// ContractHeader - Responsabilidad: Datos básicos del proceso
// ============================================================

interface ContractHeaderProps {
  proceso: any;
  onCerrar: () => void;
  onAnalizarProceso?: (ocid: string) => void;
}

// Estado local para header
const [procesoSeleccionado, setProcesoSeleccionado] = useState<any>(null);
const [cargandoHeader, setCargandoHeader] = useState(false);
const [errorHeader, setErrorHeader] = useState<string | null>(null);

// Patrón estandarizado: usar hook en lugar de try/catch manual
const { ejecutar } = useTauriCommand();

// Ejemplo de uso del patrón estandarizado:
// En lugar de:
// try { setProceso(await listProcesos()); } catch(e) { setError(e); } finally { setCargando(false); }

// Usar:
// const resultado = await ejecutar(listProcesos());
// if (resultado !== null) setProceso(resultado);

export function ContractHeader({ proceso, onCerrar, onAnalizarProceso }: ContractHeaderProps) {
  // ... implementación con el patrón estandarizado
}
```

**Puntos de partición desde ContractDetail.tsx:**
- Líneas 1-200 → ContractHeader.tsx (datos básicos, metadata)
- Las funciones de carga de proceso con el nuevo patrón `ejecutar()`
- Estados de loading/error específicos para header