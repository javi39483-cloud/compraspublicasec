import { useEffect, useRef, useState } from "react";
import { GlobalWorkerOptions, getDocument } from "pdfjs-dist";
import pdfWorker from "pdfjs-dist/build/pdf.worker.min.mjs?url";

GlobalWorkerOptions.workerSrc = pdfWorker;

/** Máximo de páginas renderizadas (los expedientes pueden ser enormes). */
const MAX_PAGINAS = 30;

interface PdfCanvasProps {
  base64: string;
  nombre: string;
}

/**
 * Renderiza un PDF (base64) página por página en `<canvas>`: funciona
 * también en el WebView de Android, donde un `<iframe>` de PDF queda en
 * blanco. El texto extraído se muestra aparte, junto a este visor.
 */
export function PdfCanvas({ base64, nombre }: PdfCanvasProps) {
  const contenedorRef = useRef<HTMLDivElement>(null);
  const [paginas, setPaginas] = useState(0);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelado = false;
    const contenedor = contenedorRef.current;
    if (contenedor === null || base64 === "") return;
    contenedor.innerHTML = "";
    setError(null);
    setPaginas(0);

    let binario: string;
    try {
      binario = atob(base64);
    } catch {
      setError("El PDF recibido está dañado.");
      return;
    }
    const bytes = new Uint8Array(binario.length);
    for (let i = 0; i < binario.length; i++) {
      bytes[i] = binario.charCodeAt(i);
    }

    const tarea = getDocument({ data: bytes });
    void tarea.promise
      .then(async (pdf) => {
        const total = Math.min(pdf.numPages, MAX_PAGINAS);
        if (!cancelado) setPaginas(total);
        for (let n = 1; n <= total && !cancelado; n++) {
          const pagina = await pdf.getPage(n);
          if (cancelado) return;
          const viewport = pagina.getViewport({ scale: 1.4 });
          const canvas = document.createElement("canvas");
          canvas.width = Math.floor(viewport.width);
          canvas.height = Math.floor(viewport.height);
          canvas.className =
            "w-full rounded-md border border-slate-200 bg-white";
          contenedor.appendChild(canvas);
          await pagina.render({ canvas, viewport }).promise;
        }
      })
      .catch(() => {
        if (!cancelado) setError("No se pudo renderizar el PDF.");
      });

    return () => {
      cancelado = true;
      void tarea.destroy();
    };
  }, [base64]);

  return (
    <div className="flex flex-col gap-2">
      {error !== null ? (
        <p className="text-sm text-slate-600">
          {error} Usa «Abrir en el navegador» o «Descargar».
        </p>
      ) : (
        <p className="text-xs text-slate-500">
          {nombre} ·{" "}
          {paginas > 0
            ? `${paginas} página(s) renderizadas`
            : "Cargando PDF…"}
        </p>
      )}
      <div ref={contenedorRef} className="flex flex-col gap-3" />
    </div>
  );
}
