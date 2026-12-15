# COMPRASPUBLICASEC — diseño (app gratuita, multiplataforma)

- Fecha: 2026-12-15
- Estado: aprobada por el usuario en brainstorming (Parte 1 corregida y Parte 2)
- Nombre: "COMPRASPUBLICASEC" (renombrada desde el nombre provisional "LicitaEC Escritorio" el 2026-12-15; verificar marca/disponibilidad antes de distribuir)

## 1. Contexto verificado

El repo https://github.com/luisalfredorojas/licitaEC es una SaaS web en Next.js 15
para que empresas ecuatorianas encuentren y gestionen contratos públicos del SERCOP.
Verificado por inspección (clon scratch + lectura directa):

- Planes pagos de venta: $29 / $79 / $199 por mes (`CLAUDE.md` del repo, `src/lib/plan-guard.ts`).
- API pública sin clave en el código:
  - `GET https://datosabiertos.compraspublicas.gob.ec/PLATAFORMA/api/search_ocds`
    (params `year`, `page`, `search`, `buyer`, `supplier`) — `src/lib/sercop-client.ts:9-46`.
  - `GET .../api/record?ocid=` — `src/lib/sercop-client.ts:48-67`.
  - Formato OCDS. En vivo, el scout recibió HTTP 429 (rate-limit): hay que respetar backoff y caché.
- El repo **no tiene licencia**: sin archivo LICENSE, `"private": true` y sin campo
  `license` en `package.json`, `license: null` en la API de GitHub. Por defecto:
  todos los derechos reservados.
- Funciones de la web: explorador de contratos, detalle, dashboard, pipeline Kanban,
  alertas por CPC, documentos (upload web), configuración, push y Stripe.
  Parte está stub/vacía o desincronizada con el schema Prisma (workers, analytics, pricing).
- Regla de dominio: Ínfima Cuantía (DIRECT) no genera alertas preventivas, solo histórico.

El usuario no conoce al autor del repo y no tiene permiso verificado.

## 2. Decisiones tomadas (brainstorming)

1. **Clean-room:** app nueva con código propio. No se copia el repo sin licencia.
   Se reutilizan solo hechos públicos: la API abierta del SERCOP, el formato OCDS
   público y la idea funcional (buscar, alertar por CPC, pipeline). Esto no es asesoría
   legal; si aparece permiso del autor, se reevalúa.
2. **Para compartir gratis:** sin cuenta, sin login, sin planes, sin servidor propio.
3. **Plataformas:** Windows, Linux y macOS.
4. **Tecnología:** Tauri 2 (Rust) + React/TypeScript + SQLite local.
5. **Alcance por fases:**
   - Fase 1: buscar/ver contratos SERCOP, alertas locales por CPC, pipeline Kanban, adjuntos locales.
   - Fase 2: revisión de documentos de fase preparatoria contra base legal versionada,
     con reglas + búsqueda, e IA local opcional (Qwen).
6. **Pantalla principal:** barra lateral (A) con tabla; detalle lado a lado (B) al hacer clic.

## 3. Usuarios

- Proveedores/personas que buscan oportunidades SERCOP según sus CPC.
- Personal de compras públicas que prepara documentos de la fase preparatoria y quiere
  detectar posibles errores antes de publicar.

## 4. Fase 1 — Núcleo

### 4.1 Buscar contratos
- Conexión directa del equipo del usuario a `search_ocds` (sin intermediario nuestro).
- Parámetros oficiales: `year` (obligatorio), `page`, `search`, `buyer`, `supplier`.
- Filtros extra de interfaz (método, provincia, estado, "solo mis CPC", orden) se aplican
  en cliente sobre los campos OCDS disponibles y solo sobre el conjunto descargado de páginas;
  nunca se asume que el endpoint los acepta ni que el filtrado sea global si la API no lo soporta.
  Antes de fijar el parser, la implementación debe capturar payloads reales (cuando no haya 429)
  y registrar qué campos existen. El filtro "solo mis CPC" necesita códigos CPC del ítem/proceso:
  si la lista no los trae, se resuelve pidiendo el `record` del detalle y cacheándolo.
- Caché en disco (TTL corto, p. ej. 5 min como el repo) y reintentos con backoff exponencial
  ante 429/red. Si falla, se muestra lo último guardado con aviso "sin conexión".

### 4.2 Detalle
- `record?ocid=`: resumen del proceso, entidad contratante (RUC), método, estado, montos USD,
  ítems (descripción, CPC si existe, cantidad, precio), fechas y cuenta regresiva de cierre,
  línea de tiempo de hitos, enlace oficial a `compraspublicas.gob.ec`.
- Acciones: "Guardar en pipeline", "Ver en SERCOP", imprimir/guardar resumen (PDF local).

