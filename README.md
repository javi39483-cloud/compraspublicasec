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

- **Fase 1:** en progreso. Es el alcance actual de este repositorio
  (la base de la aplicación de escritorio).
- **Fase 2:** pendiente. Se abordará en una etapa posterior.

## Instalación (versiones sin firmar)

Las versiones distribuidas actualmente **no están firmadas digitalmente**,
por lo que el sistema operativo puede mostrar advertencias al instalar o
abrir la aplicación. Esto es esperado en esta etapa:

- **Windows:** puede aparecer la pantalla de SmartScreen («Windows protegió
  tu PC»). Elegí **«Más información» → «Ejecutar de todas formas»** solo si
  descargaste la aplicación desde esta fuente oficial.
- **macOS:** puede aparecer el mensaje de que la aplicación no puede abrirse
  porque proviene de un desarrollador no identificado. Podés abrirla con
  clic derecho → **«Abrir»**, o permitirla desde **Ajustes del Sistema →
  Privacidad y Seguridad**.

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
cargo check --manifest-path src-tauri/Cargo.toml
```

## Licencia

MIT — ver `LICENSE`. Copyright 2026 LicitaEC Escritorio contributors.
