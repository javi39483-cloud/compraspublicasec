//! Revisión de novedades por CPC: constructor de alertas locales (Task 7).
//!
//! Presupuesto por corrida: años a revisar × `max_paginas` páginas de
//! búsqueda y un `record` por proceso no Ínfima Cuantía/Direct. Ante el
//! primer error del SERCOP (tras los reintentos internos del cliente, que
//! ante 429 ya reintentó con backoff) la revisión se detiene y devuelve lo
//! encontrado hasta ahí con `detenido_por` codificado.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Datelike, Utc};
use serde::{Deserialize, Serialize};

use crate::sercop::{ErrorSercop, SearchParams, SercopClient};
use crate::store::{Store, StoreError};

pub const SETTING_MAX_PAGINAS: &str = "cpc_max_paginas";
pub const SETTING_INTERVALO: &str = "cpc_intervalo_minutos";
pub const SETTING_ULTIMA: &str = "cpc_ultima_revision";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigRevision {
    pub max_paginas: u32,
    pub intervalo_minutos: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutcomeRevision {
    pub nuevas: usize,
    pub revisados: usize,
    pub motivo: Option<String>,
    pub detenido_por: Option<String>,
}

pub fn acotar_config(max_paginas: Option<u32>, intervalo_minutos: Option<u32>) -> ConfigRevision {
    ConfigRevision {
        max_paginas: max_paginas.unwrap_or(3).clamp(1, 10),
        intervalo_minutos: intervalo_minutos.unwrap_or(60).clamp(30, 1440),
    }
}

pub fn anios_a_revisar(ahora: DateTime<Utc>) -> Vec<u32> {
    let anio = ahora.year() as u32;
    if ahora.month() == 1 {
        vec![anio - 1, anio]
    } else {
        vec![anio]
    }
}

pub fn codigo_detencion(e: &ErrorSercop) -> &'static str {
    match e {
        ErrorSercop::RateLimited => "RATE_LIMIT",
        ErrorSercop::Network(_) => "NETWORK",
        ErrorSercop::HttpStatus(_) => "HTTP_ERROR",
        ErrorSercop::TooLarge => "TOO_LARGE",
        ErrorSercop::Parse(_) => "PARSE",
        ErrorSercop::Cliente(_) => "CLIENT_ERROR",
        ErrorSercop::Cache(_) => "CACHE",
    }
}

/// Marca la última revisión. Lock breve: solo la escritura síncrona.
fn marcar_revision(store: &Arc<Mutex<Store>>, ahora: DateTime<Utc>) -> Result<(), StoreError> {
    let store = store.lock().unwrap_or_else(|e| e.into_inner());
    store.set_setting(SETTING_ULTIMA, &ahora.to_rfc3339())
}

