use std::fmt;
use std::path::Path;

use rusqlite::{Error as SqliteError, Row, params};
use serde::Serialize;

/// Columnas validas del pipeline (conjunto exacto).
pub(crate) const COLUMNAS_VALIDAS: [&str; 5] =
    ["interesado", "preparando", "enviada", "ganado", "perdido"];

/// Esquema SQL de la BD local (fuente única: la validación de respaldos
/// compara la firma de un ZIP importado contra este mismo esquema).
pub(crate) const ESQUEMA: &str = "
CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS user_cpcs(cpc TEXT PRIMARY KEY, creado_en TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS alerts(id INTEGER PRIMARY KEY, ocid TEXT NOT NULL, cpc TEXT NOT NULL,
       leida INTEGER NOT NULL DEFAULT 0, creada_en TEXT NOT NULL,
       UNIQUE(ocid, cpc));
CREATE TABLE IF NOT EXISTS pipeline_cards(id INTEGER PRIMARY KEY, ocid TEXT NOT NULL, titulo TEXT NOT NULL,
       monto_usd REAL, columna TEXT NOT NULL, notas TEXT DEFAULT '',
       responsable TEXT DEFAULT '', creada_en TEXT NOT NULL, actualizada_en TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS attachments(id INTEGER PRIMARY KEY, card_id INTEGER NOT NULL REFERENCES pipeline_cards(id),
       nombre_local TEXT NOT NULL, ruta_relativa TEXT NOT NULL, tamano INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS search_cache(clave TEXT PRIMARY KEY, respuesta_json TEXT NOT NULL, guardada_en TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS favorites(ocid TEXT PRIMARY KEY, titulo TEXT, entidad TEXT, monto_usd REAL, fecha TEXT, tipo_proceso TEXT, creado_en TEXT NOT NULL);
";

/// Error de la capa de persistencia.
#[derive(Debug)]
pub enum StoreError {
    Sqlite(SqliteError),
    ColumnaInvalida(String),
    NoEncontrada(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Sqlite(e) => write!(f, "error de SQLite: {e}"),
            StoreError::ColumnaInvalida(c) => write!(f, "columna de pipeline invalida: {c}"),
            StoreError::NoEncontrada(que) => write!(f, "no encontrado: {que}"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            StoreError::Sqlite(e) => Some(e),
            _ => None,
        }
    }
}

impl From<SqliteError> for StoreError {
    fn from(e: SqliteError) -> Self {
        StoreError::Sqlite(e)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PipelineCard {
    pub id: i64,
    pub ocid: String,
    pub titulo: String,
    pub monto_usd: Option<f64>,
    pub columna: String,
    pub notas: String,
    pub responsable: String,
    pub creada_en: String,
    pub actualizada_en: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Attachment {
    pub id: i64,
    pub card_id: i64,
    pub nombre_local: String,
    pub ruta_relativa: String,
    pub tamano: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CacheEntry {
    pub respuesta_json: String,
    pub guardada_en: String,
}

/// Foto de un proceso marcado como favorito (snapshot al estrellar).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Favorite {
    pub ocid: String,
    pub titulo: Option<String>,
    pub entidad: Option<String>,
    pub monto_usd: Option<f64>,
    pub fecha: Option<String>,
    pub tipo_proceso: Option<String>,
    pub creado_en: String,
}

/// Entrada para `toggle_favorite`: campos del favorito SIN `creado_en`
/// (lo estampa el store al insertar).
#[derive(Debug, Clone, PartialEq)]
pub struct NuevoFavorite {
    pub ocid: String,
    pub titulo: Option<String>,
    pub entidad: Option<String>,
    pub monto_usd: Option<f64>,
    pub fecha: Option<String>,
    pub tipo_proceso: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Alert {
    pub id: i64,
    pub ocid: String,
    pub cpc: String,
    pub leida: bool,
    pub creada_en: String,
}

/// Persistencia local SQLite. Una conexion por instancia.
pub struct Store {
    conn: rusqlite::Connection,
}

fn ahora() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn validar_columna(columna: &str) -> Result<(), StoreError> {
    if COLUMNAS_VALIDAS.contains(&columna) {
        Ok(())
    } else {
        Err(StoreError::ColumnaInvalida(columna.to_string()))
    }
}

fn attachment_desde_fila(row: &Row<'_>) -> rusqlite::Result<Attachment> {
    Ok(Attachment {
        id: row.get(0)?,
        card_id: row.get(1)?,
        nombre_local: row.get(2)?,
        ruta_relativa: row.get(3)?,
        tamano: row.get(4)?,
    })
}

fn card_desde_fila(row: &Row<'_>) -> rusqlite::Result<PipelineCard> {
    Ok(PipelineCard {
        id: row.get(0)?,
        ocid: row.get(1)?,
        titulo: row.get(2)?,
        monto_usd: row.get(3)?,
        columna: row.get(4)?,
        notas: row.get(5)?,
        responsable: row.get(6)?,
        creada_en: row.get(7)?,
        actualizada_en: row.get(8)?,
    })
}

impl Store {
    /// Abre (creando si hace falta) la BD en `ruta_bd`, crea directorios
    /// padres, activa claves foraneas y aplica el esquema idempotente.
    pub fn open_en(ruta_bd: &Path) -> Result<Self, StoreError> {
        if let Some(padre) = ruta_bd.parent() {
            if !padre.as_os_str().is_empty() {
                // Si falla, Connection::open reportara el error como Sqlite.
                let _ = std::fs::create_dir_all(padre);
            }
        }
        let conn = rusqlite::Connection::open(ruta_bd)?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        conn.execute_batch(ESQUEMA)?;
        Ok(Store { conn })
    }

    // --- settings genericos ---
    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM settings WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        match rows.next()? {
            Some(row) => Ok(Some(row.get(0)?)),
            None => Ok(None),
        }
    }

    // --- CPCs del usuario ---
    pub fn add_cpc(&self, cpc: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT OR IGNORE INTO user_cpcs(cpc, creado_en) VALUES (?1, ?2)",
            params![cpc, ahora()],
        )?;
        Ok(())
    }

    pub fn list_cpcs(&self) -> Result<Vec<String>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT cpc FROM user_cpcs ORDER BY cpc ASC")?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(row.get(0)?);
        }
        Ok(out)
    }

    pub fn remove_cpc(&self, cpc: &str) -> Result<(), StoreError> {
        self.conn
            .execute("DELETE FROM user_cpcs WHERE cpc = ?1", params![cpc])?;
        Ok(())
    }

    // --- alertas ---
    /// Devuelve true solo si la alerta se inserto (no era duplicada).
    pub fn insert_alert(&self, ocid: &str, cpc: &str) -> Result<bool, StoreError> {
        let afectadas = self.conn.execute(
            "INSERT OR IGNORE INTO alerts(ocid, cpc, leida, creada_en) VALUES (?1, ?2, 0, ?3)",
            params![ocid, cpc, ahora()],
        )?;
        Ok(afectadas > 0)
    }

    pub fn mark_alert_read(&self, id: i64) -> Result<(), StoreError> {
        self.conn
            .execute("UPDATE alerts SET leida = 1 WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn mark_all_alerts_read(&self) -> Result<(), StoreError> {
        self.conn.execute("UPDATE alerts SET leida = 1", [])?;
        Ok(())
    }

    pub fn list_alerts(&self) -> Result<Vec<Alert>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ocid, cpc, leida, creada_en FROM alerts ORDER BY creada_en DESC, id DESC",
        )?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(Alert {
                id: row.get(0)?,
                ocid: row.get(1)?,
                cpc: row.get(2)?,
                leida: row.get::<_, i64>(3)? != 0,
                creada_en: row.get(4)?,
            });
        }
        Ok(out)
    }

    // --- pipeline ---
    pub fn create_card(
        &self,
        ocid: &str,
        titulo: &str,
        monto_usd: Option<f64>,
        columna: &str,
        notas: &str,
        responsable: &str,
    ) -> Result<PipelineCard, StoreError> {
        validar_columna(columna)?;
        let ts = ahora();
        self.conn.execute(
            "INSERT INTO pipeline_cards(ocid, titulo, monto_usd, columna, notas, responsable, creada_en, actualizada_en)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![ocid, titulo, monto_usd, columna, notas, responsable, ts],
        )?;
        let id = self.conn.last_insert_rowid();
        match self.get_card(id)? {
            Some(card) => Ok(card),
            None => Err(StoreError::NoEncontrada(format!("tarjeta {id}"))),
        }
    }

    pub fn update_card(
        &self,
        id: i64,
        titulo: &str,
        monto_usd: Option<f64>,
        columna: &str,
        notas: &str,
        responsable: &str,
    ) -> Result<PipelineCard, StoreError> {
        validar_columna(columna)?;
        let afectadas = self.conn.execute(
            "UPDATE pipeline_cards SET titulo = ?1, monto_usd = ?2, columna = ?3, notas = ?4, responsable = ?5, actualizada_en = ?6
             WHERE id = ?7",
            params![titulo, monto_usd, columna, notas, responsable, ahora(), id],
        )?;
        if afectadas == 0 {
            return Err(StoreError::NoEncontrada(format!("tarjeta {id}")));
        }
        match self.get_card(id)? {
            Some(card) => Ok(card),
            None => Err(StoreError::NoEncontrada(format!("tarjeta {id}"))),
        }
    }

    pub fn move_card(&self, id: i64, columna: &str) -> Result<PipelineCard, StoreError> {
        validar_columna(columna)?;
        let afectadas = self.conn.execute(
            "UPDATE pipeline_cards SET columna = ?1, actualizada_en = ?2 WHERE id = ?3",
            params![columna, ahora(), id],
        )?;
        if afectadas == 0 {
            return Err(StoreError::NoEncontrada(format!("tarjeta {id}")));
        }
        match self.get_card(id)? {
            Some(card) => Ok(card),
            None => Err(StoreError::NoEncontrada(format!("tarjeta {id}"))),
        }
    }

    pub fn list_cards(&self) -> Result<Vec<PipelineCard>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ocid, titulo, monto_usd, columna, notas, responsable, creada_en, actualizada_en FROM pipeline_cards ORDER BY creada_en ASC, id ASC",
        )?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(card_desde_fila(row)?);
        }
        Ok(out)
    }

    pub fn get_card(&self, id: i64) -> Result<Option<PipelineCard>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ocid, titulo, monto_usd, columna, notas, responsable, creada_en, actualizada_en FROM pipeline_cards WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        match rows.next()? {
            Some(row) => Ok(Some(card_desde_fila(row)?)),
            None => Ok(None),
        }
    }

    // --- adjuntos (solo filas) ---
    pub fn add_attachment(
        &self,
        card_id: i64,
        nombre_local: &str,
        ruta_relativa: &str,
        tamano: i64,
    ) -> Result<Attachment, StoreError> {
        self.conn.execute(
            "INSERT INTO attachments(card_id, nombre_local, ruta_relativa, tamano) VALUES (?1, ?2, ?3, ?4)",
            params![card_id, nombre_local, ruta_relativa, tamano],
        )?;
        Ok(Attachment {
            id: self.conn.last_insert_rowid(),
            card_id,
            nombre_local: nombre_local.to_string(),
            ruta_relativa: ruta_relativa.to_string(),
            tamano,
        })
    }

    pub fn list_attachments(&self, card_id: i64) -> Result<Vec<Attachment>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, card_id, nombre_local, ruta_relativa, tamano FROM attachments WHERE card_id = ?1 ORDER BY id ASC",
        )?;
        let mut rows = stmt.query(params![card_id])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(attachment_desde_fila(row)?);
        }
        Ok(out)
    }

    /// Copia exacta de la BD en `destino` vía `VACUUM INTO` (el destino no
    /// debe existir; SQLite falla si ya existe).
    pub fn vacuum_into(&self, destino: &Path) -> Result<(), StoreError> {
        self.conn.execute(
            "VACUUM INTO ?1",
            params![destino.to_string_lossy().into_owned()],
        )?;
        Ok(())
    }

    /// Todos los adjuntos, ordenados por `card_id, id`.
    pub fn list_all_attachments(&self) -> Result<Vec<Attachment>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, card_id, nombre_local, ruta_relativa, tamano FROM attachments ORDER BY card_id ASC, id ASC",
        )?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(attachment_desde_fila(row)?);
        }
        Ok(out)
    }

    /// Devuelve el adjunto por id, o `None` si no existe la fila.
    pub fn get_attachment(&self, id: i64) -> Result<Option<Attachment>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, card_id, nombre_local, ruta_relativa, tamano FROM attachments WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        match rows.next()? {
            Some(row) => Ok(Some(attachment_desde_fila(row)?)),
            None => Ok(None),
        }
    }

    /// Borra la fila del adjunto (no toca archivos). Devuelve `true` solo
    /// si se borró una fila.
    pub fn delete_attachment(&self, id: i64) -> Result<bool, StoreError> {
        let afectadas = self
            .conn
            .execute("DELETE FROM attachments WHERE id = ?1", params![id])?;
        Ok(afectadas > 0)
    }

    // --- cache de busqueda ---
    pub fn cache_put(&self, clave: &str, respuesta_json: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO search_cache(clave, respuesta_json, guardada_en) VALUES (?1, ?2, ?3)
             ON CONFLICT(clave) DO UPDATE SET respuesta_json = excluded.respuesta_json, guardada_en = excluded.guardada_en",
            params![clave, respuesta_json, ahora()],
        )?;
        Ok(())
    }

    pub fn cache_get(&self, clave: &str) -> Result<Option<CacheEntry>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT respuesta_json, guardada_en FROM search_cache WHERE clave = ?1")?;
        let mut rows = stmt.query(params![clave])?;
        match rows.next()? {
            Some(row) => Ok(Some(CacheEntry {
                respuesta_json: row.get(0)?,
                guardada_en: row.get(1)?,
            })),
            None => Ok(None),
        }
    }

    // --- favoritos locales (infimas) ---
    /// Favoritos guardados, más recientes primero (`creado_en DESC, ocid ASC`).
    pub fn list_favorites(&self) -> Result<Vec<Favorite>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT ocid, titulo, entidad, monto_usd, fecha, tipo_proceso, creado_en FROM favorites ORDER BY creado_en DESC, ocid ASC",
        )?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(Favorite {
                ocid: row.get(0)?,
                titulo: row.get(1)?,
                entidad: row.get(2)?,
                monto_usd: row.get(3)?,
                fecha: row.get(4)?,
                tipo_proceso: row.get(5)?,
                creado_en: row.get(6)?,
            });
        }
        Ok(out)
    }

    /// Alterna un favorito: si el OCID ya existe se borra (`Ok(false)`);
    /// si no, se inserta el snapshot con `creado_en = ahora()` (`Ok(true)`).
    pub fn toggle_favorite(&self, fav: &NuevoFavorite) -> Result<bool, StoreError> {
        let existe: bool = {
            let mut stmt = self
                .conn
                .prepare("SELECT 1 FROM favorites WHERE ocid = ?1")?;
            let mut rows = stmt.query(params![fav.ocid])?;
            rows.next()?.is_some()
        };
        if existe {
            self.conn
                .execute("DELETE FROM favorites WHERE ocid = ?1", params![fav.ocid])?;
            Ok(false)
        } else {
            self.conn.execute(
                "INSERT INTO favorites(ocid, titulo, entidad, monto_usd, fecha, tipo_proceso, creado_en) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    fav.ocid,
                    fav.titulo,
                    fav.entidad,
                    fav.monto_usd,
                    fav.fecha,
                    fav.tipo_proceso,
                    ahora()
                ],
            )?;
            Ok(true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn ruta_temp(dir: &tempfile::TempDir) -> PathBuf {
        dir.path().join("test.db")
    }

    #[test]
    fn roundtrip_persiste_tras_reabrir() {
        let dir = tempfile::tempdir().unwrap();
        let ruta = ruta_temp(&dir);
        let card_id;
        {
            let store = Store::open_en(&ruta).unwrap();
            store.add_cpc("12345").unwrap();
            store.add_cpc("12345").unwrap(); // OR IGNORE
            let card = store
                .create_card(
                    "OCID-1",
                    "Titulo uno",
                    Some(1500.5),
                    "interesado",
                    "notas",
                    "ana",
                )
                .unwrap();
            card_id = card.id;
            assert_eq!(card.ocid, "OCID-1");
        }
        let store = Store::open_en(&ruta).unwrap();
        assert_eq!(store.list_cpcs().unwrap(), vec!["12345".to_string()]);
        let cards = store.list_cards().unwrap();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].titulo, "Titulo uno");
        assert_eq!(cards[0].monto_usd, Some(1500.5));
        let got = store.get_card(card_id).unwrap().unwrap();
        assert_eq!(got.id, card_id);
        assert_eq!(got.columna, "interesado");
        assert_eq!(got.notas, "notas");
        assert_eq!(got.responsable, "ana");
        assert!(store.get_card(99999).unwrap().is_none());
        store.remove_cpc("12345").unwrap();
        assert!(store.list_cpcs().unwrap().is_empty());
    }

    #[test]
    fn alertas_duplicadas_y_marcar_leidas() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_en(&ruta_temp(&dir)).unwrap();
        assert!(store.insert_alert("OCID-9", "111").unwrap());
        assert!(!store.insert_alert("OCID-9", "111").unwrap());
        assert!(store.insert_alert("OCID-9", "222").unwrap());
        let alerts = store.list_alerts().unwrap();
        assert_eq!(alerts.len(), 2);
        assert!(!alerts[0].leida);
        store.mark_alert_read(alerts[0].id).unwrap();
        let alerts = store.list_alerts().unwrap();
        assert!(alerts[0].leida);
        store.mark_all_alerts_read().unwrap();
        let alerts = store.list_alerts().unwrap();
        assert!(alerts.iter().all(|a| a.leida));
    }

    #[test]
    fn mover_columna_invalida_falla_y_valida_persiste() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_en(&ruta_temp(&dir)).unwrap();
        let card = store
            .create_card("OCID-2", "T", None, "interesado", "", "")
            .unwrap();
        let prev = card.actualizada_en.clone();
        let err = store.move_card(card.id, "columna-falsa").unwrap_err();
        assert!(matches!(err, StoreError::ColumnaInvalida(ref c) if c == "columna-falsa"));
        let moved = store.move_card(card.id, "preparando").unwrap();
        assert_eq!(moved.columna, "preparando");
        assert!(moved.actualizada_en >= prev);
        let reloaded = store.get_card(card.id).unwrap().unwrap();
        assert_eq!(reloaded.columna, "preparando");
        // update_card invalid column + missing id
        assert!(matches!(
            store.update_card(card.id, "X", None, "nope", "", ""),
            Err(StoreError::ColumnaInvalida(_))
        ));
        assert!(matches!(
            store.update_card(424242, "X", None, "ganado", "", ""),
            Err(StoreError::NoEncontrada(_))
        ));
        assert!(matches!(
            store.create_card("O", "X", None, "nope", "", ""),
            Err(StoreError::ColumnaInvalida(_))
        ));
        let upd = store
            .update_card(card.id, "Nuevo titulo", Some(10.0), "enviada", "n", "r")
            .unwrap();
        assert_eq!(upd.titulo, "Nuevo titulo");
        assert_eq!(upd.columna, "enviada");
    }

    #[test]
    fn cache_upsert_sobrescribe() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_en(&ruta_temp(&dir)).unwrap();
        assert!(store.cache_get("k").unwrap().is_none());
        store.cache_put("k", "{\"a\":1}").unwrap();
        let e = store.cache_get("k").unwrap().unwrap();
        assert_eq!(e.respuesta_json, "{\"a\":1}");
        assert!(!e.guardada_en.is_empty());
        store.cache_put("k", "{\"a\":2}").unwrap();
        let e = store.cache_get("k").unwrap().unwrap();
        assert_eq!(e.respuesta_json, "{\"a\":2}");
    }

    #[test]
    fn settings_set_get_sobrescribe() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_en(&ruta_temp(&dir)).unwrap();
        assert!(store.get_setting("ausente").unwrap().is_none());
        store.set_setting("tema", "oscuro").unwrap();
        assert_eq!(
            store.get_setting("tema").unwrap().as_deref(),
            Some("oscuro")
        );
        store.set_setting("tema", "claro").unwrap();
        assert_eq!(store.get_setting("tema").unwrap().as_deref(), Some("claro"));
    }

    #[test]
    fn inyeccion_sql_se_guarda_verbatim() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_en(&ruta_temp(&dir)).unwrap();
        let titulo = "x'); DROP TABLE pipeline_cards;--";
        store.add_cpc("12'34").unwrap();
        let card = store
            .create_card("OC'ID", titulo, None, "interesado", "", "")
            .unwrap();
        assert!(store.insert_alert("OC'ID", "12'34").unwrap());
        assert_eq!(store.get_card(card.id).unwrap().unwrap().titulo, titulo);
        // Tables still exist and work:
        assert_eq!(store.list_cards().unwrap().len(), 1);
        assert_eq!(store.list_cpcs().unwrap(), vec!["12'34".to_string()]);
        assert_eq!(store.list_alerts().unwrap().len(), 1);
        let att = store
            .add_attachment(card.id, "a.pdf", "adjuntos/a.pdf", 123)
            .unwrap();
        assert_eq!(att.card_id, card.id);
        assert_eq!(store.list_attachments(card.id).unwrap().len(), 1);
        // FK violation surfaces as error, not panic:
        assert!(store.add_attachment(99999, "b.pdf", "b.pdf", 1).is_err());
    }

    #[test]
    fn adjunto_get_y_delete() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_en(&ruta_temp(&dir)).unwrap();
        let card = store
            .create_card("OCID-ADJ", "T", None, "interesado", "", "")
            .unwrap();
        // get de id inexistente → None.
        assert!(store.get_attachment(99999).unwrap().is_none());

        let att = store
            .add_attachment(
                card.id,
                "contrato.pdf",
                "attachments/1/abc-contrato.pdf",
                2048,
            )
            .unwrap();
        // add + get roundtrip.
        let got = store.get_attachment(att.id).unwrap().expect("debe existir");
        assert_eq!(got, att);
        assert_eq!(got.card_id, card.id);
        assert_eq!(got.nombre_local, "contrato.pdf");
        assert_eq!(got.ruta_relativa, "attachments/1/abc-contrato.pdf");
        assert_eq!(got.tamano, 2048);

        // delete existente → true y get posterior → None.
        assert!(store.delete_attachment(att.id).unwrap());
        assert!(store.get_attachment(att.id).unwrap().is_none());
        assert!(store.list_attachments(card.id).unwrap().is_empty());

        // delete de id inexistente (ya borrado) → false.
        assert!(!store.delete_attachment(att.id).unwrap());
    }

    #[test]
    fn vacuum_into_crea_copia_con_tarjeta() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_en(&ruta_temp(&dir)).unwrap();
        store
            .create_card("OCID-VAC", "Titulo copia", None, "interesado", "", "")
            .unwrap();
        let destino = dir.path().join("copia.sqlite3");
        store.vacuum_into(&destino).unwrap();
        let copia = Store::open_en(&destino).unwrap();
        let cards = copia.list_cards().unwrap();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].titulo, "Titulo copia");
        // list_all_attachments vacío en una BD sin adjuntos.
        assert!(copia.list_all_attachments().unwrap().is_empty());
    }

    #[test]
    fn mover_tarjeta_persiste_tras_reabrir() {
        let dir = tempfile::tempdir().unwrap();
        let ruta = ruta_temp(&dir);
        let card_id;
        {
            let store = Store::open_en(&ruta).unwrap();
            let card = store
                .create_card("OCID-MOV", "T", None, "interesado", "", "")
                .unwrap();
            card_id = card.id;
            store.move_card(card.id, "preparando").unwrap();
        }
        let store = Store::open_en(&ruta).unwrap();
        assert_eq!(
            store.get_card(card_id).unwrap().unwrap().columna,
            "preparando"
        );
    }

    fn fav_fake(ocid: &str) -> NuevoFavorite {
        NuevoFavorite {
            ocid: ocid.to_string(),
            titulo: Some("Titulo favorito".to_string()),
            entidad: Some("ENTIDAD X".to_string()),
            monto_usd: Some(123.5),
            fecha: Some("2026-02-04T00:00:00-05:00".to_string()),
            tipo_proceso: Some("Contratacion directa".to_string()),
        }
    }

    #[test]
    fn favorito_toggle_agrega_y_quita() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_en(&ruta_temp(&dir)).unwrap();
        assert!(store.list_favorites().unwrap().is_empty());

        // Add → true + list contiene el snapshot con creado_en estampado.
        assert!(store.toggle_favorite(&fav_fake("OCID-FAV")).unwrap());
        let lista = store.list_favorites().unwrap();
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].ocid, "OCID-FAV");
        assert_eq!(lista[0].titulo.as_deref(), Some("Titulo favorito"));
        assert_eq!(lista[0].entidad.as_deref(), Some("ENTIDAD X"));
        assert_eq!(lista[0].monto_usd, Some(123.5));
        assert_eq!(lista[0].fecha.as_deref(), Some("2026-02-04T00:00:00-05:00"));
        assert_eq!(
            lista[0].tipo_proceso.as_deref(),
            Some("Contratacion directa")
        );
        assert!(!lista[0].creado_en.is_empty());

        // Toggle otra vez → false + lista vacía.
        assert!(!store.toggle_favorite(&fav_fake("OCID-FAV")).unwrap());
        assert!(store.list_favorites().unwrap().is_empty());
    }

    #[test]
    fn favorito_listado_ordena_creado_en_desc_ocid_asc() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_en(&ruta_temp(&dir)).unwrap();
        // Mismo creado_en probable (insert seguidos): empate → ocid ASC;
        // si el reloj cruza un segundo, el más reciente va primero.
        store.toggle_favorite(&fav_fake("ocid-b")).unwrap();
        store.toggle_favorite(&fav_fake("ocid-a")).unwrap();
        store.toggle_favorite(&fav_fake("ocid-c")).unwrap();
        let lista = store.list_favorites().unwrap();
        let ocids: Vec<&str> = lista.iter().map(|f| f.ocid.as_str()).collect();
        // Orden válido: creado_en DESC y, a igual marca, ocid ASC.
        for w in lista.windows(2) {
            assert!(w[0].creado_en >= w[1].creado_en, "creado_en DESC");
            if w[0].creado_en == w[1].creado_en {
                assert!(w[0].ocid < w[1].ocid, "desempate ocid ASC");
            }
        }
        assert_eq!(ocids.len(), 3);
        // Sin empate de marca, el orden es estrictamente el inverso al de
        // inserción (todos insertados en el mismo segundo ⇒ ocid ASC).
        if lista[0].creado_en == lista[2].creado_en {
            assert_eq!(ocids, vec!["ocid-a", "ocid-b", "ocid-c"]);
        }
    }
}