### 4.3 Mis CPC y alertas locales
- Catálogo CPC editable por el usuario (5 dígitos = categoría cubre 9 dígitos hijas por prefijo;
  9 dígitos = exacto). La semilla de códigos debe salir de una fuente oficial pública
  verificada en implementación, no copiada del repo sin licencia.
- Revisión de novedades: al abrir la app y botón manual; intervalo automático opcional
  >= 30 min solo con la app abierta, siempre con caché y backoff ante 429.
- Alertas guardadas localmente (SQLite), marcar leída/todas, notificación del sistema operativo.
- **Exclusión dura:** métodos DIRECT / Ínfima Cuantía nunca generan alerta; solo se pueden
  ver en búsqueda histórica.

### 4.4 Pipeline
- Kanban local con columnas: Interesado, Preparando, Enviada, Ganado, Perdido.
- Cada tarjeta: proceso enlazado, monto, notas, responsable (texto libre), adjuntos locales.
- Arrastrar entre columnas; todo persiste en SQLite/archivos locales. Sin sincronización.

### 4.5 Datos locales
- SQLite + carpeta de documentos por contrato, en el directorio de datos estándar del SO.
- Respaldo manual: exportar ZIP (BD + documentos) e importar/restaurar. Nada sale a la nube.

## 5. Fase 2 — Revisión de documentos

### 5.1 Tipos y formatos
- Tipos: pliegos, informe de necesidad, estudio de mercado, APUs, certificación de catálogo electrónico.
- Formatos: PDF, DOCX, XLSX. Tamaño máximo configurable (por defecto 25 MB por archivo).
- Extracción de texto local. PDF escaneado sin texto: se avisa "sin texto extraíble"
  (OCR queda fuera de alcance; se podría agregar luego como módulo opcional).

### 5.2 Base de datos legal (corpus)
- Origen híbrido aprobado: (a) semilla recopilada de fuentes oficiales públicas
  (ley y reformas, reglamento, pronunciamientos del SERCOP) en el momento de construir,
  y (b) documentos que el propio usuario agregue en su PC (marcados "local, sin verificar").
- Cada documento/pasaje registra: título, tipo de norma, fuente (URL oficial o "local"),
  fecha de publicación, vigencia desde/hasta, estado (vigente/derogada/sin verificar),
  fecha de obtención. La revisión solo usa como "vigente" lo marcado vigente a la fecha del análisis.
- La app indica "Base legal recopilada al <fecha>"; no promete estar siempre actualizada
  sola: la actualización es recopilar de nuevo fuentes oficiales o agregar documentos del usuario.

### 5.3 Chequeo de errores (sin IA)
- Reglas deterministas por tipo de documento, construidas desde artículos reales del corpus
  (cada regla cita norma + artículo + fecha). Prohibido hardcodear umbrales legales de memoria:
  todo umbral/plazo/campo obligatorio sale del corpus citado.
- Ejemplos de familias de chequeo (a concretar regla por regla contra el corpus):
  secciones/campos presentes o ausentes; consistencia de fechas y plazos;
  consistencia de montos entre estudio de mercado y APUs; vigencia de la certificación
  de catálogo electrónico; referencias a normas derogadas o no vigentes.
- Cada hallazgo: severidad, fragmento del documento, explicación breve, cita legal.
  Se presenta como **"posible error / observación"**, nunca como certeza legal.
- Exportar informe de revisión (HTML/PDF local) por documento.

### 5.4 IA local opcional (Qwen)
- Verificado en Hugging Face (API pública): no existe un "Qwen 4" estable con ese nombre.
  Opciones gratis Apache-2.0 adecuadas: **Qwen3.5-4B** y **Qwen3-4B-Instruct-2507**
  (en formato GGUF cuantizado para ejecución local).
- La IA **no** va dentro del instalador: el usuario descarga el modelo del repo oficial
  (también puede si su PC no alcanza: no se instala nada).
- Ejecución vía Ollama o llama.cpp local detectado por la app. Requisitos orientativos:
  varios GB de disco y RAM suficiente; en equipos modestos será lenta o inviable, por eso es opcional.
- Modo de uso tipo RAG: se le dan el fragmento del documento y pasajes reales del corpus;
  debe responder con citas a esos pasajes (IDs). Toda salida sin cita válida se etiqueta
  "sin cita verificada" y no entra en la lista de hallazgos confirmados.
- Privacidad: documentos y corpus nunca salen de la PC. Sin claves ni APIs de pago en la app.
- Sin IA instalada, Fase 2 funciona igual con reglas + búsqueda.

## 6. Arquitectura

