# LicitaEC Escritorio

Aplicación de escritorio gratuita para Windows, Linux y macOS que ayuda a
consultar y preparar trabajo sobre contrataciones públicas del Ecuador desde
tu propia computadora.

Está construida con Tauri 2 + React/TypeScript, y guardará sus datos con
SQLite local.

> **Aviso:** este proyecto **no está afiliado al SERCOP ni a la web licitaEC**.
> Es un proyecto independiente y gratuito, sin relación oficial con esas
> instituciones o sitios.

## Datos locales, siempre en tu PC

Todos los datos de la aplicación permanecen en tu computadora:

- No hay cuentas ni servidores propios.
- No se suben tus archivos ni tu información a ningún servidor de este proyecto.
- La base de datos SQLite vivirá localmente en tu equipo.

## Nota clean-room (desarrollo limpio)

Este código se desarrolló desde cero (clean-room), a partir de su propia
especificación. **No copia código del repositorio web licitaEC** — ese
repositorio no tiene licencia, y por eso no se reutilizó ninguno de sus
archivos. El código nuevo de este proyecto se publica bajo la licencia MIT
(ver `LICENSE`).

## Estado del proyecto

- **Fase 1:** completada (pendiente smoke manual con instalador real). Es el
  alcance actual de este repositorio (la base de la aplicación de escritorio).
- **Fase 2:** pendiente. Se abordará en una etapa posterior.

## Instalación (versiones sin firmar)

Las aplicaciones se distribuyen como artefactos de CI sin firma digital de
pago; por eso el sistema operativo puede mostrar advertencias al instalar o
abrirlas. Esto es esperado en esta etapa. Descargá el artefacto de tu sistema
desde las acciones (Actions) del repositorio:

- **Windows:** descargá el instalador `.exe` (NSIS) del artefacto
  `licitaec-escritorio-windows` y ejecutalo. Si aparece SmartScreen
  («Windows protegió tu PC»), elegí **«Más información» → «Ejecutar de todas
  formas»** solo si descargaste la aplicación desde esta fuente oficial.
  Requiere WebView2; el instalador lo descarga si falta en tu equipo.
- **macOS:** descargá el `.dmg` del artefacto `licitaec-escritorio-macos`,
  abrilo y arrastrá la aplicación a **Aplicaciones**. Es un binario
  universal (Intel y Apple Silicon), sin firma ni notarización de Apple:
  la primera vez abrila con clic derecho → **«Abrir»** (o permitila desde
  **Ajustes del Sistema → Privacidad y Seguridad**).
- **Linux:** descargá el artefacto `licitaec-escritorio-ubuntu` y **extraé
  primero el ZIP**: adentro están los archivos del bundle con nombres
  generados automáticamente según la versión y la arquitectura (por ejemplo
  `LicitaEC Escritorio_<versión>_amd64.AppImage` o `..._amd64.deb`;
  sustituí `archivo.AppImage`/`archivo.deb` de estos ejemplos por el nombre
  real del archivo extraído). El AppImage se ejecuta con
  `chmod +x archivo.AppImage` (y lo corrés con doble clic o desde la
  terminal); el paquete `.deb` se instala con
  `sudo apt install ./archivo.deb`. Las dependencias WebKitGTK las resuelve
  el paquete `.deb`.

### Datos locales al desinstalar

La aplicación guarda tus datos (tarjetas, adjuntos y respaldos) en la
carpeta de datos de tu usuario. **Desinstalar la aplicación NO borra tus
datos**: quedan en tu equipo y podés borrarlos manualmente si querés.
Tus respaldos `.zip` se restauran desde **Ajustes** dentro de la aplicación.

## Desarrollo

Requisitos: [Bun](https://bun.sh), y Rust estable >= 1.85 (edition 2024) (con
las herramientas de compilación de tu plataforma: en Windows, Visual Studio
Build Tools con la opción de C++).

```bash
bun install
bun run tauri dev
```

Comprobaciones rápidas:

```bash
bun run build
bun run test
bun run verificar:csp
cargo check --manifest-path src-tauri/Cargo.toml
```

## Licencia

MIT — ver `LICENSE`. Copyright 2026 LicitaEC Escritorio contributors.
