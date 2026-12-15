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
 */
function App() {
  const [vista, setVista] = useState<Vista>("buscar");

  return (
    <div className="flex h-full bg-white text-slate-900">
      <Sidebar vista={vista} onSelect={setVista} />
      <main className="flex min-w-0 flex-1 flex-col">
        {vista === "buscar" ? (
          <SearchView />
        ) : vista === "infimas" ? (
          <InfimasView />
        ) : vista === "alertas" ? (
          <CpcAlertsView />
        ) : vista === "pipeline" ? (
          <PipelineView />
        ) : vista === "revisar" ? (
          <RevisarView />
        ) : (
          <SettingsView />
        )}
      </main>
    </div>
  );
}

export default App;
