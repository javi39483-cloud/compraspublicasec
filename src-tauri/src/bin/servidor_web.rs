//! Servidor HTTP local para la versión web de COMPRASPUBLICASEC.
//!
//! Espeja TODOS los comandos de la app como `POST /api/{comando}` con body
//! JSON (y `GET /api/{comando}?args={json}` histórico), más CORS abierto
//! para el frontend de Vite. Replica los cuerpos cortos de `commands.rs`
//! sobre el mismo store/cliente/app_data (los comandos Tauri reciben
//! `State`/`AppHandle`/`Channel`, no construibles fuera de Tauri), con las
//! adaptaciones web de: PAC sin progreso en vivo (el `Channel` no viaja
//! en JSON; el resultado completo sí vuelve), `open_attachment` con la
//! aplicación del sistema operativo del propio proceso, y `reiniciar_app`
//! aplicando el respaldo pendiente y relanzando este binario.
//! Sirve además el frontend compilado (`dist/`) si existe. Se compila con
//! la feature `servidor-web`:
//! `cargo run --features servidor-web --bin servidor_web`.
//!
//! Variables de entorno: `COMPRAS_DATA` (carpeta de datos, por defecto
//! `datos-web`), `COMPRAS_DIRECCION` (por defecto `127.0.0.1:8787`) y
//! `COMPRAS_WEB_DIR` (carpeta del frontend compilado, por defecto `dist`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tower_http::cors::CorsLayer;

use compraspublicasec_lib::alerts::{
    self, ConfigRevision, SETTING_INTERVALO, SETTING_MAX_PAGINAS, SETTING_ULTIMA,
};
use compraspublicasec_lib::analisis::{self, DestinoAnalisis, DocumentoCotejo, IaRemotaConfig};
use compraspublicasec_lib::backup;
use compraspublicasec_lib::catalogo::{self, BusquedaOrdenesCe};
use compraspublicasec_lib::commands::{
    self, error_sercop_para_frontend, error_store_para_frontend, CommandError,
};
use compraspublicasec_lib::explorador;
use compraspublicasec_lib::pac::{self, BusquedaPacEjecutado};
use compraspublicasec_lib::sercop::{SearchParams, SercopClient};
use compraspublicasec_lib::soce::{self, BusquedaInfimaSoce, BusquedaNecesidadSoce};
use compraspublicasec_lib::store::{NuevoFavorite, Store, StoreError};

/// Estado compartido del servidor: cliente SERCOP, store local (el mismo
/// `Arc` que usa el cliente), carpeta de datos e interfaz compilada.
struct Estado {
    client: Arc<SercopClient>,
    store: Arc<Mutex<Store>>,
    app_data: PathBuf,
    web_dir: Option<PathBuf>,
}

type ErrorWeb = (StatusCode, Json<CommandError>);

fn error(codigo: &str, mensaje: &str) -> ErrorWeb {
    (
        StatusCode::BAD_REQUEST,
        Json(CommandError {
            codigo: codigo.to_string(),
            mensaje: mensaje.to_string(),
        }),
    )
}

/// Mapea el código estable del `CommandError` al status HTTP equivalente.
fn con_error(e: CommandError) -> ErrorWeb {
    let status = match e.codigo.as_str() {
        "NOT_FOUND" => StatusCode::NOT_FOUND,
        "RATE_LIMIT" => StatusCode::TOO_MANY_REQUESTS,
        "OFFLINE" | "HTTP_ERROR" | "INVALID_RESPONSE" => StatusCode::BAD_GATEWAY,
        _ => StatusCode::BAD_REQUEST,
    };
    (status, Json(e))
}

fn json<T: serde::Serialize>(valor: T) -> Result<Json<Value>, ErrorWeb> {
    serde_json::to_value(valor)
        .map(Json)
        .map_err(|_| error("SERIALIZE", "No se pudo serializar la respuesta."))
}

/// Ejecuta `f` con el store bajo un lock breve (igual que `con_store`).
fn con_store<T>(
    estado: &Estado,
    f: impl FnOnce(&Store) -> Result<T, StoreError>,
) -> Result<T, ErrorWeb> {
    let store = estado.store.lock().unwrap_or_else(|e| e.into_inner());
    f(&store).map_err(|e| con_error(error_store_para_frontend(e)))
}

/// Busca un argumento por su nombre snake_case o camelCase (Tauri convierte
/// camelCase→snake_case solo; el JSON web trae lo que envió `api.ts`).
fn arg<'a>(args: &'a Value, snake: &str, camel: &str) -> &'a Value {
    match args.get(snake) {
        Some(v) if !v.is_null() => v,
        _ => &args[camel],
    }
}

fn txt(args: &Value, snake: &str, camel: &str) -> String {
    arg(args, snake, camel).as_str().unwrap_or("").to_string()
}

fn txt_opt(args: &Value, snake: &str, camel: &str) -> Option<String> {
    arg(args, snake, camel).as_str().map(str::to_string)
}