/// Revisa el SERCOP buscando procesos cuyos ítems calzan con los CPC del
/// usuario e inserta las alertas nuevas (idempotente por UNIQUE ocid+cpc).
///
/// LOCKING: jamás se mantiene el `Mutex<Store>` a través de un `.await`
/// (§ los `search`/`record` del cliente bloquean internamente el mismo
/// mutex para caché; mantenerlo aquí causaría autodeadlock). Cada
/// operación de store (listar CPC, insertar alerta, marcar revisión) toma
/// el lock solo el tiempo síncrono necesario y lo suelta antes del await.
///
/// Errores de store en `insert_alert` se propagan como `Err(StoreError)`,
/// pero antes la revisión se marca de forma best-effort (ignorando el
/// resultado de esa escritura): así, incluso con un fallo local persistente
/// y el SERCOP sano, la frecuencia de reintento queda acotada por el
/// intervalo configurado en vez de re-barer en cada apertura. El error
/// original se sigue propagando a la UI.
pub async fn revisar_novedades(
    client: &SercopClient,
    store: &Arc<Mutex<Store>>,
    cfg: &ConfigRevision,
    ahora: DateTime<Utc>,
) -> Result<OutcomeRevision, StoreError> {
    // Lock breve para leer los CPC; se suelta antes de cualquier await.
    let mis_cpcs: Vec<String> = {
        let store = store.lock().unwrap_or_else(|e| e.into_inner());
        store.list_cpcs()?
    };

    if mis_cpcs.is_empty() {
        return Ok(OutcomeRevision {
            nuevas: 0,
            revisados: 0,
            motivo: Some("sin_cpc".to_string()),
            detenido_por: None,
        });
    }

    let mut nuevas: usize = 0;
    let mut revisados: usize = 0;

    for year in anios_a_revisar(ahora) {
        for page in 1..=cfg.max_paginas {
            // Nota: `search` puede devolver una outcome de caché obsoleta
            // ante una caída de red (desde_cache/obsoleto). Se procede con
            // ella: revisa lo último conocido en vez de nada.
            let outcome = match client
                .search(&SearchParams {
                    year,
                    page: Some(page),
                    search: None,
                    buyer: None,
                    supplier: None,
                    tipo: None,
                    metodo: None,
                })
                .await
            {
                Ok(o) => o,
                Err(e) => {
                    let detenido_por = codigo_detencion(&e).to_string();
                    marcar_revision(store, ahora)?;
                    return Ok(OutcomeRevision {
                        nuevas,
                        revisados,
                        motivo: None,
                        detenido_por: Some(detenido_por),
                    });
                }
            };

            if outcome.pagina.procesos.is_empty() {
                break;
            }

            for resumen in &outcome.pagina.procesos {
                let pcpc = resumen.a_proceso_cpc();
                // Ínfima Cuantía/Direct nunca alertan: ni siquiera se pide
                // el record (ahorra presupuesto ante el 429).
                if pcpc.metodo_es_directo_infima() {
                    continue;
                }

                let detalle = match client.record(&resumen.ocid).await {
                    Ok(o) => o.detalle,
                    // Un 404 individual no detiene la corrida: el proceso
                    // pudo salir del portal entre búsqueda y detalle.
                    Err(ErrorSercop::HttpStatus(404)) => continue,
                    Err(e) => {
                        let detenido_por = codigo_detencion(&e).to_string();
                        marcar_revision(store, ahora)?;
                        return Ok(OutcomeRevision {
                            nuevas,
                            revisados,
                            motivo: None,
                            detenido_por: Some(detenido_por),
                        });
                    }
                };

                // Solo cuenta como revisado tras obtener y examinar su detalle.
                revisados += 1;

                for item in &detalle.items {
                    if let Some(cpc_item) = &item.codigo_cpc {
                        if crate::cpc::genera_alerta(&pcpc, cpc_item, &mis_cpcs) {
                            // Lock breve por inserción; jamás sobre un await.
                            // El guard se suelta al cerrar el bloque ANTES de
                            // marcar la revisión (marcar_revision toma su
                            // propio lock: anidarlo sería autodeadlock).
                            let resultado_insert = {
                                let guard = store.lock().unwrap_or_else(|e| e.into_inner());
                                guard.insert_alert(&resumen.ocid, cpc_item)
                            };
                            let insertada = match resultado_insert {
                                Ok(insertada) => insertada,
                                Err(e) => {
                                    // SEC-2: marca best-effort (se ignora su
                                    // resultado) para acotar la frecuencia de
                                    // reintento, y propaga el error original.
                                    let _ = marcar_revision(store, ahora);
                                    return Err(e);
                                }
                            };
                            if insertada {
                                nuevas += 1;
                            }
                        }
                    }
                }
            }
        }
    }

    marcar_revision(store, ahora)?;
    Ok(OutcomeRevision {
        nuevas,
        revisados,
        motivo: None,
        detenido_por: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::path::PathBuf;
    use std::time::Duration;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const SEARCH_SIE_DIRECT: &str = r#"{"total":2,"page":1,"pages":1,"data":[{"ocid":"OCID-SIE-1","method":"subasta-inversa","title":"T1","buyer":"Entidad Uno","amount":"100.00"},{"ocid":"OCID-DIR-1","method":"direct","title":"T2","buyer":"Entidad Dos","amount":"50.00"}]}"#;
    const SEARCH_DOS_SIE: &str = r#"{"total":2,"page":1,"pages":1,"data":[{"ocid":"OCID-SIE-1","method":"subasta-inversa","title":"T1","buyer":"Entidad Uno","amount":"100.00"},{"ocid":"OCID-SIE-2","method":"subasta-inversa","title":"T3","buyer":"Entidad Tres","amount":"70.00"}]}"#;
    const SEARCH_VACIO: &str = r#"{"total":0,"page":1,"pages":1,"data":[]}"#;
    const RECORD_SIE_1: &str = r#"{"releases":[{"ocid":"OCID-SIE-1","tender":{"title":"T1","procurementMethod":"subasta-inversa","value":{"amount":100},"procuringEntity":{"name":"Entidad Uno"}},"awards":[{"items":[{"classification":{"id":"3525011366"},"quantity":1,"unit":{"value":{"amount":10}}}]}]}]}"#;

    fn tienda() -> (tempfile::TempDir, Arc<Mutex<Store>>) {
        let dir = tempfile::tempdir().unwrap();
        let ruta: PathBuf = dir.path().join("test.db");
        let store = Store::open_en(&ruta).unwrap();
        (dir, Arc::new(Mutex::new(store)))
    }

    fn cliente(server: &MockServer, arc: Arc<Mutex<Store>>) -> SercopClient {
        SercopClient::en_test(
            server.uri(),
            arc,
            Duration::from_secs(300),
            vec![Duration::from_millis(1)],
            5_000_000,
        )
        .unwrap()
    }

    fn cfg(max_paginas: u32) -> ConfigRevision {
        ConfigRevision {
            max_paginas,
            intervalo_minutos: 60,
        }
    }

    fn momento(anio: i32, mes: u32, dia: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(anio, mes, dia, 12, 0, 0).unwrap()
    }

    async fn montar_search(server: &MockServer, year: &str, page: &str, cuerpo: &'static str) {
        Mock::given(method("GET"))
            .and(path("/search_ocds"))
            .and(query_param("year", year))
            .and(query_param("page", page))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(cuerpo.to_string(), "application/json"),
            )
            .mount(server)
            .await;
    }

    async fn montar_record_ok(server: &MockServer, ocid: &str, cuerpo: &'static str) {
        Mock::given(method("GET"))
            .and(path("/record"))
            .and(query_param("ocid", ocid))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(cuerpo.to_string(), "application/json"),
            )
            .mount(server)
            .await;
    }

    async fn montar_record_429(server: &MockServer, ocid: &str) {
        Mock::given(method("GET"))
            .and(path("/record"))
            .and(query_param("ocid", ocid))
            .respond_with(ResponseTemplate::new(429))
            .up_to_n_times(10)
            .mount(server)
            .await;
    }

    async fn peticiones(server: &MockServer) -> Vec<wiremock::Request> {
        server.received_requests().await.unwrap()
    }

    async fn ocids_en_record(server: &MockServer) -> Vec<String> {
        peticiones(server)
            .await
            .iter()
            .filter(|r| r.url.path() == "/record")
            .filter_map(|r| {
                r.url
                    .query_pairs()
                    .find(|(k, _)| k == "ocid")
                    .map(|(_, v)| v.into_owned())
            })
            .collect()
    }

    fn setting(arc: &Arc<Mutex<Store>>, clave: &str) -> Option<String> {
        arc.lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_setting(clave)
            .unwrap()
    }

    fn alertas(arc: &Arc<Mutex<Store>>) -> Vec<(String, String)> {
        arc.lock()
            .unwrap_or_else(|e| e.into_inner())
            .list_alerts()
            .unwrap()
            .into_iter()
            .map(|a| (a.ocid, a.cpc))
            .collect()
    }

    // --- (f) puros ----------------------------------------------------------

    #[test]
    fn acotar_config_aplica_defectos_y_topes() {
        assert_eq!(
            acotar_config(None, None),
            ConfigRevision {
                max_paginas: 3,
                intervalo_minutos: 60,
            }
        );
        assert_eq!(
            acotar_config(Some(0), Some(5)),
            ConfigRevision {
                max_paginas: 1,
                intervalo_minutos: 30,
            }
        );
        assert_eq!(
            acotar_config(Some(99), Some(99999)),
            ConfigRevision {
                max_paginas: 10,
                intervalo_minutos: 1440,
            }
        );
        assert_eq!(
            acotar_config(Some(5), Some(120)),
            ConfigRevision {
                max_paginas: 5,
                intervalo_minutos: 120,
            }
        );
    }

    #[test]
    fn anios_a_revisar_segun_mes() {
        assert_eq!(anios_a_revisar(momento(2026, 6, 15)), vec![2026]);
        assert_eq!(anios_a_revisar(momento(2026, 1, 15)), vec![2025, 2026]);
        assert_eq!(anios_a_revisar(momento(2026, 12, 31)), vec![2026]);
    }

    #[test]
    fn codigo_detencion_para_cada_variante() {
        assert_eq!(codigo_detencion(&ErrorSercop::RateLimited), "RATE_LIMIT");
        assert_eq!(
            codigo_detencion(&ErrorSercop::Network("x".to_string())),
            "NETWORK"
        );
        assert_eq!(
            codigo_detencion(&ErrorSercop::HttpStatus(500)),
            "HTTP_ERROR"
        );
        assert_eq!(codigo_detencion(&ErrorSercop::TooLarge), "TOO_LARGE");
        assert_eq!(
            codigo_detencion(&ErrorSercop::Parse("x".to_string())),
            "PARSE"
        );
        assert_eq!(
            codigo_detencion(&ErrorSercop::Cliente("x".to_string())),
            "CLIENT_ERROR"
        );
        assert_eq!(
            codigo_detencion(&ErrorSercop::Cache(StoreError::ColumnaInvalida(
                "x".to_string()
            ))),
            "CACHE"
        );
    }

    // --- (a) sin CPC ----------------------------------------------------------

    #[tokio::test]
    async fn sin_cpc_no_llama_al_cliente_ni_marca_revision() {
        let server = MockServer::start().await;
        let (_dir, arc) = tienda();
        let cliente = cliente(&server, arc.clone());
        let ahora = momento(2026, 6, 15);

        let out = revisar_novedades(&cliente, &arc, &cfg(1), ahora)
            .await
            .unwrap();

        assert_eq!(out.motivo.as_deref(), Some("sin_cpc"));
        assert_eq!(out.nuevas, 0);
        assert_eq!(out.revisados, 0);
        assert_eq!(out.detenido_por, None);
        assert_eq!(peticiones(&server).await.len(), 0);
        assert_eq!(setting(&arc, SETTING_ULTIMA), None);
    }

    // --- (b) match + skip Ínfima/Direct ---------------------------------------

    #[tokio::test]
    async fn match_sie_genera_alerta_y_directo_se_omite_sin_record() {
        let server = MockServer::start().await;
        montar_search(&server, "2026", "1", SEARCH_SIE_DIRECT).await;
        montar_record_ok(&server, "OCID-SIE-1", RECORD_SIE_1).await;
        let (_dir, arc) = tienda();
        arc.lock().unwrap().add_cpc("35250").unwrap();
        let cliente = cliente(&server, arc.clone());
        let ahora = momento(2026, 6, 15);

        let out = revisar_novedades(&cliente, &arc, &cfg(1), ahora)
            .await
            .unwrap();

        assert_eq!(out.nuevas, 1);
        assert_eq!(out.revisados, 1);
        assert_eq!(out.motivo, None);
        assert_eq!(out.detenido_por, None);
        assert_eq!(
            alertas(&arc),
            vec![("OCID-SIE-1".to_string(), "3525011366".to_string())]
        );
        let records = ocids_en_record(&server).await;
        assert!(records.contains(&"OCID-SIE-1".to_string()), "{records:?}");
        assert!(
            !records.contains(&"OCID-DIR-1".to_string()),
            "no debe pedirse record de DIRECT: {records:?}"
        );
        assert_eq!(setting(&arc, SETTING_ULTIMA), Some(ahora.to_rfc3339()));
    }

    // --- (c) idempotente -------------------------------------------------------

    #[tokio::test]
    async fn segunda_corrida_es_idempotente() {
        let server = MockServer::start().await;
        montar_search(&server, "2026", "1", SEARCH_SIE_DIRECT).await;
        montar_record_ok(&server, "OCID-SIE-1", RECORD_SIE_1).await;
        let (_dir, arc) = tienda();
        arc.lock().unwrap().add_cpc("35250").unwrap();
        let cliente = cliente(&server, arc.clone());
        let ahora = momento(2026, 6, 15);

        let primera = revisar_novedades(&cliente, &arc, &cfg(1), ahora)
            .await
            .unwrap();
        assert_eq!(primera.nuevas, 1);

        let segunda = revisar_novedades(&cliente, &arc, &cfg(1), ahora)
            .await
            .unwrap();
        assert_eq!(segunda.nuevas, 0);
        assert_eq!(alertas(&arc).len(), 1);
    }

    // --- SEC-2: fallo de inserción marca la revisión (best-effort) ----------------

    #[tokio::test]
    async fn insert_falla_marca_revision_best_effort_y_propaga_error() {
        let server = MockServer::start().await;
        montar_search(&server, "2026", "1", SEARCH_SIE_DIRECT).await;
        montar_record_ok(&server, "OCID-SIE-1", RECORD_SIE_1).await;
        // Store propio (con la ruta a mano) para poder romper SOLO la tabla
        // alerts desde una segunda conexión rusqlite sobre el mismo archivo:
        // insert_alert debe fallar, pero set_setting sigue funcionando.
        let dir = tempfile::tempdir().unwrap();
        let ruta: PathBuf = dir.path().join("test.db");
        let store = Store::open_en(&ruta).unwrap();
        let arc = Arc::new(Mutex::new(store));
        arc.lock().unwrap().add_cpc("35250").unwrap();
        {
            let cruda = rusqlite::Connection::open(&ruta).unwrap();
            cruda.execute_batch("DROP TABLE alerts;").unwrap();
        }
        let cliente = cliente(&server, arc.clone());
        let ahora = momento(2026, 6, 15);

        let resultado = revisar_novedades(&cliente, &arc, &cfg(1), ahora).await;

        assert!(
            matches!(resultado, Err(StoreError::Sqlite(_))),
            "debía propagar el error de inserción, fue: {resultado:?}"
        );
        // Pese al fallo local, la revisión quedó marcada (best-effort): la
        // próxima apertura no re-barre antes del intervalo configurado.
        assert_eq!(setting(&arc, SETTING_ULTIMA), Some(ahora.to_rfc3339()));
    }

    // --- (d) parcial por rate limit ---------------------------------------------

    #[tokio::test]
    async fn parcial_rate_limit_guarda_lo_encontrado_y_detiene() {
        let server = MockServer::start().await;
        montar_search(&server, "2026", "1", SEARCH_DOS_SIE).await;
        montar_record_ok(&server, "OCID-SIE-1", RECORD_SIE_1).await;
        montar_record_429(&server, "OCID-SIE-2").await;
        let (_dir, arc) = tienda();
        arc.lock().unwrap().add_cpc("35250").unwrap();
        let cliente = cliente(&server, arc.clone());
        let ahora = momento(2026, 6, 15);

        let out = revisar_novedades(&cliente, &arc, &cfg(1), ahora)
            .await
            .unwrap();

        assert_eq!(out.nuevas, 1);
        assert_eq!(out.detenido_por.as_deref(), Some("RATE_LIMIT"));
        assert_eq!(
            alertas(&arc),
            vec![("OCID-SIE-1".to_string(), "3525011366".to_string())]
        );
        assert_eq!(setting(&arc, SETTING_ULTIMA), Some(ahora.to_rfc3339()));
    }

    // --- (e) enero ---------------------------------------------------------------

    #[tokio::test]
    async fn enero_revisa_anio_anterior_y_actual() {
        let server = MockServer::start().await;
        montar_search(&server, "2025", "1", SEARCH_VACIO).await;
        montar_search(&server, "2026", "1", SEARCH_VACIO).await;
        let (_dir, arc) = tienda();
        arc.lock().unwrap().add_cpc("35250").unwrap();
        let cliente = cliente(&server, arc.clone());
        let ahora = momento(2026, 1, 15);

        let _out = revisar_novedades(&cliente, &arc, &cfg(1), ahora)
            .await
            .unwrap();

        let mut anios: Vec<String> = peticiones(&server)
            .await
            .iter()
            .filter(|r| r.url.path() == "/search_ocds")
            .filter_map(|r| {
                r.url
                    .query_pairs()
                    .find(|(k, _)| k == "year")
                    .map(|(_, v)| v.into_owned())
            })
            .collect();
        anios.sort();
        anios.dedup();
        assert_eq!(anios, vec!["2025".to_string(), "2026".to_string()]);
    }
}
