# Registro de trabajo y lecciones (no repetir errores)

Fecha: 2026-12-29. Repo: compraspublicasec (Tauri/React). Rama: main.

## Qué se corrigió
- **PAC ejecutado (faltaban procesos / ínfimas variaban):**
  - Causa: se cortaba al primer término (RUC/nombre) que devolvía algo (RUC podía traer parcial) y se perdían procesos. Además el orden de entidades/ítems venía de `HashMap` sin desempate y las variantes NIC (SOCE) fallaban en silencio sin reintento → conteo/orden no determinista.
  - Fix (`src-tauri/src/pac.rs`): no cortar por término; probar RUC + nombre + nombre-sin-espacios y **deduplicar por `ocid` antes** de pedir detalle. Desempate estable (código/descripcion/ente/ruc). Reintento 1x por variante NIC; ordenar necesidades antes de agrupar.
  - Búsqueda por término: comprador + búsqueda libre; libre solo si comprador no trajo nada (ahorro); filtro de entidad solo en búsqueda libre.
- **Buscar inflaba páginas ("36 páginas")**: `sercop.rs` sumaba totales por variante acento/espacio; se cambió a **máximo** de total/páginas.
- **Objeto largo vs código**: cuando el título es código (SIE/CE/ocds) mostrar el objeto/`productos[0]` (`src/lib/format.ts` `tituloProcesoVisible` + fallback en PAC/Search/Infimas/ContractDetail).
- **Móvil "sale uno a la vez"**: tarjetas en móvil + tabla en desktop (Buscar y Catálogo). Paginación muestra `Pagina X de Y (N resultados en esta busqueda)`. Nota: SERCOP entrega 10/página (API fija); no se fusionaron 2 páginas por vista para no romper auto-relleno por estado.
- **Autocompletado entes lento**: caché en memoria (TTL 120s, 200 entradas) en `resolver_entidad_ce` (`src-tauri/src/catalogo.rs`).
- **Aviso legal**: `src/components/AvisoLegalView.tsx` (no afiliación, fuente pública, sin garantía, no asesoría, IA/OCR puede errar, uso responsable, datos locales, limitación de responsabilidad, datos sensibles, versión 2026-12-28).
- **OCR captcha**: `src-tauri/src/captcha_ocr.rs` + recursos `src-tauri/resources/ocr/common.onnx` y `charset_beta.json`.

## iOS (no viable desde Windows)
- Tauri CLI 2.13.1 en Windows **no expone** subcomando `ios`. Build iOS requiere macOS + Xcode + targets Rust iOS + `tauri ios init` + cuenta Apple (Developer 99 USD/año para IPA/TestFlight). 
- Se agregó workflow base `.github/workflows/build-ios.yml` (macos-latest) y se disparó una corrida; la firma/IPA requiere certificados/perfiles.
- `zsign` v1.1.3 instalado en Windows (`C:\Users\Compras Publicas\AppData\Local\zsign\extracted\zsign.exe`) para firmar IPA **solo si** se tiene IPA + `.mobileprovision` + `.p12` de Apple Developer (y clave). El `.p12` personal probado no sirve para iOS.

## Errores operativos a no repetir
- PowerShell: `bun run build` / `tauri build` pueden devolver exit code 1 aunque termine OK; confirmar por la línea "Finished/built". Para commit no usar here-doc `<<EOF` en PowerShell (usar `-m`).
- `git push`: la rama es **`main`** (no `master`). 
- No commitear binarios/temporales: `*.exe`, `*.apk`, `*.apk.idsig`, `testlog.txt`, `COMPRASPUBLICASEC_viejo*.exe`, `TRABAJO_AGENTE_*.md`.
- `common.onnx` pesa ~54 MB (>50 MB warning GitHub, <100 MB permitido) — se subió; valorar Git LFS si crece.
- Al copiar exe sobre uno abierto: renombrar a `COMPRASPUBLICASEC_viejoN.exe` y luego copiar.
- Antes de afirmar "pasa": correr el chequeo más estrecho y reportar números reales (aquí: `cargo check` OK; `cargo test --release --lib -- pac::tests catalogo::tests` = 26 passed, 0 failed, 2 ignored; `npx tsc --noEmit` OK).

## Limpieza de espacio (seguro regenerar)
- Se puede borrar `src-tauri/target/` (~20.8 GB, se regenera al compilar), `node_modules/` (reinstalar con `bun install`), `.context/` (respaldos locales), `ocr/` duplicado en raíz, `dist/`.
- NO borrar `src/`, `src-tauri/src/`, `src-tauri/resources/`, `src-tauri/gen/android/`, ni los entregables que uses.