fn num_i64(args: &Value, snake: &str, camel: &str) -> i64 {
    arg(args, snake, camel).as_i64().unwrap_or(0)
}

fn num_f64_opt(args: &Value, snake: &str, camel: &str) -> Option<f64> {
    arg(args, snake, camel).as_f64()
}

fn u32_opt(args: &Value, snake: &str, camel: &str) -> Option<u32> {
    arg(args, snake, camel).as_u64().map(|n| n as u32)
}

fn vec_str(args: &Value, snake: &str, camel: &str) -> Vec<String> {
    serde_json::from_value(arg(args, snake, camel).clone()).unwrap_or_default()
}

fn de<T: DeserializeOwned>(valor: &Value, mensaje: &str) -> Result<T, ErrorWeb> {
    serde_json::from_value(valor.clone()).map_err(|_| error("PARAMS", mensaje))
}

fn ia_remota(args: &Value) -> Result<Option<IaRemotaConfig>, ErrorWeb> {
    de::<Option<IaRemotaConfig>>(
        arg(args, "ia_remota", "iaRemota"),
        "Configuración de IA inválida.",
    )
}

fn parse_u32_leniente(valor: Option<String>) -> Option<u32> {
    valor.and_then(|v| v.trim().parse::<u32>().ok())
}

/// Ajustes de revisión vigentes (espejo de `settings_actuales`).
fn settings_actuales_web(estado: &Estado) -> Result<(u32, u32, Option<String>), ErrorWeb> {
    let (max_crudo, intervalo_crudo, ultima) = con_store(estado, |s| {
        Ok((
            s.get_setting(SETTING_MAX_PAGINAS)?,
            s.get_setting(SETTING_INTERVALO)?,
            s.get_setting(SETTING_ULTIMA)?,
        ))
    })?;
    let cfg = alerts::acotar_config(
        parse_u32_leniente(max_crudo),
        parse_u32_leniente(intervalo_crudo),
    );
    Ok((cfg.max_paginas, cfg.intervalo_minutos, ultima))
}

fn settings_json(estado: &Estado) -> Result<Json<Value>, ErrorWeb> {
    let (max_paginas, intervalo_minutos, ultima_revision) = settings_actuales_web(estado)?;
    json(serde_json::json!({
        "max_paginas": max_paginas,
        "intervalo_minutos": intervalo_minutos,
        "ultima_revision": ultima_revision,
    }))
}

/// Suma los tamaños de archivos regulares bajo `app_data/attachments/`
/// (espejo de `tamano_adjuntos`: iterativo, sin seguir symlinks).
fn tamano_adjuntos_web(app_data: &Path) -> u64 {
    let raiz = app_data.join("attachments");
    let mut total: u64 = 0;
    let mut visitadas: usize = 0;
    let mut pila: Vec<PathBuf> = vec![raiz];
    while let Some(dir) = pila.pop() {
        let Ok(entradas) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entrada in entradas.flatten() {
            visitadas += 1;
            if visitadas > 100_000 {
                return total;
            }
            let ruta = entrada.path();
            let Ok(meta) = std::fs::symlink_metadata(&ruta) else {
                continue;
            };
            let tipo = meta.file_type();
            if tipo.is_dir() {
                pila.push(ruta);
            } else if tipo.is_file() {
                total += meta.len();
            }
        }
    }
    total
}

async fn salud() -> &'static str {
    "ok"
}

