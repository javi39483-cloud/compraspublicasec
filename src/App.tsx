import { useState } from "react";
import { CpcAlertsView } from "./components/CpcAlertsView";
import { InfimasView } from "./components/InfimasView";
import { PipelineView } from "./components/PipelineView";
import { RevisarView } from "./components/RevisarView";
import { SearchView } from "./components/SearchView";
import { SettingsView } from "./components/SettingsView";
import { Sidebar, type Vista } from "./components/Sidebar";

/**
 * Carcasa: sidebar fija + área principal. «Buscar», «Ínfimas», «Mis CPC y
 * alertas», «Pipeline», «Revisar pliegos» y «Ajustes» son funcionales.
 * La ficha completa de un proceso vive dentro de Buscar/Ínfimas/Pipeline;
 * su botón «Analizar con IA» baja el OCID hasta aquí y salta a Revisar
 * con el código ya puesto (el nonce fuerza remontaje de RevisarView para
 * que el código inicial siempre se aplique, incluso si es el mismo).
 */
function App() {
  const [vista, setVista] = useState<Vista>("buscar");
  const [codigoAnalisis, setCodigoAnalisis] = useState<string>("");
  const [analisisNonce, setAnalisisNonce] = useState(0);

  function analizarProceso(ocid: string): void {
    setCodigoAnalisis(ocid);
    setAnalisisNonce((n) => n + 1);
    setVista("revisar");
  }

  return (
    <div className="flex h-full flex-col bg-white text-slate-900 md:flex-row">
      <Sidebar vista={vista} onSelect={setVista} />
      <main className="flex min-w-0 flex-1 flex-col">
        {vista === "buscar" ? (
          <SearchView onAnalizarProceso={analizarProceso} />
        ) : vista === "infimas" ? (
          <InfimasView onAnalizarProceso={analizarProceso} />
        ) : vista === "alertas" ? (
          <CpcAlertsView />
        ) : vista === "pipeline" ? (
          <PipelineView onAnalizarProceso={analizarProceso} />
        ) : vista === "revisar" ? (
          <RevisarView
            key={analisisNonce}
            initialCodigoProceso={codigoAnalisis}
          />
        ) : (
          <SettingsView />
        )}
      </main>
    </div>
  );
}

export default App;
