/**
 * Hook reutilizable para comandos Tauri.
 * Estandariza los patrones de loading, error y success en todos los componentes.
 * 
 * Usa: const { loading, error, success, ejecutar } = useTauriCommand()
 * 
 * Ejemplo:
 *   const { ejecutar, loading } = useTauriCommand();
 *   const resultado = await ejecutar(buscarProcesos(params));
 */

import { useState, useCallback } from "react";
import { aCommandError } from "./api";

export interface UseTauriCommandResult {
  /** Estado verdadero durante la ejecución del comando */
  loading: boolean;
  /** Error del backend si falla la invocación */
  error: { codigo: string; mensaje: string } | null;
  /** Señaliza si el comando completó exitosamente */
  success: boolean;
  /** Función para ejecutar cualquier comando Tauri async */
  ejecutar: <R>(
    comando: Promise<R>,
    /** Mensaje de error personalizado si el comando falla */
    errorMessage?: string,
  ) => Promise<R | null>;
}

/**
 * Hook que encapsula la lógica de loading/error/success para comandos Tauri.
 * Evita duplicar el patrón try/catch/finally en cada componente.
 */
export function useTauriCommand(): UseTauriCommandResult {
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<{ codigo: string; mensaje: string } | null>(null);
  const [success, setSuccess] = useState(false);

  const ejecutar = useCallback(
    async <R>(
      comando: Promise<R>,
      errorMessage?: string,
    ): Promise<R | null> => {
      setLoading(true);
      setError(null);
      setSuccess(false);

      try {
        const resultado = await comando;
        setSuccess(true);
        return resultado as unknown as R;
      } catch (e) {
        const message = errorMessage ?? "Inténtalo de nuevo.";
        setError(aCommandError(e, message));
        return null;
      } finally {
        setLoading(false);
      }
    },
    [],
  );

  return { loading, error, success, ejecutar };
}

export default useTauriCommand;