/// Espejo de `invoke`: `POST /api/{comando}` (body JSON) o el GET histórico.
async fn comando(
    AxumPath(nombre): AxumPath<String>,
    State(estado): State<Arc<Estado>>,
    Query(q): Query<HashMap<String, String>>,
    body: Option<Json<Value>>,
) -> Result<Json<Value>, ErrorWeb> {
    let args: Value = body
        .map(|b| b.0)
        .filter(|v| !v.is_null())
        .or_else(|| {
            q.get("args")
                .and_then(|s| serde_json::from_str(s).ok())
        })
        .unwrap_or(Value::Null);

    match nombre.as_str() {
        // --- Búsqueda SERCOP/SOCE (red) ---
        "search_processes" => {
            let params: SearchParams =
                de(&args["params"], "Parámetros de búsqueda inválidos.")?;
            let outcome = estado
                .client
                .search(&params)
                .await
                .map_err(|e| con_error(error_sercop_para_frontend(e)))?;
            json(outcome)
        }
        "get_process" => {
            let ocid = txt(&args, "ocid", "ocid");
            if ocid.is_empty() {
                return Err(error("PARAMS", "Falta el código del proceso."));
            }
            let outcome = estado
                .client
                .record(&ocid)
                .await
                .map_err(|e| con_error(error_sercop_para_frontend(e)))?;
            json(outcome)
        }
        "buscar_necesidades_soce" => {
            let consulta: BusquedaNecesidadSoce =
                de(&args["consulta"], "Consulta inválida.")?;
            json(
                soce::buscar_necesidades(&consulta)
                    .await
                    .map_err(con_error)?,
            )
        }
        "buscar_infimas_soce" => {
            let consulta: BusquedaInfimaSoce = de(&args["consulta"], "Consulta inválida.")?;
            json(
                soce::buscar_infimas_soce(&consulta)
                    .await
                    .map_err(con_error)?,
            )
        }
        "documentos_necesidad" => {
            let url = txt(&args, "url", "url");
            json(soce::documentos_necesidad(&url).await.map_err(con_error)?)
        }
        "documentos_proceso" => {
            let codigo = txt(&args, "codigo", "codigo");
            json(soce::documentos_soce(&codigo).await.map_err(con_error)?)
        }
        "preguntas_respuestas" => {
            let codigo = txt(&args, "codigo", "codigo");
            json(
                soce::preguntas_respuestas(&codigo)
                    .await
                    .map_err(con_error)?,
            )
        }
        "url_soce_directa" => {
            let codigo = txt(&args, "codigo", "codigo");
            json(soce::url_soce_directa(&codigo).await.map_err(con_error)?)
        }
        "productos_soce" => {
            let codigo = txt(&args, "codigo", "codigo");
            json(soce::productos_soce(&codigo).await.map_err(con_error)?)
        }
        "ficha_soce" => {
            let codigo = txt(&args, "codigo", "codigo");
            json(soce::ficha_soce(&codigo).await.map_err(con_error)?)
        }
        "previsualizar_documento" => {
            let url = txt(&args, "url", "url");
            let nombre = txt(&args, "nombre", "nombre");
            json(
                soce::previsualizar_documento(&url, &nombre)
                    .await
                    .map_err(con_error)?,
            )
        }
        "consultar_proveedor_sri" => {
            let ruc = txt(&args, "ruc", "ruc");
            json(commands::consultar_proveedor_sri(ruc).await.map_err(con_error)?)
        }
        // PAC ejecutado: sin progreso en vivo en web (el Channel no viaja
        // en JSON); el resultado completo sí se devuelve.
        "buscar_pac_ejecutado_por_ente" => {
            let consulta: BusquedaPacEjecutado =
                de(&args["consulta"], "Consulta del PAC inválida.")?;
            let respuesta = pac::buscar_pac_ejecutado_por_ente(
                &estado.client,
                &consulta,
                10,
                |_ev| {},
            )
            .await
            .map_err(|_| {
                error(
                    "PAC_ERROR",
                    "No se pudo obtener el PAC ejecutado del SERCOP. Inténtalo de nuevo.",
                )
            })?;
            json(respuesta)
        }
        // --- CPC y alertas (store) ---
        "list_cpcs" => con_store(&estado, |s| s.list_cpcs()).and_then(json),
        "add_cpc" => {
            let limpio = commands::validar_cpc(&txt(&args, "cpc", "cpc")).map_err(con_error)?;
            con_store(&estado, |s| s.add_cpc(&limpio)).and_then(json)
        }
        "remove_cpc" => {
            let cpc = txt(&args, "cpc", "cpc");
            con_store(&estado, |s| s.remove_cpc(&cpc)).and_then(json)
        }
        "list_alerts" => con_store(&estado, |s| s.list_alerts()).and_then(json),
        "mark_alert_read" => {
            let id = num_i64(&args, "id", "id");
            con_store(&estado, |s| s.mark_alert_read(id)).and_then(json)
        }
        "mark_all_alerts_read" => {
            con_store(&estado, |s| s.mark_all_alerts_read()).and_then(json)
        }
        "check_alerts" => {
            let (max_paginas, intervalo_minutos, _) = settings_actuales_web(&estado)?;
            let cfg = ConfigRevision {
                max_paginas,
                intervalo_minutos,
            };
            json(
                alerts::revisar_novedades(
                    &estado.client,
                    &estado.store,
                    &cfg,
                    chrono::Utc::now(),
                )
                .await
                .map_err(|e| con_error(error_store_para_frontend(e)))?,
            )
        }
        "get_cpc_settings" => settings_json(&estado),
        "set_cpc_settings" => {
            let (act_max, act_int, _) = settings_actuales_web(&estado)?;
            let cfg = alerts::acotar_config(
                Some(u32_opt(&args, "max_paginas", "maxPaginas").unwrap_or(act_max)),
                Some(u32_opt(&args, "intervalo_minutos", "intervaloMinutos").unwrap_or(act_int)),
            );
            con_store(&estado, |s| {
                s.set_setting(SETTING_MAX_PAGINAS, &cfg.max_paginas.to_string())?;
                s.set_setting(SETTING_INTERVALO, &cfg.intervalo_minutos.to_string())
            })?;
            settings_json(&estado)
        }
        // --- Pipeline (store) ---
        "create_card" => {
            let monto = commands::validar_monto(num_f64_opt(&args, "monto_usd", "montoUsd"))
                .map_err(con_error)?;
            let ocid = txt(&args, "ocid", "ocid");
            let titulo = txt(&args, "titulo", "titulo");
            let columna = txt(&args, "columna", "columna");
            let notas = txt(&args, "notas", "notas");
            let responsable = txt(&args, "responsable", "responsable");
            let store = estado.store.lock().unwrap_or_else(|e| e.into_inner());
            let existentes = store
                .list_cards()
                .map_err(|e| con_error(error_store_para_frontend(e)))?;
            if commands::contiene_ocid(&existentes, &ocid) {
                return Err(error(
                    "DUPLICATE_CARD",
                    "Este proceso ya está en tu pipeline.",
                ));
            }
            json(
                store
                    .create_card(&ocid, &titulo, monto, &columna, &notas, &responsable)
                    .map_err(|e| con_error(error_store_para_frontend(e)))?,
            )
        }
        "update_card" => {
            let monto = commands::validar_monto(num_f64_opt(&args, "monto_usd", "montoUsd"))
                .map_err(con_error)?;
            let id = num_i64(&args, "id", "id");
            let titulo = txt(&args, "titulo", "titulo");
            let columna = txt(&args, "columna", "columna");
            let notas = txt(&args, "notas", "notas");
            let responsable = txt(&args, "responsable", "responsable");
            con_store(&estado, |s| {
                s.update_card(id, &titulo, monto, &columna, &notas, &responsable)
            })
            .and_then(json)
        }
        "move_card" => {
            let id = num_i64(&args, "id", "id");
            let columna = txt(&args, "columna", "columna");
            con_store(&estado, |s| s.move_card(id, &columna)).and_then(json)
        }
        "list_cards" => con_store(&estado, |s| s.list_cards()).and_then(json),
        "list_favorites" => con_store(&estado, |s| s.list_favorites()).and_then(json),
        "toggle_favorite" => {
            let monto = commands::validar_monto(num_f64_opt(&args, "monto_usd", "montoUsd"))
                .map_err(con_error)?;
            let nuevo = NuevoFavorite {
                ocid: txt(&args, "ocid", "ocid"),
                titulo: txt_opt(&args, "titulo", "titulo"),
                entidad: txt_opt(&args, "entidad", "entidad"),
                monto_usd: monto,
                fecha: txt_opt(&args, "fecha", "fecha"),
                tipo_proceso: txt_opt(&args, "tipo_proceso", "tipoProceso"),
            };
            con_store(&estado, |s| s.toggle_favorite(&nuevo)).and_then(json)
        }
        "attach_file" => {
            let card_id = num_i64(&args, "card_id", "cardId");
            let ruta_origen = txt(&args, "ruta_origen", "rutaOrigen");
            let store = estado.store.lock().unwrap_or_else(|e| e.into_inner());
            json(
                commands::adjuntar_archivo(
                    &store,
                    &estado.app_data,
                    card_id,
                    Path::new(&ruta_origen),
                )
                .map_err(con_error)?,
            )
        }
        "list_attachments" => {
            let card_id = num_i64(&args, "card_id", "cardId");
            con_store(&estado, |s| s.list_attachments(card_id)).and_then(json)
        }
        // Sin AppHandle en web: abre el adjunto con la app del sistema
        // operativo del propio proceso servidor (misma PC).
        "open_attachment" => {
            let attachment_id = num_i64(&args, "attachment_id", "attachmentId");
            let att = con_store(&estado, |s| s.get_attachment(attachment_id))?
                .ok_or_else(|| {
                    error("NOT_FOUND", "No se encontró el archivo guardado.")
                })?;
            let ruta = commands::resolver_adjunto(&estado.app_data, &att).map_err(con_error)?;
            #[cfg(windows)]
            let abierto = std::process::Command::new("rundll32")
                .args(["url.dll,FileProtocolHandler"])
                .arg(&ruta)
                .status();
            #[cfg(target_os = "macos")]
            let abierto = std::process::Command::new("open").arg(&ruta).status();
            #[cfg(all(unix, not(target_os = "macos")))]
            let abierto = std::process::Command::new("xdg-open").arg(&ruta).status();
            match abierto {
                Ok(st) if st.success() => json(()),
                _ => Err(error("OPEN_FAILED", "No se pudo abrir el archivo.")),
            }
        }
        "delete_attachment" => {
            let attachment_id = num_i64(&args, "attachment_id", "attachmentId");
            let att = con_store(&estado, |s| s.get_attachment(attachment_id))?
                .ok_or_else(|| {
                    error("NOT_FOUND", "No se encontró el archivo guardado.")
                })?;
            if let Ok(ruta) = commands::resolver_adjunto(&estado.app_data, &att) {
                let _ = std::fs::remove_file(&ruta);
            }
            con_store(&estado, |s| s.delete_attachment(attachment_id)).and_then(json)
        }
        // --- Documentos de análisis y legales (disco local) ---
        "agregar_documentos_analisis" => {
            let rutas: Vec<PathBuf> = vec_str(&args, "rutas", "rutas")
                .iter()
                .map(PathBuf::from)
                .collect();
            json(
                analisis::agregar_documentos(
                    &estado.app_data,
                    &rutas,
                    DestinoAnalisis::Analisis,
                )
                .map_err(con_error)?,
            )
        }
        "listar_documentos_analisis" => json(analisis::listar(
            &estado.app_data,
            DestinoAnalisis::Analisis,
        )),
        "eliminar_documento_analisis" => {
            let id = txt(&args, "id", "id");
            json(
                analisis::eliminar(&estado.app_data, DestinoAnalisis::Analisis, &id)
                    .map_err(con_error)?,
            )
        }
        "ver_texto_documento" => {
            let id = txt(&args, "id", "id");
            let texto = analisis::leer_texto(
                &estado.app_data,
                DestinoAnalisis::Analisis,
                &id,
            )
            .map_err(|e| (StatusCode::NOT_FOUND, Json(e)))?;
            json(texto)
        }
        "verificar_integridad" => {
            let id = txt(&args, "id", "id");
            let texto = analisis::leer_texto(&estado.app_data, DestinoAnalisis::Analisis, &id)
                .map_err(con_error)?;
            json(analisis::revisar_perfil_integridad(&texto))
        }
        "agregar_documentos_legales" => {
            let rutas: Vec<PathBuf> = vec_str(&args, "rutas", "rutas")
                .iter()
                .map(PathBuf::from)
                .collect();
            json(
                analisis::agregar_documentos(
                    &estado.app_data,
                    &rutas,
                    DestinoAnalisis::Legal,
                )
                .map_err(con_error)?,
            )
        }
        "listar_documentos_legales" => json(analisis::listar(
            &estado.app_data,
            DestinoAnalisis::Legal,
        )),
        "eliminar_documento_legal" => {
            let id = txt(&args, "id", "id");
            json(
                analisis::eliminar(&estado.app_data, DestinoAnalisis::Legal, &id)
                    .map_err(con_error)?,
            )
        }
        "ver_texto_documento_legal" => {
            let id = txt(&args, "id", "id");
            json(
                analisis::leer_texto(&estado.app_data, DestinoAnalisis::Legal, &id)
                    .map_err(con_error)?,
            )
        }
        "desempaquetar_ushay" => {
            let ids = vec_str(&args, "ids", "ids");
            json(
                analisis::desempaquetar_ushay(
                    &estado.app_data,
                    DestinoAnalisis::Analisis,
                    &ids,
                )
                .map_err(con_error)?,
            )
        }
        "desempaquetar_ushay_rutas" => {
            let ruta = txt(&args, "ruta", "ruta");
            json(
                analisis::desempaquetar_ushay_rutas(
                    &estado.app_data,
                    Path::new(&ruta),
                )
                .map_err(con_error)?,
            )
        }
        "checklist_ushay" => {
            let nombres = vec_str(&args, "nombres", "nombres");
            json(analisis::checklist_ushay_faltantes(&nombres))
        }
        "iniciar_captcha_catalogo" => json(
            catalogo::iniciar_captcha()
                .await
                .map_err(con_error)?,
        ),
        "buscar_ordenes_catalogo" => {
            let token = txt(&args, "token", "token");
            let captcha = txt(&args, "captcha", "captcha");
            let consulta: BusquedaOrdenesCe =
                de(&args["consulta"], "Consulta de catálogo inválida.")?;
            json(
                catalogo::buscar_ordenes_ce(&token, &captcha, &consulta)
                    .await
                    .map_err(con_error)?,
            )
        }
        "buscar_ordenes_catalogo_auto" => {
            let consulta: BusquedaOrdenesCe =
                de(&args["consulta"], "Consulta de catálogo inválida.")?;
            let max_intentos = u32_opt(&args, "max_intentos", "maxIntentos");
            json(
                catalogo::buscar_ordenes_ce_auto(&consulta, max_intentos.unwrap_or(5))
                    .await
                    .map_err(con_error)?,
            )
        }
        "buscar_entidades_ce" => {
            let texto = leer_campo::<String>(&peticion, "texto").unwrap_or_default();
            a_json(&commands::buscar_entidades_ce(texto).await)
        }
        "buscar_ordenes_catalogo_complementarias" => {
            let entidad = txt(&args, "entidad", "entidad");
            let anio = num_i64(&args, "anio", "anio") as i32;
            let codigos_api = vec_str(&args, "codigos_api", "codigosApi");
            json(
                catalogo::ordenes_complementarias(&entidad, anio, &codigos_api)
                    .await
                    .map_err(con_error)?,
            )
        }
        "detalle_orden_catalogo" => {
            let oc_id = txt(&args, "oc_id", "ocId");
            let t_catalogo = txt(&args, "t_catalogo", "tCatalogo");
            json(
                catalogo::detalle_orden(&oc_id, &t_catalogo)
                    .await
                    .map_err(con_error)?,
            )
        }
        // --- Firma y perfil de integridad ---
        "firmar_documento_p12" => {
            let ruta_p12 = txt(&args, "ruta_p12", "rutaP12");
            let password = txt(&args, "password", "password");
            let contenido = txt(&args, "contenido", "contenido");
            json(
                compraspublicasec_lib::firma::firmar_con_p12(
                    &ruta_p12,
                    &password,
                    &contenido,
                )
                .map_err(con_error)?,
            )
        }
        "verificar_firma_p12" => {
            let contenido = txt(&args, "contenido", "contenido");
            let firma_base64 = txt(&args, "firma_base64", "firmaBase64");
            let certificado_base64 = txt(&args, "certificado_base64", "certificadoBase64");
            json(
                compraspublicasec_lib::firma::verificar_firma(
                    &contenido,
                    &firma_base64,
                    &certificado_base64,
                )
                .map_err(con_error)?,
            )
        }
        "generar_perfil_integridad" => {
            use chrono::Datelike as _;
            let codigo = txt(&args, "codigo", "codigo");
            let oferente = txt(&args, "oferente", "oferente");
            let ruc = txt(&args, "ruc", "ruc");
            let calidad = txt(&args, "calidad", "calidad");
            let codigo = codigo.trim().to_string();
            let (entidad, objeto, codigo_proceso) = if codigo.is_empty() {
                (None, None, None)
            } else {
                let params = SearchParams {
                    year: chrono::Utc::now().year().max(0) as u32,
                    page: Some(1),
                    search: Some(codigo.clone()),
                    buyer: None,
                    supplier: None,
                    tipo: None,
                    metodo: None,
                };
                match estado.client.search(&params).await {
                    Ok(outcome) => match outcome.pagina.procesos.into_iter().next() {
                        Some(p) => {
                            let detalle =
                                estado.client.record(&p.ocid).await.ok().map(|r| r.detalle);
                            (
                                detalle
                                    .as_ref()
                                    .and_then(|d| d.entidad.clone())
                                    .or(p.entidad.clone()),
                                detalle
                                    .as_ref()
                                    .and_then(|d| d.titulo.clone())
                                    .or(p.titulo.clone()),
                                detalle.as_ref().and_then(|d| d.codigo_proceso.clone()),
                            )
                        }
                        None => (None, None, None),
                    },
                    Err(_) => (None, None, None),
                }
            };
            let entidad =
                entidad.unwrap_or_else(|| "[ENTIDAD CONTRATANTE]".to_string());
            let objeto =
                objeto.unwrap_or_else(|| "[OBJETO DE LA CONTRATACIÓN]".to_string());
            let codigo_proc = codigo_proceso
                .or_else(|| if codigo.is_empty() { None } else { Some(codigo.clone()) })
                .unwrap_or_else(|| "[CÓDIGO DEL PROCEDIMIENTO]".to_string());
            let oferente = if oferente.trim().is_empty() {
                "[NOMBRE COMPLETO O RAZÓN SOCIAL]".to_string()
            } else {
                oferente.trim().to_string()
            };
            let ruc = if ruc.trim().is_empty() {
                "[RUC]".to_string()
            } else {
                ruc.trim().to_string()
            };
            let calidad = if calidad.trim().is_empty() {
                "por mis propios derechos".to_string()
            } else {
                calidad.trim().to_string()
            };
            let hoy = chrono::Utc::now().format("%Y-%m-%d").to_string();
            json(format!(
                "Licitación de Obra - Versión Modelo LICO-2026-001\n\
                 Entidad contratante: {entidad}\n\
                 Código del procedimiento: {codigo_proc}\n\
                 Objeto de la contratación: {objeto}\n\
                 Oferente: {oferente}\n\
                 Lugar y fecha: [LUGAR], {hoy}\n\n\
                 PERFIL DE INTEGRIDAD\n\n\
                 Yo, {oferente}, {calidad}, portador del RUC Nro. {ruc}, en atención a la convocatoria de {entidad} para la ejecución de {objeto}, código {codigo_proc}, declaro lo siguiente:\n\n\
                 Declaración 1: Conozco la Política Nacional de Integridad Pública y actúo conforme a ella.\n\
                 Declaración 2: No he ofrecido ni entregado dinero ni favores a servidores públicos para obtener esta contratación.\n\
                 Declaración 3: No mantengo conflicto de intereses con quienes califican o evalúan mi oferta.\n\
                 Declaración 4: Toda la información y documentación presentada es verdadera. La falsedad da lugar a rechazo del oferente, adjudicación fallida o incumplimiento, además de acciones administrativas, civiles y penales.\n\n\
                 Me comprometo a denunciar ante la Fiscalía, la SGIP o la máxima autoridad de la entidad cualquier acto de corrupción del que tenga conocimiento.\n\n\
                 Firma electrónica (FirmaEC): [FIRMA ELECTRÓNICA DEL OFERENTE]\n\
                 Nombre: {oferente}\n\
                 C.C./RUC: {ruc}\n\
                 Lugar y fecha: [LUGAR], {hoy}\n"
            ))
        }
        // --- Explorador de comprimidos y guardado (descarga SOCE) ---
        "explorar_archivo" => {
            let urls = vec_str(&args, "urls", "urls");
            let mut partes: Vec<Vec<u8>> = Vec::new();
            for url in &urls {
                partes.push(soce::descargar_bytes(url).await.map_err(con_error)?);
            }
            if partes.len() > 1 && explorador::es_rar(&partes[0]) {
                json(explorador::listar_entradas_volumenes(&partes).map_err(con_error)?)
            } else {
                let bytes = analisis::unir_partes(&partes);
                json(
                    explorador::listar_entradas(&estado.app_data, &bytes)
                        .map_err(con_error)?,
                )
            }
        }
        "extraer_entrada_archivo" => {
            let urls = vec_str(&args, "urls", "urls");
            let nombre = txt(&args, "nombre", "nombre");
            let mut partes: Vec<Vec<u8>> = Vec::new();
            for url in &urls {
                partes.push(soce::descargar_bytes(url).await.map_err(con_error)?);
            }
            let datos = if partes.len() > 1 && explorador::es_rar(&partes[0]) {
                explorador::extraer_entrada_volumenes(
                    &estado.app_data,
                    &partes,
                    &nombre,
                )
                .map_err(con_error)?
            } else {
                let bytes = analisis::unir_partes(&partes);
                explorador::extraer_entrada(&estado.app_data, &bytes, &nombre)
                    .map_err(con_error)?
            };
            json(explorador::preparar_entrada(&nombre, &datos))
        }
        "guardar_texto_archivo" => {
            let ruta = txt(&args, "ruta", "ruta");
            let contenido = txt(&args, "contenido", "contenido");
            std::fs::write(&ruta, &contenido)
                .map_err(|_| error("LOCAL_ERROR", "No se pudo guardar el archivo en la ruta elegida."))?;
            json(())
        }
        "guardar_documento_soce" => {
            let url = txt(&args, "url", "url");
            let ruta_destino = txt(&args, "ruta_destino", "rutaDestino");
            let bytes = soce::descargar_bytes(&url).await.map_err(con_error)?;
            let mut destino = PathBuf::from(&ruta_destino);
            if let Some(ext) = explorador::extension_detectada(&bytes) {
                let actual = destino
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if actual != ext {
                    destino.set_extension(ext);
                }
            }
            std::fs::write(&destino, &bytes).map_err(|_| {
                error(
                    "LOCAL_ERROR",
                    "No se pudo guardar el archivo en la ruta elegida.",
                )
            })?;
            json(destino.to_string_lossy().into_owned())
        }
        // --- IA local/remota y análisis ---
        "detectar_ia" => json(analisis::detectar_ia().await),
        "probar_ia_remota" => {
            let config: IaRemotaConfig = de(&args["config"], "Configuración de IA inválida.")?;
            json(analisis::probar_ia_remota(&config).await.map_err(con_error)?)
        }
        "analizar_documento" => {
            let id = txt(&args, "id", "id");
            let modelo = txt_opt(&args, "modelo", "modelo");
            let ocid = txt_opt(&args, "ocid", "ocid");
            let ia = ia_remota(&args)?;
            json(
                analisis::analizar(
                    &estado.app_data,
                    &id,
                    modelo.as_deref(),
                    Some(&estado.client),
                    ocid.as_deref(),
                    ia.as_ref(),
                )
                .await
                .map_err(con_error)?,
            )
        }
        "analizar_documento_remoto" => {
            let url = txt(&args, "url", "url");
            let nombre = txt(&args, "nombre", "nombre");
            let codigo = txt_opt(&args, "codigo", "codigo");
            let modelo = txt_opt(&args, "modelo", "modelo");
            let ia = ia_remota(&args)?;
            json(
                analisis::analizar_documento_remoto(
                    &estado.app_data,
                    &url,
                    &nombre,
                    codigo.as_deref(),
                    modelo.as_deref(),
                    &estado.client,
                    ia.as_ref(),
                )
                .await
                .map_err(con_error)?,
            )
        }
        "analizar_pliego" => {
            let codigo = txt(&args, "codigo", "codigo");
            let modelo = txt_opt(&args, "modelo", "modelo");
            let ia = ia_remota(&args)?;
            json(
                analisis::analizar_pliego(
                    &estado.app_data,
                    &codigo,
                    modelo.as_deref(),
                    &estado.client,
                    soce::BASE_PROD,
                    ia.as_ref(),
                )
                .await
                .map_err(con_error)?,
            )
        }
        "cotejar_documentos" => {
            let documentos: Vec<DocumentoCotejo> =
                de(&args["documentos"], "Documentos a cotejar inválidos.")?;
            let modelo = txt_opt(&args, "modelo", "modelo");
            let ia = ia_remota(&args)?;
            json(
                analisis::cotejar_documentos(
                    &estado.app_data,
                    &documentos,
                    modelo.as_deref(),
                    ia.as_ref(),
                )
                .await
                .map_err(con_error)?,
            )
        }
        // --- Respaldo, info y reinicio ---
        "export_backup" => {
            let destino = txt(&args, "destino", "destino");
            let destino_zip = commands::validar_destino_export(
                Path::new(&destino),
                &estado.app_data,
            )
            .map_err(con_error)?;
            let store = estado.store.lock().unwrap_or_else(|e| e.into_inner());
            json(
                backup::exportar(&store, &estado.app_data, &destino_zip)
                    .map_err(con_error)?,
            )
        }
        "import_backup" => {
            let ruta_zip = txt(&args, "ruta_zip", "rutaZip");
            json(
                backup::validar_e_instalar_staging(
                    Path::new(&ruta_zip),
                    &estado.app_data,
                )
                .map_err(con_error)?,
            )
        }
        "get_info_local" => {
            let (tarjetas, adjuntos) = {
                let store = estado.store.lock().unwrap_or_else(|e| e.into_inner());
                let tarjetas = store
                    .list_cards()
                    .map_err(|e| con_error(error_store_para_frontend(e)))?
                    .len();
                let adjuntos = store
                    .list_all_attachments()
                    .map_err(|e| con_error(error_store_para_frontend(e)))?
                    .len();
                (tarjetas, adjuntos)
            };
            let ruta = commands::ruta_bd(&estado.app_data);
            let tamano_bd_bytes = std::fs::metadata(&ruta).map(|m| m.len()).unwrap_or(0);
            json(commands::InfoLocal {
                app_data: estado.app_data.to_string_lossy().into_owned(),
                ruta_bd: ruta.to_string_lossy().into_owned(),
                tamano_bd_bytes,
                tarjetas,
                adjuntos,
                tamano_adjuntos_bytes: tamano_adjuntos_web(&estado.app_data),
            })
        }
        // Sin AppHandle en web: aplica el respaldo pendiente (como el
        // setup de Tauri al arrancar), relanza este binario y sale.
        "reiniciar_app" => {
            let _ = backup::aplicar_pendiente(&estado.app_data);
            if let Ok(exe) = std::env::current_exe() {
                let argv: Vec<String> = std::env::args().skip(1).collect();
                let _ = std::process::Command::new(exe).args(&argv).spawn();
            }
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(300));
                std::process::exit(0);
            });
            json(())
        }
        _ => Err(error(
            "NO_WEB",
            "Función no disponible en la versión web.",
        )),
    }
}

