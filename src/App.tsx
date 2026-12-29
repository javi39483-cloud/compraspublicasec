import { useState } from "react";
import { CpcAlertsView } from "./components/CpcAlertsView";
import { InfimasView } from "./components/InfimasView";
import { PACView } from "./components/PACView";
import { CatalogoView } from "./components/CatalogoView";
import { PipelineView } from "./components/PipelineView";
import { RevisarView } from "./components/RevisarView";
import { SearchView } from "./components/SearchView";
import { SettingsView } from "./components/SettingsView";
import { AvisoLegalView } from "./components/AvisoLegalView";
import { Sidebar, type Vista } from "./components/Sidebar";

/**
 * Carcasa: sidebar fija + área principal. «Buscar», «Ínfimas», «Mis CPC y
 * alertas», «Oportunidades», «Documentos» y «Ajustes» son funcionales.
 * La ficha completa de un proceso vive dentro de Buscar/Ínfimas/Oportunidades;
 * su botón «Analizar con IA» baja el OCID hasta aquí y salta a Revisar
 * con el código ya puesto (el nonce fuerza remontaje de RevisarView para
 * que el código inicial siempre se aplique, incluso si es el mismo).
 */
function App() {
  const [vista, setVista] = useState<Vista>("buscar");
  const [codigoAnalisis, setCodigoAnalisis] = useState<string>("");
  const [analisisNonce, setAnalisisNonce] = useState(0);
  const [ordenCatalogo, setOrdenCatalogo] = useState<{
    oc_id: string;
    t_catalogo: string;
  } | null>(null);
  const [catalogoNonce, setCatalogoNonce] = useState(0);

  function analizarProceso(ocid: string): void {
    setCodigoAnalisis(ocid);
    setAnalisisNonce((n) => n + 1);
    setVista("revisar");
  }

  /** Abre en Catálogos el detalle de una orden del catálogo (desde el PAC). */
  function abrirCatalogo(ocId: string, tCatalogo: string): void {
    setOrdenCatalogo({ oc_id: ocId, t_catalogo: tCatalogo });
    setCatalogoNonce((n) => n + 1);
    setVista("catalogos");
  }

  return (
    <div className="flex h-full flex-col bg-white text-slate-900 md:flex-row">
      <Sidebar vista={vista} onSelect={setVista} />
      <main className="order-1 flex min-h-0 min-w-0 flex-1 flex-col md:order-none">
        {vista === "buscar" ? (
          <SearchView onAnalizarProceso={analizarProceso} />
        ) : vista === "infimas" ? (
          <InfimasView onAnalizarProceso={analizarProceso} />
        ) : vista === "pac" ? (
          <PACView onAbrirCatalogo={abrirCatalogo} />
        ) : vista === "catalogos" ? (
          <CatalogoView key={catalogoNonce} ordenInicial={ordenCatalogo} />
        ) : vista === "alertas" ? (
          <CpcAlertsView />
        ) : vista === "pipeline" ? (
          <PipelineView onAnalizarProceso={analizarProceso} />
        ) : vista === "revisar" ? (
          <RevisarView
            key={analisisNonce}
            initialCodigoProceso={codigoAnalisis}
          />
        ) : vista === "aviso" ? (
          <AvisoLegalView />
        ) : (
          <SettingsView />
        )}
      </main>
    </div>
  );
}

export default App;