```
┌──────────────── Tauri 2 (escritorio) ─────────────────┐
│ Frontend React/TS (Tailwind) — pantallas A+B          │
│   Buscar · Detalle · Mis CPC/alertas · Pipeline       │
│   Documentos · Base legal · Ajustes                   │
└───────────────┬───────────────────────────────────────┘
                │ comandos Tauri (sin HTTP propio)
┌───────────────▼───────────────────────────────────────┐
│ Backend Rust                                            │
│  · Cliente SERCOP (reqwest): timeout, caché, backoff  │
│  · SQLite local (procesos, CPC, alertas, pipeline)    │
│  · Archivos locales (adjuntos, documentos, corpus)    │
│  · Extractor PDF/DOCX/XLSX + índice de texto (FTS)    │
│  · Motor de reglas + búsqueda en corpus versionado    │
│  · Adaptador IA local (Ollama/llama.cpp) si existe    │
└────────────────────────────────────────────────────────┘
        │ HTTPS público, sin clave            │ solo localhost
        ▼                                     ▼
  API SERCOP datos abiertos            Ollama / llama.cpp (opcional)
```

- Sin NextAuth, Postgres, Redis, Supabase, Resend, Stripe ni VAPID: todo eso era el SaaS pago.
- Nunca empaquetar secretos: no hay claves en la app distribuida.
- Instaladores por SO generados con Tauri bundler. Sin firma de pago: Windows/macOS pueden
  mostrar avisos de "editor desconocido"; se documenta en la guía de instalación.

## 7. Dirección visual y estados

- Dirección: **"Tablero técnico de contratación pública"** — institucional y sobrio,
  tabla primero, contraste alto, tipografía legible, verde oscuro institucional de acento,
  español, USD, provincias de Ecuador. Sin decoración que compita con los datos.
- Matriz de estados por pantalla (obligatoria):
  - Primera vez: sin CPC / sin pipeline / sin documentos → mensaje claro + botón de acción.
  - Cargando: skeleton/indicador; nunca pantalla en blanco.
  - Sin internet o 429: banner "mostrando datos guardados de <hora>" + reintentar.
  - Lista vacía por filtros: decirlo y ofrecer limpiar filtros.
  - Detalle no disponible: error con reintentar y enlace oficial.
  - Documento sin texto extraíble: aviso específico, sin inventar contenido.
  - IA no instalada/lenta: las reglas igual entregan resultado; la IA se marca como no disponible.

## 8. Errores, seguridad y privacidad

- Errores explícitos y recuperables; nunca silenciar fallos (sin `any`, tipos estrictos).
- Validar tipo/tamaño de archivos subidos; nombres de ruta seguros; consultas SQL parametrizadas.
- Solo HTTPS hacia SERCOP; IA solo por localhost; documentos siempre locales.
- Cumplir términos/rate-limit de `datosabiertos.compraspublicas.gob.ec`: verificar sus
  condiciones antes de distribuir masivamente y respetar 429 con backoff.

## 9. Pruebas

- Unitarias: matching CPC 5→9, exclusión Ínfima Cuantía, parser OCDS con fixtures reales capturados,
  reglas de documentos con archivos sintéticos por tipo.
- Integración: comandos Tauri sobre SQLite temporal; extractor PDF/DOCX/XLSX de ejemplo;
  adaptador IA con un servidor simulado (mock) — nunca el modelo real en CI.
- Manual por SO: instalador, búsqueda, pipeline, revisión de un documento y respaldo ZIP
  en Windows, Linux y macOS.

## 10. Fuera de alcance

- Copiar código del repo licitaEC; cuentas multiusuario; pagos; correo/push en la nube.
- Sincronización entre PCs; app móvil; OCR en Fase 2; IA en la nube; scraping (solo API oficial).
- Asesoría legal: la app entrega observaciones citadas, no dictámenes.

## 11. Criterios de éxito

- Un usuario nuevo instala gratis en su SO, busca un proceso real del año en curso,
  guarda su CPC, recibe una alerta local, mueve el proceso en el pipeline y respalda todo en ZIP.
- En Fase 2: sube un pliego/informe/estudio/APU/certificación de ejemplo y obtiene
  observaciones con cita legal fechada; con Qwen local instalado, además recibe explicaciones citadas.
- Cero servicios pagos y cero claves requeridas para usar las funciones núcleo.

## 12. Verificaciones pendientes al implementar (no bloquean este diseño)

1. Payload real y campos de `search_ocds`/`record` cuando no haya 429; condiciones de uso de la API.
2. Fuente oficial pública del catálogo CPC y de la semilla legal (ley, reglamento, pronunciamientos)
   con sus fechas de vigencia a la fecha de construcción.
3. GGUF recomendado de Qwen3.5-4B / Qwen3-4B-Instruct-2507 y su consumo en hardware modesto.
4. Firma/distribución: avisos de SmartScreen/Gatekeeper sin firma paga y texto de ayuda.