fn mime_de(ruta: &Path) -> &'static str {
    match ruta
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "webmanifest" => "application/manifest+json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "txt" => "text/plain; charset=utf-8",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// Sirve el frontend compilado (`COMPRAS_WEB_DIR` o `dist/`): el archivo
/// pedido si existe; si no, `index.html` (rutas SPA). Sin carpeta web, 404.
async fn estatico(
    State(estado): State<Arc<Estado>>,
    uri: axum::http::Uri,
) -> Response {
    let Some(dir) = &estado.web_dir else {
        return (StatusCode::NOT_FOUND, "Sin interfaz web en este servidor.")
            .into_response();
    };
    let ruta = uri.path().trim_start_matches('/');
    let insegura = ruta.split('/').any(|seg| seg == ".." || seg == ".");
    let candidato = if ruta.is_empty() || insegura {
        dir.join("index.html")
    } else {
        dir.join(ruta)
    };
    let destino = if candidato.is_file() {
        candidato
    } else {
        dir.join("index.html")
    };
    match tokio::fs::read(&destino).await {
        Ok(bytes) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, mime_de(&destino))
            .body(Body::from(bytes))
            .unwrap_or_else(|_| Response::new(Body::from("error")))
            .into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "No encontrado.").into_response(),
    }
}

#[tokio::main]
async fn main() {
    let app_data = std::env::var("COMPRAS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("datos-web"));
    std::fs::create_dir_all(&app_data).expect("crear carpeta de datos");
    let store = Arc::new(Mutex::new(
        Store::open_en(&app_data.join("compraspublicasec.sqlite3"))
            .expect("abrir base local"),
    ));
    let client = Arc::new(
        SercopClient::new(Arc::clone(&store)).expect("cliente SERCOP"),
    );
    let web_dir = {
        let candidatos: Vec<PathBuf> = match std::env::var("COMPRAS_WEB_DIR") {
            Ok(v) => vec![PathBuf::from(v)],
            Err(_) => vec![PathBuf::from("dist"), PathBuf::from("../dist")],
        };
        candidatos
            .into_iter()
            .find(|d| d.join("index.html").is_file())
    };
    let estado = Arc::new(Estado {
        client,
        store,
        app_data,
        web_dir,
    });

    let app = Router::new()
        .route("/api/salud", get(salud))
        .route("/api/{comando}", get(comando).post(comando))
        .fallback(estatico)
        .layer(CorsLayer::permissive())
        .with_state(estado);

    let direccion = std::env::var("COMPRAS_DIRECCION")
        .unwrap_or_else(|_| "127.0.0.1:8787".to_string());
    let listener = tokio::net::TcpListener::bind(&direccion)
        .await
        .expect("escuchar en la dirección");
    println!("Servidor web de COMPRASPUBLICASEC en http://{direccion}");
    axum::serve(listener, app).await.expect("servir");
}
