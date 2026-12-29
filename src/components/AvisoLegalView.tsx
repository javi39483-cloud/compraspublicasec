/**
 * Aviso legal / descargo de responsabilidad.
 * Informaci?n clara para reducir riesgo de mal uso o malentendido.
 */
export function AvisoLegalView() {
  return (
    <div className="mx-auto flex w-full max-w-4xl flex-1 flex-col gap-5 px-4 py-6 md:px-8">
      <header>
        <p className="text-xs font-semibold uppercase tracking-[0.18em] text-emerald-800">
          Informaci?n legal
        </p>
        <h2 className="mt-1 text-2xl font-semibold tracking-tight text-slate-900">
          Aviso legal y condiciones de uso
        </h2>
        <p className="mt-2 text-sm leading-relaxed text-slate-600">
          Lee esto antes de usar la aplicaci?n o compartir sus reportes.
        </p>
      </header>

      <section className="rounded-2xl border border-slate-200 bg-white p-5 shadow-sm">
        <h3 className="text-base font-semibold text-slate-900">1. No afiliaci?n oficial</h3>
        <p className="mt-2 text-sm leading-relaxed text-slate-700">
          COMPRASPUBLICASEC es una herramienta independiente de apoyo.{" "}
          <strong>No est? afiliada, patrocinada, avalada ni certificada</strong> por el
          SERCOP, el Gobierno del Ecuador ni por ninguna entidad p?blica. Las marcas y
          nombres de portales oficiales pertenecen a sus respectivos titulares.
        </p>
      </section>

      <section className="rounded-2xl border border-slate-200 bg-white p-5 shadow-sm">
        <h3 className="text-base font-semibold text-slate-900">2. Fuente y naturaleza de los datos</h3>
        <p className="mt-2 text-sm leading-relaxed text-slate-700">
          La informaci?n mostrada proviene de fuentes p?blicas del sistema de contrataci?n
          p?blica (por ejemplo, API de datos abiertos y portales p?blicos del SERCOP /
          compraspublicas.gob.ec). Los datos se presentan <strong>solo con fines informativos
          y de referencia</strong>. Pueden existir retrasos, omisiones, cambios, errores de
          origen o diferencias respecto del registro oficial.
        </p>
      </section>

      <section className="rounded-2xl border border-slate-200 bg-white p-5 shadow-sm">
        <h3 className="text-base font-semibold text-slate-900">3. Sin garant?a; verificaci?n obligatoria</h3>
        <p className="mt-2 text-sm leading-relaxed text-slate-700">
          La aplicaci?n se entrega ?tal cual?, sin garant?as de exactitud, integridad,
          disponibilidad, vigencia o idoneidad para un prop?sito espec?fico.{" "}
          <strong>Antes de tomar decisiones administrativas, contractuales, legales o
          econ?micas, verifica siempre la informaci?n en la fuente oficial</strong> y con
          los documentos del proceso.
        </p>
      </section>

      <section className="rounded-2xl border border-slate-200 bg-white p-5 shadow-sm">
        <h3 className="text-base font-semibold text-slate-900">4. No constituye asesor?a legal</h3>
        <p className="mt-2 text-sm leading-relaxed text-slate-700">
          Los reportes, clasificaciones, alertas y an?lisis generados por la aplicaci?n (incluidos
          los asistidos por IA/OCR) son apoyo t?cnico/referencial y{" "}
          <strong>no constituyen asesor?a legal, financiera, administrativa ni pronunciamiento
          oficial</strong>. Para criterios vinculantes consulta a un profesional competente o a
          la entidad oficial correspondiente.
        </p>
      </section>

      <section className="rounded-2xl border border-slate-200 bg-white p-5 shadow-sm">
        <h3 className="text-base font-semibold text-slate-900">5. Funciones de IA / OCR</h3>
        <p className="mt-2 text-sm leading-relaxed text-slate-700">
          Algunas funciones pueden usar OCR local o modelos de IA configurados por el usuario
          para extraer o resumir informaci?n. <strong>La IA puede equivocarse, omitir datos o
          generar conclusiones incorrectas</strong>. Todo resultado generado por IA/OCR debe
          revisarse contra el documento original y la fuente oficial antes de usarse.
        </p>
      </section>

      <section className="rounded-2xl border border-slate-200 bg-white p-5 shadow-sm">
        <h3 className="text-base font-semibold text-slate-900">6. Uso responsable</h3>
        <ul className="mt-2 list-disc space-y-1 pl-5 text-sm leading-relaxed text-slate-700">
          <li>Usa la herramienta de forma l?cita y respetando los t?rminos/condiciones de los portales de origen.</li>
          <li>No uses la aplicaci?n para sobrecargar, interferir o acceder indebidamente a servicios de terceros.</li>
          <li>No presentes capturas/reportes como documentos oficiales emitidos por el Estado.</li>
          <li>Eres responsable del uso que des a la informaci?n y de los reportes que compartas.</li>
          <li>Respeta los l?mites y la disponibilidad de las fuentes p?blicas consultadas.</li>
        </ul>
      </section>

      <section className="rounded-2xl border border-slate-200 bg-white p-5 shadow-sm">
        <h3 className="text-base font-semibold text-slate-900">7. Privacidad y datos locales</h3>
        <p className="mt-2 text-sm leading-relaxed text-slate-700">
          La configuraci?n y datos de trabajo se guardan localmente en tu equipo/dispositivo
          (seg?n la versi?n). Las consultas se realizan a los servicios p?blicos que el usuario
          solicita consultar para obtener la informaci?n. Si configuras un servicio de IA externo,
          los datos que env?es a ese servicio quedar?n sujetos a sus propios t?rminos y pol?ticas.
        </p>
      </section>

      <section className="rounded-2xl border border-slate-200 bg-white p-5 shadow-sm">
        <h3 className="text-base font-semibold text-slate-900">8. Limitaci?n de responsabilidad</h3>
        <p className="mt-2 text-sm leading-relaxed text-slate-700">
          En la medida permitida por la ley aplicable, el autor/desarrollador no se hace responsable
          por da?os directos o indirectos, p?rdidas, decisiones, reclamos o perjuicios derivados del
          uso, imposibilidad de uso o confianza en la informaci?n/reportes generados por la aplicaci?n.
          El usuario asume la responsabilidad de validar la informaci?n antes de usarla.
        </p>
      </section>

      <section className="rounded-2xl border border-slate-200 bg-white p-5 shadow-sm">
        <h3 className="text-base font-semibold text-slate-900">9. Datos personales y sensibles</h3>
        <p className="mt-2 text-sm leading-relaxed text-slate-700">
          Evita cargar o enviar datos personales sensibles a servicios externos (incluidos servicios de IA)
          si no tienes base legal y autorizaci?n para hacerlo. Cuando uses la funci?n de IA, revisa qu?
          informaci?n se env?a y aplica las pol?ticas de tu organizaci?n y la normativa vigente.
        </p>
      </section>

      <section className="rounded-2xl border border-amber-200 bg-amber-50 p-5 shadow-sm">
        <h3 className="text-base font-semibold text-amber-900">Nota importante</h3>
        <p className="mt-2 text-sm leading-relaxed text-amber-900">
          Este aviso es informativo y general para el uso de la herramienta. No reemplaza
          asesor?a legal profesional. Para cobertura legal espec?fica de tu organizaci?n o
          caso, consulta con un abogado en Ecuador.
        </p>
        <p className="mt-2 text-xs text-amber-800">Versi?n del aviso: 2026-12-28.</p>
      </section>
    </div>
  );
}
