import { useState } from "react";
import { CpcAlertsView } from "./components/CpcAlertsView";
import { PipelineView } from "./components/PipelineView";
import { SearchView } from "./components/SearchView";
import { Sidebar, type Vista } from "./components/Sidebar";

const TITULOS: Record<Exclude<Vista, "buscar" | "alertas" | "pipeline">, string> =
  {
    ajustes: "Ajustes",
  };

/**
 * Carcasa: sidebar fija + área principal. «Buscar», «Mis CPC y alertas» y
 * «Pipeline» son funcionales; el resto muestra un marcador honesto (sin
 * funcionalidad falsa).
 */
function App() {
  const [vista, setVista] = useState<Vista>("buscar");

  return (
    <div className="flex h-full bg-white text-slate-900">
      <Sidebar vista={vista} onSelect={setVista} />
      <main className="flex min-w-0 flex-1 flex-col">
        {vista === "buscar" ? (
          <SearchView />
        ) : vista === "alertas" ? (
          <CpcAlertsView />
        ) : vista === "pipeline" ? (
          <PipelineView />
        ) : (
          <section className="flex flex-1 flex-col px-6 py-5">
            <h2 className="text-xl font-semibold">{TITULOS[vista]}</h2>
            <p className="mt-2 text-sm text-slate-600">
              Esta sección llega en la siguiente fase.
            </p>
          </section>
        )}
      </main>
    </div>
  );
}

export default App;
