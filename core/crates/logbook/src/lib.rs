//! Log dei QSO su SQLite.

pub mod adif;
pub mod conferme;
pub mod log4om;
pub mod qsl;
pub mod qsl_manager;
pub mod statistiche;

pub use qsl::QslStatus;

use std::{
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use aurora_core::{
    adif::{parse_records, unix_ms, AdifQso},
    QsoRecord,
};
use rusqlite::{OptionalExtension, params, Connection};

#[derive(Debug)]
pub enum LogError {
    Storage(String),
}

impl std::fmt::Display for LogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LogError::Storage(e) => write!(f, "errore del log: {e}"),
        }
    }
}

impl std::error::Error for LogError {}

impl From<rusqlite::Error> for LogError {
    fn from(e: rusqlite::Error) -> Self {
        LogError::Storage(e.to_string())
    }
}

/// Un QSO e' lo stesso se la stazione, la banda, il modo e il giorno coincidono e l'inizio differisce di meno di due minuti.
const DUPLICATE_WINDOW_SECS: u64 = 120;

/// Secondi dalla mezzanotte da un orario `HHMMSS` (valori mancanti o non validi valgono 0).
fn seconds_of_day(t: &str) -> u64 {
    let n = |i: usize| t.get(i..i + 2).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    n(0) * 3600 + n(2) * 60 + n(4)
}

/// Esito di [`Logbook::add_received`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Received {
    /// QSO nuovo, aggiunto con questo numero.
    Added(i64),
    /// Lo stesso QSO c'era gia' ed e' rimasto com'era.
    Present(i64),
    /// Lo stesso QSO c'era gia': gli sono stati aggiunti campi che mancavano (locatore, rapporti, nome...).
    Completed(i64),
}

/// L'inizio del QSO in ms Unix: `time_on_unix_ms`, se no la fine, se no adesso.
fn qso_start_ms(q: &QsoRecord) -> u64 {
    if q.time_on_unix_ms > 0 {
        q.time_on_unix_ms
    } else if q.time_off_unix_ms > 0 {
        q.time_off_unix_ms
    } else {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
    }
}

/// Scrive un QSO nel log (`source`: vuoto = Aurora). La data e' quella dell'inizio del QSO (JTDX: `QSO_DATE`), se nota.
fn insert_qso(conn: &Connection, q: &QsoRecord, source: &str) -> Result<i64, LogError> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let date = if q.time_on_unix_ms > 0 { adif::utc_date(q.time_on_unix_ms / 1000) } else { adif::utc_date(now) };
    let (_, time_on, date_off, time_off) = adif::qso_times(q, &date);
    conn.execute(
        "INSERT INTO qso (call, grid, band, mode, freq_hz, rst_sent, rst_rcvd, time_ms, date, time_on, date_off, time_off, state, name, qth, comment, exch_sent, exch_rcvd, source, qsl_sent, qsl_rcvd, confirmed)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)",
        params![
            q.call.to_uppercase(),
            q.grid,
            q.band,
            q.mode,
            q.freq_hz as i64,
            q.rst_sent,
            q.rst_rcvd,
            q.time_ms as i64,
            date,
            time_on,
            date_off,
            time_off,
            q.state.trim().to_uppercase(),
            q.name.trim(),
            q.qth.trim(),
            q.comment.trim(),
            q.exch_sent.trim(),
            q.exch_rcvd.trim(),
            source.trim(),
            qsl_flag(&q.qsl_sent),
            qsl_flag(&q.qsl_rcvd),
            // la QSL di carta ricevuta conferma il QSO; senza, la conferma resta da sapere
            match qsl_flag(&q.qsl_rcvd) {
                "Y" => Some(1i64),
                "" => None,
                _ => Some(0i64),
            }
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Le scelte di un'importazione ADIF; di fabbrica tutto spento (come prima).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImportOptions {
    /// I doppioni aggiornano le conferme del QSO gia' presente (#213).
    pub update_confirmations: bool,
}

/// Porta nel QSO `id` le conferme ricevute del record ADIF (`Y` o `V`) per i servizi che confermano (QSL, eQSL, LoTW, QRZ.com) e che nel
/// log non sono ancora `Y`; data e via si scrivono solo se il log non le ha. Non toglie mai nulla. Vero se almeno una conferma e' nuova.
/// La colonna `confirmed` la ricalcolano i trigger.
fn add_confirmations(conn: &Connection, id: i64, record: &std::collections::HashMap<String, String>) -> Result<bool, LogError> {
    let get = |k: &str| if k.is_empty() { String::new() } else { record.get(k).map(|v| v.trim().to_string()).unwrap_or_default() };
    let mut changed = false;
    for svc in qsl::SERVICES.iter().filter(|s| s.confirms && !s.rcvd.is_empty()) {
        if !matches!(get(svc.rcvd).to_ascii_uppercase().as_str(), "Y" | "V") {
            continue;
        }
        let sql = format!(
            "UPDATE qso SET {k}_rcvd = 'Y', {k}_rdate = CASE WHEN {k}_rdate = '' THEN ?1 ELSE {k}_rdate END, {k}_rvia = CASE WHEN {k}_rvia = '' THEN ?2 ELSE {k}_rvia END
             WHERE id = ?3 AND {k}_rcvd <> 'Y'",
            k = svc.key
        );
        let via = if svc.rcvd_via.is_empty() { "" } else { qsl::via_flag(&get(svc.rcvd_via)) };
        changed |= conn.execute(&sql, params![qsl::date_flag(&get(svc.rcvd_date)), via, id])? > 0;
    }
    Ok(changed)
}

/// Esito di un'importazione ADIF.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct ImportReport {
    /// Record trovati nel file.
    pub read: usize,
    /// QSO aggiunti al log.
    pub added: usize,
    /// QSO gia' presenti (o ripetuti nel file): non aggiunti.
    pub duplicates: usize,
    /// Doppioni a cui l'importazione ha aggiunto conferme (LoTW, QSL, eQSL, QRZ.com) che il log non aveva; sempre 0 se la scelta
    /// «aggiorna le conferme dei QSO gia' presenti» e' spenta (#213).
    pub confirmed: usize,
    /// Record scartati: senza nominativo, banda o data valida.
    pub skipped: usize,
    /// I record non importati (doppioni e scartati), nell'ordine del file; al massimo [`MAX_REJECTED`] voci.
    pub rejected: Vec<RejectedRecord>,
    /// Vero se i record non importati erano piu' di [`MAX_REJECTED`]: l'elenco e' tagliato, i conteggi restano esatti.
    pub truncated: bool,
}

/// Quante voci dei record non importati si conservano nel rapporto.
pub const MAX_REJECTED: usize = 5000;

/// Perche' un record del file non e' stato importato.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectReason {
    /// QSO gia' nel log (o ripetuto prima nello stesso file).
    Duplicate,
    /// Manca il nominativo, la banda (o la frequenza) o la data.
    MissingCallBandOrDate,
    /// Data o ora non valida.
    InvalidDate,
}

/// Un record del file ADIF non importato, con i dati per riconoscerlo.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RejectedRecord {
    /// Numero d'ordine del record nel file (da 1).
    pub index: usize,
    pub reason: RejectReason,
    pub call: String,
    pub band: String,
    pub mode: String,
    /// `QSO_DATE` com'e' nel file.
    pub date: String,
    /// `TIME_ON` com'e' nel file.
    pub time_on: String,
    /// Per i doppioni: data e ora (`AAAAMMGG`, `HHMMSS`) del QSO gia' presente con cui coincide.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub existing_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub existing_time_on: Option<String>,
}

impl ImportReport {
    /// Annota un record non importato; `q` e' il QSO gia' letto (per banda e modo normalizzati), se il record era leggibile.
    fn reject(
        &mut self,
        record: &std::collections::HashMap<String, String>,
        index: usize,
        reason: RejectReason,
        q: Option<&AdifQso>,
        existing: Option<(String, String)>,
    ) {
        if self.rejected.len() >= MAX_REJECTED {
            self.truncated = true;
            return;
        }
        let get = |k: &str| record.get(k).map(|s| s.trim().to_string()).unwrap_or_default();
        let (existing_date, existing_time_on) = existing.map_or((None, None), |(d, t)| (Some(d), Some(t)));
        let (band, mode) = match q {
            Some(q) => (q.band.clone(), q.mode.clone()),
            None => {
                let sub = get("SUBMODE");
                (get("BAND").to_lowercase(), if sub.is_empty() { get("MODE").to_uppercase() } else { sub.to_uppercase() })
            }
        };
        self.rejected.push(RejectedRecord {
            index,
            reason,
            call: get("CALL").to_uppercase(),
            band,
            mode,
            date: get("QSO_DATE"),
            time_on: get("TIME_ON"),
            existing_date,
            existing_time_on,
        });
    }
}

/// Un QSO del log interno com'e' salvato, con il suo numero: per l'elenco della pagina di esportazione.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct LogEntry {
    pub id: i64,
    /// `AAAAMMGG` (UTC, inizio del QSO).
    pub date: String,
    /// `HHMMSS` (UTC, inizio del QSO).
    pub time: String,
    pub call: String,
    /// In minuscolo, come nell'ADIF (`20m`).
    pub band: String,
    /// In maiuscolo (`FT8`).
    pub mode: String,
    pub freq_hz: u64,
    pub rst_sent: String,
    pub rst_rcvd: String,
    pub grid: String,
    /// Nome e QTH del corrispondente (vuoti se il log non li ha).
    pub name: String,
    pub qth: String,
    /// Lo stato (USA, campo ADIF STATE: `OH`, `TX`), in maiuscolo; vuoto se il log non lo ha.
    #[serde(default)]
    pub state: String,
    /// QSL di carta inviata e ricevuta (campi ADIF QSL_SENT e QSL_RCVD): `Y`, `N` o vuoto (non indicato). Con QSL ricevuta `Y` il QSO
    /// conta come confermato.
    #[serde(default)]
    pub qsl_sent: String,
    #[serde(default)]
    pub qsl_rcvd: String,
    /// Il commento del QSO (vuoto per i QSO registrati prima che il log lo conservasse).
    pub comment: String,
    /// Da dove arriva il QSO: vuoto = fatto in Aurora; altrimenti il programma di log che lo ha mandato (ricevitore dei QSO, `qso_export::inbound`).
    #[serde(default)]
    pub source: String,
    /// Inviata e ricevuta per servizio (QSL di carta, eQSL, LoTW, QRZ.com, HamQTH, HRDLog, Club Log), nell'ordine di [`qsl::SERVICES`].
    /// La QSL di carta e' la stessa di `qsl_sent`/`qsl_rcvd`.
    #[serde(default)]
    pub services: Vec<QslStatus>,
    /// Confermato: almeno una tra QSL di carta, eQSL, LoTW e QRZ.com ricevuta `Y` (calcolato dal log).
    #[serde(default)]
    pub confirmed: bool,
}

/// Le colonne di un `LogEntry`, nell'ordine di `entry_from_row`.
static ENTRY_COLUMNS: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!("id, date, time_on, call, band, mode, freq_hz, rst_sent, rst_rcvd, grid, name, qth, comment, source, state, qsl_sent, qsl_rcvd, {}, confirmed", qsl::columns().join(", "))
});

fn entry_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<LogEntry> {
    Ok(LogEntry {
        id: r.get(0)?,
        date: r.get(1)?,
        time: r.get(2)?,
        call: r.get(3)?,
        band: r.get::<_, String>(4)?.to_lowercase(),
        mode: r.get::<_, String>(5)?.to_uppercase(),
        freq_hz: r.get::<_, i64>(6)?.max(0) as u64,
        rst_sent: r.get(7)?,
        rst_rcvd: r.get(8)?,
        grid: r.get(9)?,
        name: r.get(10)?,
        qth: r.get(11)?,
        comment: r.get(12)?,
        source: r.get(13)?,
        state: r.get(14)?,
        qsl_sent: r.get(15)?,
        qsl_rcvd: r.get(16)?,
        services: qsl::from_row(r, 17)?,
        confirmed: r.get::<_, Option<i64>>(17 + qsl::SERVICES.len() * qsl::PARTS.len())? == Some(1),
    })
}

/// I valori nuovi di un QSO corretto a mano: tutti i campi che si possono cambiare, gia' controllati da chi chiama.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEdit {
    pub call: String,
    /// `AAAAMMGG` (UTC, inizio del QSO).
    pub date: String,
    /// `HHMMSS` (UTC, inizio del QSO).
    pub time: String,
    pub band: String,
    pub mode: String,
    pub freq_hz: u64,
    pub rst_sent: String,
    pub rst_rcvd: String,
    pub grid: String,
    pub name: String,
    pub qth: String,
    /// Stato USA (ADIF STATE), gia' in maiuscolo; vuoto = nessuno.
    pub state: String,
    /// QSL di carta inviata e ricevuta: `Y`, `N` o vuoto.
    pub qsl_sent: String,
    pub qsl_rcvd: String,
    pub comment: String,
    /// Gli stati per servizio da scrivere (quelli che mancano restano com'erano). Per la QSL di carta inviata e ricevuta valgono
    /// `qsl_sent` e `qsl_rcvd`; da qui si prendono data e via.
    pub services: Vec<QslStatus>,
}

impl LogEdit {
    /// I valori di un QSO com'e' ora: si parte da qui e si cambia solo cio' che serve.
    pub fn from_entry(e: &LogEntry) -> LogEdit {
        LogEdit {
            call: e.call.clone(),
            date: e.date.clone(),
            time: e.time.clone(),
            band: e.band.clone(),
            mode: e.mode.clone(),
            freq_hz: e.freq_hz,
            rst_sent: e.rst_sent.clone(),
            rst_rcvd: e.rst_rcvd.clone(),
            grid: e.grid.clone(),
            name: e.name.clone(),
            qth: e.qth.clone(),
            state: e.state.clone(),
            qsl_sent: e.qsl_sent.clone(),
            qsl_rcvd: e.qsl_rcvd.clone(),
            comment: e.comment.clone(),
            services: e.services.clone(),
        }
    }
}

/// Un QSO corretto: com'era e com'e', con la fine del QSO spostata insieme all'inizio (per correggere anche il file ADIF di Aurora).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogChange {
    pub old: LogEntry,
    pub new: LogEntry,
    /// `AAAAMMGG` e `HHMMSS` della fine del QSO dopo la correzione.
    pub date_off: String,
    pub time_off: String,
}

pub struct Logbook {
    conn: Mutex<Connection>,
    /// Il file del log (`None` in memoria): serve per metterlo da parte con «Nuovo log vuoto».
    path: Option<std::path::PathBuf>,
}

impl Logbook {
    pub fn open(path: &Path) -> Result<Logbook, LogError> {
        let mut book = Self::from_connection(Connection::open(path)?)?;
        book.path = Some(path.to_path_buf());
        Ok(book)
    }

    /// Il file del log (`None` per il log in memoria).
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// «Nuovo log vuoto»: copia tutto il log in `archive` (che non deve esistere) e solo se la copia riesce svuota il log. Non si perde niente:
    /// l'archivio e' un log completo, da riaprire o da cui esportare. Ritorna quanti QSO sono stati messi da parte.
    pub fn archive_and_reset(&self, archive: &Path) -> Result<u64, LogError> {
        if archive.exists() {
            return Err(LogError::Storage(format!("{} esiste gia'", archive.display())));
        }
        let mut conn = self.conn()?;
        conn.execute("VACUUM INTO ?1", [archive.to_string_lossy().as_ref()])?;
        let copied: i64 = Connection::open(archive)?.query_row("SELECT COUNT(*) FROM qso", [], |r| r.get(0))?;
        let tx = conn.transaction()?;
        let present: i64 = tx.query_row("SELECT COUNT(*) FROM qso", [], |r| r.get(0))?;
        if copied != present {
            return Err(LogError::Storage(format!("archivio incompleto: {copied} QSO su {present}")));
        }
        tx.execute("DELETE FROM qso", [])?;
        tx.commit()?;
        Ok(present as u64)
    }

    /// Una copia coerente del log in `path` (che non deve esistere), anche mentre e' aperto: per la copia delle impostazioni.
    pub fn copy_to(&self, path: &Path) -> Result<(), LogError> {
        let conn = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        conn.execute("VACUUM INTO ?1", [path.to_string_lossy().as_ref()])?;
        Ok(())
    }

    pub fn open_in_memory() -> Result<Logbook, LogError> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(conn: Connection) -> Result<Logbook, LogError> {
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < 1 {
            conn.execute_batch(
                "CREATE TABLE qso (
                    id INTEGER PRIMARY KEY,
                    call TEXT NOT NULL,
                    grid TEXT NOT NULL,
                    band TEXT NOT NULL,
                    mode TEXT NOT NULL,
                    freq_hz INTEGER NOT NULL,
                    rst_sent TEXT NOT NULL,
                    rst_rcvd TEXT NOT NULL,
                    time_ms INTEGER NOT NULL,
                    date TEXT NOT NULL
                );
                CREATE INDEX qso_call_band_mode ON qso (call, band, mode);
                PRAGMA user_version = 1;",
            )?;
        }
        if version < 2 {
            // seconda versione: ora di inizio e di fine come nell'ADIF e la conferma (vuota = il log non lo dice), per l'esportazione
            // completa e per non registrare due volte lo stesso QSO quando si importa un file
            conn.execute_batch(
                "ALTER TABLE qso ADD COLUMN time_on TEXT NOT NULL DEFAULT '';
                 ALTER TABLE qso ADD COLUMN date_off TEXT NOT NULL DEFAULT '';
                 ALTER TABLE qso ADD COLUMN time_off TEXT NOT NULL DEFAULT '';
                 ALTER TABLE qso ADD COLUMN confirmed INTEGER;
                 UPDATE qso SET time_on = printf('%02d%02d%02d', (time_ms / 1000) / 3600 % 24, (time_ms / 1000) / 60 % 60, (time_ms / 1000) % 60),
                                date_off = date;
                 UPDATE qso SET time_off = time_on;
                 CREATE INDEX qso_date ON qso (date);
                 PRAGMA user_version = 2;",
            )?;
        }
        if version < 3 {
            // terza versione (0.11.215): lo stato o la provincia del corrispondente (`STATE`), per «nuovo stato»
            conn.execute_batch(
                "ALTER TABLE qso ADD COLUMN state TEXT NOT NULL DEFAULT '';
                 PRAGMA user_version = 3;",
            )?;
        }
        if version < 4 {
            // quarta versione: nome e QTH del corrispondente, per mostrarli nell'elenco dei QSO (pagina dei modi testuali)
            conn.execute_batch(
                "ALTER TABLE qso ADD COLUMN name TEXT NOT NULL DEFAULT '';
                 ALTER TABLE qso ADD COLUMN qth TEXT NOT NULL DEFAULT '';
                 PRAGMA user_version = 4;",
            )?;
        }
        if version < 5 {
            // quinta versione: il commento del QSO, per mostrarlo e correggerlo nella pagina Log
            conn.execute_batch(
                "ALTER TABLE qso ADD COLUMN comment TEXT NOT NULL DEFAULT '';
                 PRAGMA user_version = 5;",
            )?;
        }
        if version < 6 {
            // sesta versione: lo scambio del contest (inviato e ricevuto), per vederlo nel log del contest e per l'ADIF
            conn.execute_batch(
                "ALTER TABLE qso ADD COLUMN exch_sent TEXT NOT NULL DEFAULT '';
                 ALTER TABLE qso ADD COLUMN exch_rcvd TEXT NOT NULL DEFAULT '';
                 PRAGMA user_version = 6;",
            )?;
        }
        if version < 7 {
            // settima versione: da dove arriva il QSO (vuoto = Aurora; altrimenti il log che lo ha mandato al ricevitore dei QSO)
            conn.execute_batch(
                "ALTER TABLE qso ADD COLUMN source TEXT NOT NULL DEFAULT '';
                 PRAGMA user_version = 7;",
            )?;
        }
        if version < 8 {
            // ottava versione: la QSL di carta inviata e ricevuta (`QSL_SENT`, `QSL_RCVD`: Y, N o vuoto)
            conn.execute_batch(
                "ALTER TABLE qso ADD COLUMN qsl_sent TEXT NOT NULL DEFAULT '';
                 ALTER TABLE qso ADD COLUMN qsl_rcvd TEXT NOT NULL DEFAULT '';
                 PRAGMA user_version = 8;",
            )?;
        }
        if version < 9 {
            // nona versione: inviata/ricevuta, data e via per servizio (come Log4OM); `confirmed` calcolato dai trigger
            qsl::migrate_v9(&conn)?;
        }
        Ok(Logbook { conn: Mutex::new(conn), path: None })
    }

    fn conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, LogError> {
        self.conn.lock().map_err(|_| LogError::Storage("lucchetto avvelenato".into()))
    }

    pub fn schema_version(&self) -> Result<i64, LogError> {
        Ok(self.conn()?.query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }

    pub fn add(&self, q: &QsoRecord) -> Result<i64, LogError> {
        let conn = self.conn()?;
        insert_qso(&conn, q, "")
    }

    /// Un QSO arrivato da un altro programma di log (ricevitore dei QSO): si aggiunge solo se il log non ha gia' lo stesso QSO (stesso
    /// nominativo, banda e modo, inizio entro `window_secs`, anche a cavallo della mezzanotte). Se c'e' gia', del QSO arrivato si prendono
    /// solo i campi che nel log sono vuoti (locatore, rapporti, nome, QTH, stato): niente si sovrascrive e niente si raddoppia. Controllo e
    /// scrittura avvengono con il log bloccato: due copie dello stesso QSO arrivate insieme danno un solo QSO.
    pub fn add_received(&self, q: &QsoRecord, window_secs: u64, source: &str) -> Result<Received, LogError> {
        let at = qso_start_ms(q);
        let conn = self.conn()?;
        let mut found: Option<(i64, [String; 6])> = None;
        {
            let mut stmt = conn.prepare(
                "SELECT id, date, time_on, grid, rst_sent, rst_rcvd, name, qth, state FROM qso WHERE call = ?1 AND LOWER(band) = LOWER(?2) AND UPPER(mode) = UPPER(?3)",
            )?;
            let rows = stmt.query_map(params![q.call.trim().to_uppercase(), q.band.trim(), q.mode.trim()], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, [r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?]))
            })?;
            for row in rows {
                let (id, date, time_on, fields) = row?;
                let Some(on) = unix_ms(&date, if time_on.is_empty() { "000000" } else { &time_on }) else { continue };
                if on.abs_diff(at) <= window_secs.saturating_mul(1000) {
                    found = Some((id, fields));
                    break;
                }
            }
        }
        let Some((id, old)) = found else {
            return Ok(Received::Added(insert_qso(&conn, q, source)?));
        };
        let incoming = [q.grid.trim().to_string(), q.rst_sent.trim().to_string(), q.rst_rcvd.trim().to_string(), q.name.trim().to_string(), q.qth.trim().to_string(), q.state.trim().to_uppercase()];
        let next: Vec<String> = old.iter().zip(incoming.iter()).map(|(o, n)| if o.trim().is_empty() && !n.is_empty() { n.clone() } else { o.clone() }).collect();
        if next.iter().zip(old.iter()).all(|(a, b)| a == b) {
            return Ok(Received::Present(id));
        }
        conn.execute(
            "UPDATE qso SET grid = ?1, rst_sent = ?2, rst_rcvd = ?3, name = ?4, qth = ?5, state = ?6 WHERE id = ?7",
            params![next[0], next[1], next[2], next[3], next[4], next[5], id],
        )?;
        Ok(Received::Completed(id))
    }

    pub fn is_dupe(&self, call: &str, band: &str, mode: &str) -> Result<bool, LogError> {
        let found: i64 = self.conn()?.query_row(
            "SELECT COUNT(*) FROM qso WHERE call = ?1 AND band = ?2 AND mode = ?3",
            params![call.to_uppercase(), band, mode],
            |r| r.get(0),
        )?;
        Ok(found > 0)
    }

    /// Gli ultimi `limit` QSO del log interno, dal piu' recente, nella stessa forma del log di Log4OM2 (il pannello Log li mostra uguali).
    /// `country_of` da' il paese di un nominativo (vuoto se non lo conosce).
    pub fn recent_view(&self, limit: usize, country_of: &dyn Fn(&str) -> String) -> Result<log4om::Log4omView, LogError> {
        let total = self.count()?;
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT call, grid, band, mode, rst_sent, rst_rcvd, date, time_on, freq_hz, name, qth, id, exch_sent, exch_rcvd FROM qso ORDER BY date DESC, time_on DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            let (call, grid, band, mode, sent, rcvd, date, time): (String, String, String, String, String, String, String, String) =
                (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?);
            let (freq, name, qth, id): (i64, String, String, i64) = (r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?);
            let (exch_sent, exch_rcvd): (String, String) = (r.get(12)?, r.get(13)?);
            Ok((call, grid, band, mode, sent, rcvd, date, time, freq.max(0) as u64, name, qth, id, exch_sent, exch_rcvd))
        })?;
        let mut qsos = Vec::new();
        for row in rows {
            let (call, grid, band, mode, rst_sent, rst_rcvd, date, time, freq_hz, name, qth, id, exch_sent, exch_rcvd) = row?;
            // «2026-11-01 08:15:00Z» come nel log di Log4OM2
            let d = if date.len() >= 8 { format!("{}-{}-{}", &date[0..4], &date[4..6], &date[6..8]) } else { date.clone() };
            let t = if time.len() >= 4 { format!("{}:{}:{}", &time[0..2], &time[2..4], if time.len() >= 6 { &time[4..6] } else { "00" }) } else { "00:00:00".to_string() };
            let country = country_of(&call);
            qsos.push(log4om::Log4omQso { date: format!("{d} {t}Z"), call, band: band.to_lowercase(), mode: mode.to_uppercase(), rst_sent, rst_rcvd, country, grid, freq_hz, name, qth, id: Some(id), l4id: None, exch_sent, exch_rcvd });
        }
        Ok(log4om::Log4omView { total, qsos })
    }

    pub fn count(&self) -> Result<u64, LogError> {
        let n: i64 = self.conn()?.query_row("SELECT COUNT(*) FROM qso", [], |r| r.get(0))?;
        Ok(n as u64)
    }

    /// Impronta economica del log (numero di QSO, ultimo id, somma delle conferme): cambia se si aggiunge, toglie o conferma un QSO, senza
    /// leggere le righe in memoria. Serve a non rileggere tutto il log a ogni richiesta quando non e' cambiato nulla.
    pub fn fingerprint(&self) -> Result<(u64, i64, i64), LogError> {
        let (n, max_id, confirmed): (i64, i64, i64) = self.conn()?.query_row("SELECT COUNT(*), COALESCE(MAX(id), 0), COALESCE(SUM(confirmed), 0) FROM qso", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok((n as u64, max_id, confirmed))
    }

    /// Tutti i QSO del log, dal piu' vecchio inserito (per la scheda DXCC e per i gia' lavorati).
    pub fn all_qsos(&self) -> Result<Vec<AdifQso>, LogError> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT call, grid, band, mode, freq_hz, rst_sent, rst_rcvd, date, time_on, date_off, time_off, confirmed, state FROM qso ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(AdifQso {
                call: r.get(0)?,
                grid: r.get(1)?,
                band: r.get::<_, String>(2)?.to_lowercase(),
                mode: r.get::<_, String>(3)?.to_uppercase(),
                freq_hz: r.get::<_, i64>(4)?.max(0) as u64,
                rst_sent: r.get(5)?,
                rst_rcvd: r.get(6)?,
                date: r.get(7)?,
                time_on: r.get(8)?,
                date_off: r.get(9)?,
                time_off: r.get(10)?,
                confirmed: r.get::<_, Option<i64>>(11)?.map(|v| v != 0),
                // il log interno e' sempre del proprio nominativo: non conserva con quale
                station_call: String::new(),
                my_grid: String::new(),
                state: r.get::<_, String>(12)?.trim().to_uppercase(),
                dxcc: None,
                country: String::new(),
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Tutti i QSO del log interno, dal piu' recente, con il loro numero (`id`): la pagina di esportazione li elenca e sceglie quali salvare.
    pub fn entries(&self) -> Result<Vec<LogEntry>, LogError> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(&format!("SELECT {} FROM qso ORDER BY date DESC, time_on DESC, id DESC", *ENTRY_COLUMNS))?;
        let rows = stmt.query_map([], entry_from_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Il QSO con questo numero (`None` se non c'e').
    pub fn entry(&self, id: i64) -> Result<Option<LogEntry>, LogError> {
        Ok(self.conn()?.query_row(&format!("SELECT {} FROM qso WHERE id = ?1", *ENTRY_COLUMNS), params![id], entry_from_row).optional()?)
    }

    /// Corregge il QSO con questo numero e ritorna com'era e com'e' (`None` se non c'e': niente cambia). La fine del QSO si sposta con
    /// l'inizio (stessa durata); conferma e stato restano. I valori devono essere gia' controllati: una data o un'ora non valide sono un errore.
    pub fn update(&self, id: i64, edit: &LogEdit) -> Result<Option<LogChange>, LogError> {
        let Some(on) = unix_ms(&edit.date, &edit.time) else {
            return Err(LogError::Storage(format!("data o ora non valide: {} {}", edit.date, edit.time)));
        };
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let Some(old) = tx.query_row(&format!("SELECT {} FROM qso WHERE id = ?1", *ENTRY_COLUMNS), params![id], entry_from_row).optional()? else {
            return Ok(None);
        };
        let (old_date_off, old_time_off): (String, String) = tx.query_row("SELECT date_off, time_off FROM qso WHERE id = ?1", params![id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        // la durata del QSO resta quella di prima (mai piu' di un giorno: oltre e' un dato rovinato)
        let lasted = match (unix_ms(&old.date, &old.time), unix_ms(if old_date_off.is_empty() { &old.date } else { &old_date_off }, &old_time_off)) {
            (Some(a), Some(b)) if b > a && b - a <= 86_400_000 => b - a,
            _ => 0,
        };
        let (date, time) = adif::utc_datetime(on);
        let (date_off, time_off) = adif::utc_datetime(on + lasted);
        tx.execute(
            "UPDATE qso SET call = ?1, grid = ?2, band = ?3, mode = ?4, freq_hz = ?5, rst_sent = ?6, rst_rcvd = ?7, time_ms = ?8, date = ?9, time_on = ?10,
                            date_off = ?11, time_off = ?12, name = ?13, qth = ?14, comment = ?15, state = ?16, qsl_sent = ?17, qsl_rcvd = ?18 WHERE id = ?19",
            params![
                edit.call.trim().to_uppercase(),
                edit.grid.trim(),
                edit.band.trim(),
                edit.mode.trim(),
                edit.freq_hz as i64,
                edit.rst_sent.trim(),
                edit.rst_rcvd.trim(),
                (on % 86_400_000) as i64,
                date,
                time,
                date_off,
                time_off,
                edit.name.trim(),
                edit.qth.trim(),
                edit.comment.trim(),
                edit.state.trim().to_uppercase(),
                qsl_flag(&edit.qsl_sent),
                qsl_flag(&edit.qsl_rcvd),
                id
            ],
        )?;
        // gli stati per servizio: si parte da com'erano e si cambia quello che arriva; la carta inviata/ricevuta viene da qsl_sent/qsl_rcvd.
        // `confirmed` lo ricalcolano i trigger: togliere la carta non toglie LoTW
        let mut services = if old.services.len() == qsl::SERVICES.len() { old.services.clone() } else { qsl::empty() };
        for (slot, svc) in services.iter_mut().zip(qsl::SERVICES.iter()) {
            if let Some(next) = qsl::find(&edit.services, svc.key) {
                *slot = qsl::normalized(svc, next);
            }
            if svc.key == "qsl" {
                slot.sent = qsl_flag(&edit.qsl_sent).to_string();
                slot.rcvd = qsl_flag(&edit.qsl_rcvd).to_string();
            }
        }
        write_services(&tx, id, &services)?;
        let new = tx.query_row(&format!("SELECT {} FROM qso WHERE id = ?1", *ENTRY_COLUMNS), params![id], entry_from_row)?;
        tx.commit()?;
        Ok(Some(LogChange { old, new, date_off, time_off }))
    }

    /// Segna come inviati a un servizio (`lotw`, `qrz`, `clublog`, `hrdlog`, `hamqth`, `eqsl`) i QSO dei record ADIF partiti (stesso
    /// nominativo, banda, giorno e ora di inizio al minuto), con la data `date` (`AAAAMMGG`). Ritorna quanti QSO ha segnato.
    pub fn mark_sent(&self, service: &str, records: &[String], date: &str) -> Result<usize, LogError> {
        let Some(svc) = qsl::SERVICES.iter().find(|s| s.key == service) else { return Ok(0) };
        let conn = self.conn()?;
        let sql = format!(
            "UPDATE qso SET {k}_sent = 'Y', {k}_sdate = ?1 WHERE call = ?2 COLLATE NOCASE AND band = ?3 COLLATE NOCASE AND date = ?4 AND substr(time_on, 1, 4) = ?5",
            k = svc.key
        );
        let mut marked = 0;
        for text in records {
            for r in parse_records(text) {
                let get = |k: &str| r.get(k).map(|v| v.trim().to_string()).unwrap_or_default();
                let (call, band, day, time) = (get("CALL"), get("BAND"), get("QSO_DATE"), get("TIME_ON"));
                if call.is_empty() || day.is_empty() || time.len() < 4 {
                    continue;
                }
                marked += conn.execute(&sql, params![date, call, band, day, &time[..4]])?;
            }
        }
        Ok(marked)
    }

    /// Cancella i QSO con questi id e ritorna quelli cancellati (per toglierli anche dal file ADIF di Aurora). Gli id che non ci sono si saltano.
    pub fn delete(&self, ids: &[i64]) -> Result<Vec<LogEntry>, LogError> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let mut gone = Vec::new();
        for &id in ids {
            let row = tx.query_row(&format!("SELECT {} FROM qso WHERE id = ?1", *ENTRY_COLUMNS), params![id], entry_from_row).optional()?;
            if let Some(e) = row {
                tx.execute("DELETE FROM qso WHERE id = ?1", params![id])?;
                gone.push(e);
            }
        }
        tx.commit()?;
        Ok(gone)
    }

    /// Svuota il log; ritorna quanti QSO c'erano.
    pub fn clear(&self) -> Result<u64, LogError> {
        let n = self.conn()?.execute("DELETE FROM qso", [])?;
        Ok(n as u64)
    }

    /// Il log come file ADIF di JTDX (`wsjtx_log.adi`: stesse righe di `jtdx_file_record`, CR LF), con i QSO tra due date (`AAAAMMGG`, estremi
    /// compresi; `None` = senza limite). Ritorna il testo e quanti QSO contiene.
    pub fn export_jtdx_adif(&self, station: &adif::Station, from: Option<&str>, to: Option<&str>) -> Result<(String, usize), LogError> {
        self.export_jtdx_adif_selected(station, from, to, None)
    }

    /// Come `export_jtdx_adif`, ma con i soli QSO il cui numero (`id`, quello di `entries`) e' in `ids` (`None` = tutti). Un numero che
    /// non c'e' nel log si ignora.
    /// Il log come Cabrillo 3.0 generico (per i contest senza regole in Aurora o per chi lo chiede in un formato solo): una riga `QSO:` per
    /// collegamento con frequenza in kHz, modo `DG` (digitale), data, ora, nominativo, rapporto e locatore inviati e ricevuti.
    /// Stessi filtri di `export_jtdx_adif_selected` (date `AAAAMMGG` comprese, `ids` scelti). Restituisce il testo e il numero di QSO.
    pub fn export_cabrillo_selected(&self, station: &adif::Station, from: Option<&str>, to: Option<&str>, ids: Option<&[i64]>) -> Result<(String, usize), LogError> {
        let wanted: Option<std::collections::HashSet<i64>> = ids.map(|ids| ids.iter().copied().collect());
        let (from, to) = (from.unwrap_or(""), to.unwrap_or(""));
        let mut rows: Vec<LogEntry> = self
            .entries()?
            .into_iter()
            .filter(|e| (from.is_empty() || e.date.as_str() >= from) && (to.is_empty() || e.date.as_str() <= to))
            .filter(|e| wanted.as_ref().is_none_or(|w| w.contains(&e.id)))
            .collect();
        rows.sort_by(|a, b| (a.date.as_str(), a.time.as_str(), a.id).cmp(&(b.date.as_str(), b.time.as_str(), b.id)));
        let me = station.call.trim().to_uppercase();
        let my_grid: String = station.grid.trim().chars().take(4).collect::<String>().to_uppercase();
        let mut out = String::new();
        out.push_str("START-OF-LOG: 3.0\r\n");
        out.push_str(&format!("CALLSIGN: {me}\r\n"));
        out.push_str("CATEGORY-MODE: DIGI\r\n");
        if !my_grid.is_empty() {
            out.push_str(&format!("GRID-LOCATOR: {my_grid}\r\n"));
        }
        out.push_str(&format!("CREATED-BY: Aurora {}\r\n", env!("CARGO_PKG_VERSION")));
        let field = |s: &str, dflt: &str| -> String {
            let t = s.trim().to_uppercase();
            if t.is_empty() { dflt.to_string() } else { t }
        };
        for e in &rows {
            let date = match (e.date.get(0..4), e.date.get(4..6), e.date.get(6..8)) {
                (Some(y), Some(m), Some(d)) => format!("{y}-{m}-{d}"),
                _ => e.date.clone(),
            };
            let hhmm: String = e.time.chars().take(4).collect();
            out.push_str(&format!(
                "QSO: {:>5} DG {date} {hhmm} {:<13} {:>3} {:<6} {:<13} {:>3} {:<6}\r\n",
                e.freq_hz / 1000,
                me,
                field(&e.rst_sent, "-"),
                field(&my_grid, "-"),
                field(&e.call, "-"),
                field(&e.rst_rcvd, "-"),
                field(&e.grid.chars().take(4).collect::<String>(), "-"),
            ));
        }
        out.push_str("END-OF-LOG:\r\n");
        Ok((out, rows.len()))
    }

    pub fn export_jtdx_adif_selected(&self, station: &adif::Station, from: Option<&str>, to: Option<&str>, ids: Option<&[i64]>) -> Result<(String, usize), LogError> {
        let wanted: Option<std::collections::HashSet<i64>> = ids.map(|ids| ids.iter().copied().collect());
        let mut out = String::from(adif::JTDX_FILE_HEADER);
        let mut count = 0;
        let services: std::collections::HashMap<i64, Vec<QslStatus>> = self.entries()?.into_iter().map(|e| (e.id, e.services)).collect();
        for (q, date, id) in self.jtdx_rows(from.unwrap_or(""), to.unwrap_or(""))? {
            if wanted.as_ref().is_some_and(|w| !w.contains(&id)) {
                continue;
            }
            let mut record = adif::jtdx_file_record(&q, station, &date);
            // gli stati degli altri servizi (la carta inviata/ricevuta c'e' gia')
            if let Some(list) = services.get(&id) {
                for (svc, s) in qsl::SERVICES.iter().zip(list) {
                    for (tag, value) in qsl::adif_fields(svc, s) {
                        if tag != "qsl_sent" && tag != "qsl_rcvd" && !value.is_empty() {
                            record = record_with(&record, &tag, &value, false);
                        }
                    }
                }
            }
            out.push_str(&record);
            count += 1;
        }
        Ok((out, count))
    }

    /// Il log di un'attivazione POTA: i QSO iniziati tra `from_ms` e `to_ms` (ms Unix, estremi compresi) nel formato di `wsjtx_log.adi`,
    /// con `<my_sig:4>POTA` e `<my_sig_info>` (il parco) in ogni record; `STATION_CALLSIGN` e `MY_GRIDSQUARE` vengono da `station`.
    /// Restituisce il testo e il numero di QSO.
    pub fn export_pota_activation(&self, station: &adif::Station, park: &str, from_ms: u64, to_ms: u64) -> Result<(String, usize), LogError> {
        let (from_day, to_day) = (adif::utc_date(from_ms / 1000), adif::utc_date(to_ms / 1000));
        let mut out = String::from(adif::JTDX_FILE_HEADER);
        let mut count = 0;
        for (q, date, _) in self.jtdx_rows(&from_day, &to_day)? {
            if q.time_on_unix_ms < from_ms || q.time_on_unix_ms > to_ms {
                continue;
            }
            let record = adif::jtdx_file_record(&q, station, &date);
            let body = record.strip_suffix(" <eor>\r\n").unwrap_or(&record);
            out.push_str(body);
            out.push_str(" <my_sig:4>POTA");
            out.push_str(&format!(" <my_sig_info:{}>{park}", park.len()));
            out.push_str(" <eor>\r\n");
            count += 1;
        }
        Ok((out, count))
    }

    /// La stessa stazione e' gia' a log sulla stessa banda e nello stesso modo nel giorno UTC `date` (`AAAAMMGG`)?
    pub fn is_dupe_on_day(&self, call: &str, band: &str, mode: &str, date: &str) -> Result<bool, LogError> {
        let found: i64 = self.conn()?.query_row(
            "SELECT COUNT(*) FROM qso WHERE call = ?1 AND lower(band) = lower(?2) AND upper(mode) = upper(?3) AND date = ?4",
            params![call.to_uppercase(), band, mode, date],
            |r| r.get(0),
        )?;
        Ok(found > 0)
    }

    /// I QSO tra i giorni `from` e `to` (`AAAAMMGG`, vuoto = senza limite) come `QsoRecord` con inizio e fine in ms, la data e il numero.
    fn jtdx_rows(&self, from: &str, to: &str) -> Result<Vec<(QsoRecord, String, i64)>, LogError> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT call, grid, band, mode, freq_hz, rst_sent, rst_rcvd, date, time_on, date_off, time_off, id, state, qsl_sent, qsl_rcvd FROM qso
             WHERE (?1 = '' OR date >= ?1) AND (?2 = '' OR date <= ?2) ORDER BY date, time_on, id",
        )?;
        let rows = stmt.query_map(params![from, to], |r| {
            let id: i64 = r.get(11)?;
            let (date, time_on, date_off, time_off): (String, String, String, String) = (r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?);
            let on = unix_ms(&date, &time_on).unwrap_or(0);
            let off = unix_ms(if date_off.is_empty() { &date } else { &date_off }, if time_off.is_empty() { &time_on } else { &time_off }).unwrap_or(on);
            Ok((
                QsoRecord {
                    call: r.get(0)?,
                    grid: r.get(1)?,
                    band: r.get(2)?,
                    mode: r.get(3)?,
                    freq_hz: r.get::<_, i64>(4)?.max(0) as u64,
                    rst_sent: r.get(5)?,
                    rst_rcvd: r.get(6)?,
                    time_ms: (on / 1000 % 86_400 * 1000) as u32,
                    time_on_unix_ms: on,
                    time_off_unix_ms: off,
                    state: r.get(12)?,
                    qsl_sent: r.get(13)?,
                    qsl_rcvd: r.get(14)?,
                    ..Default::default()
                },
                date,
                id,
            ))
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// I QSO dal giorno `from` (`AAAAMMGG`) come record ADIF per l'invio UDP (lo stesso di un QSO appena fatto), ognuno con la sua chiave
    /// (nominativo, banda, modo, istante in secondi Unix) per confrontarlo con il log di un altro programma.
    pub fn udp_records_since(&self, station: &adif::Station, from: &str) -> Result<Vec<(String, String, String, u64, String)>, LogError> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            // solo i QSO fatti con Aurora (`source` vuoto): quelli ricevuti da altri programmi di log non devono ripartire verso nessuno
            "SELECT call, grid, band, mode, freq_hz, rst_sent, rst_rcvd, date, time_on, date_off, time_off, state, name, qth, comment, exch_sent, exch_rcvd FROM qso
             WHERE date >= ?1 AND source = '' ORDER BY date, time_on, id",
        )?;
        let rows = stmt.query_map(params![from], |r| {
            let (date, time_on, date_off, time_off): (String, String, String, String) = (r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?);
            let on = unix_ms(&date, &time_on).unwrap_or(0);
            let off = unix_ms(if date_off.is_empty() { &date } else { &date_off }, if time_off.is_empty() { &time_on } else { &time_off }).unwrap_or(on);
            Ok((
                QsoRecord {
                    call: r.get(0)?,
                    grid: r.get(1)?,
                    band: r.get(2)?,
                    mode: r.get(3)?,
                    freq_hz: r.get::<_, i64>(4)?.max(0) as u64,
                    rst_sent: r.get(5)?,
                    rst_rcvd: r.get(6)?,
                    time_ms: (on / 1000 % 86_400 * 1000) as u32,
                    time_on_unix_ms: on,
                    time_off_unix_ms: off,
                    state: r.get(11)?,
                    name: r.get(12)?,
                    qth: r.get(13)?,
                    comment: r.get(14)?,
                    exch_sent: r.get(15)?,
                    exch_rcvd: r.get(16)?,
                    ..Default::default()
                },
                date,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (q, date) = row?;
            let record = adif::jtdx_record_with(&q, station, &date, None);
            out.push((q.call.clone(), q.band.clone(), q.mode.clone(), q.time_on_unix_ms / 1000, record));
        }
        Ok(out)
    }

    /// Aggiunge al log i QSO di un testo ADIF (per esempio il `wsjtx_log.adi` di JTDX). Un QSO gia' presente (stessa stazione, banda e modo,
    /// stesso giorno, inizio entro due minuti) non si aggiunge, neppure se e' ripetuto nel file; un record senza nominativo, banda o data valida
    /// si scarta. Tutto o niente: se la scrittura fallisce il log resta com'era.
    pub fn import_adif(&self, text: &str) -> Result<ImportReport, LogError> {
        self.import_adif_with(text, ImportOptions::default())
    }

    /// Come [`Self::import_adif`], con le scelte dell'importazione. Con `update_confirmations` un doppione (stessa regola) non si aggiunge ma
    /// porta nel QSO gia' presente le conferme ricevute che il file ha (`Y` o `V`) e il log no, con data e via se il log non le ha; una
    /// conferma gia' presente non si tocca e non se ne toglie mai nessuna (#213).
    pub fn import_adif_with(&self, text: &str, options: ImportOptions) -> Result<ImportReport, LogError> {
        let records = parse_records(text);
        let mut report = ImportReport { read: records.len(), ..ImportReport::default() };
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        {
            let mut find = tx.prepare("SELECT id, time_on FROM qso WHERE call = ?1 AND band = ?2 AND mode = ?3 AND date = ?4")?;
            let mut insert = tx.prepare(
                "INSERT INTO qso (call, grid, band, mode, freq_hz, rst_sent, rst_rcvd, time_ms, date, time_on, date_off, time_off, confirmed, state, qsl_sent, qsl_rcvd)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            )?;
            for (i, record) in records.iter().enumerate() {
                let index = i + 1;
                let Some(q) = AdifQso::from_fields(record) else {
                    report.skipped += 1;
                    report.reject(record, index, RejectReason::MissingCallBandOrDate, None, None);
                    continue;
                };
                if unix_ms(&q.date, &q.time_on).is_none() {
                    report.skipped += 1;
                    let reason = if q.date.is_empty() { RejectReason::MissingCallBandOrDate } else { RejectReason::InvalidDate };
                    report.reject(record, index, reason, Some(&q), None);
                    continue;
                }
                let time_on = if q.time_on.is_empty() { "000000".to_string() } else { q.time_on.clone() };
                let at = seconds_of_day(&time_on);
                let known: Vec<(i64, String)> = find.query_map(params![q.call, q.band, q.mode, q.date], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
                if let Some((id, t)) = known.iter().find(|(_, t)| seconds_of_day(t).abs_diff(at) <= DUPLICATE_WINDOW_SECS) {
                    report.duplicates += 1;
                    if options.update_confirmations && add_confirmations(&tx, *id, record)? {
                        report.confirmed += 1;
                    }
                    report.reject(record, index, RejectReason::Duplicate, Some(&q), Some((q.date.clone(), t.clone())));
                    continue;
                }
                let (date_off, time_off) = if q.time_off.is_empty() {
                    (q.date.clone(), time_on.clone())
                } else {
                    (if q.date_off.is_empty() { q.date.clone() } else { q.date_off.clone() }, q.time_off.clone())
                };
                insert.execute(params![
                    q.call,
                    q.grid,
                    q.band,
                    q.mode,
                    q.freq_hz as i64,
                    q.rst_sent,
                    q.rst_rcvd,
                    (at * 1000) as i64,
                    q.date,
                    time_on,
                    date_off,
                    time_off,
                    q.confirmed.map(i64::from),
                    record.get("STATE").map(|s| s.trim().to_uppercase()).unwrap_or_default(),
                    record.get("QSL_SENT").map(|s| qsl_flag(s)).unwrap_or(""),
                    record.get("QSL_RCVD").map(|s| qsl_flag(s)).unwrap_or("")
                ])?;
                write_services(&tx, tx.last_insert_rowid(), &qsl::from_adif(record))?;
                report.added += 1;
            }
        }
        tx.commit()?;
        Ok(report)
    }

    /// Gli stati gia' lavorati (colonna `state`, due lettere), con le bande: per «nuovo stato» e «nuovo stato sulla banda».
    pub fn worked_states(&self) -> Result<Vec<(String, String)>, LogError> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT DISTINCT state, LOWER(band) FROM qso WHERE LENGTH(state) = 2 ORDER BY 1")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn export_adif(&self) -> Result<String, LogError> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT call, grid, band, mode, freq_hz, rst_sent, rst_rcvd, time_ms, date FROM qso ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                QsoRecord {
                    call: r.get(0)?,
                    grid: r.get(1)?,
                    band: r.get(2)?,
                    mode: r.get(3)?,
                    freq_hz: r.get::<_, i64>(4)? as u64,
                    rst_sent: r.get(5)?,
                    rst_rcvd: r.get(6)?,
                    time_ms: r.get::<_, i64>(7)? as u32,
                    time_on_unix_ms: 0,
                    time_off_unix_ms: 0,
                    ..Default::default()
                },
                r.get::<_, String>(8)?,
            ))
        })?;
        let mut out = adif::header();
        for row in rows {
            let (q, date) = row?;
            out.push_str(&adif::record(&q, &date));
        }
        Ok(out)
    }
}

/// Il testo di un file ADIF senza i QSO cancellati dal log (stesso nominativo, data, banda e ora di inizio al minuto); ritorna anche quanti
/// ne ha tolti. Tutto il resto (intestazione, campi in piu', QSO non toccati) resta com'era.
pub fn adif_without(text: &str, gone: &[LogEntry]) -> (String, usize) {
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut start = 0;
    let mut removed = 0;
    // l'intestazione arriva fino a <eoh>
    if let Some(h) = lower.find("<eoh>") {
        start = h + 5;
        out.push_str(&text[..start]);
    }
    while let Some(rel) = lower[start..].find("<eor>") {
        let end = start + rel + 5;
        let record = &text[start..end];
        let field = |name: &str| adif_field(record, name).unwrap_or_default();
        let matches = gone.iter().any(|e| {
            field("call").eq_ignore_ascii_case(&e.call)
                && field("qso_date") == e.date
                && field("band").eq_ignore_ascii_case(&e.band)
                && field("time_on").get(0..4) == e.time.get(0..4)
        });
        if matches {
            removed += 1;
        } else {
            out.push_str(record);
        }
        start = end;
    }
    out.push_str(&text[start..]);
    (out, removed)
}

/// Il valore di un campo ADIF (`<CALL:5>K1ABC`), senza badare a maiuscole e minuscole nel nome.
fn adif_field(record: &str, name: &str) -> Option<String> {
    let lower = record.to_ascii_lowercase();
    let tag = format!("<{name}:");
    let at = lower.find(&tag)? + tag.len();
    let close = at + lower[at..].find('>')?;
    let len: usize = lower[at..close].split(':').next()?.trim().parse().ok()?;
    record.get(close + 1..close + 1 + len).map(|v| v.trim().to_string())
}


/// Un campo di un record ADIF: nome in minuscolo, dove comincia il suo `<` e dove comincia e finisce il valore (in byte).
struct RecordField {
    name: String,
    tag_start: usize,
    value_start: usize,
    value_end: usize,
}

/// I campi di un record ADIF, uno dopo l'altro: la lunghezza dichiarata dice dove finisce il valore, cosi' un `<` dentro un commento
/// non si scambia per un campo.
fn record_fields(record: &str) -> Vec<RecordField> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(rel) = record.get(i..).and_then(|rest| rest.find('<')) {
        let tag_start = i + rel;
        let Some(close) = record[tag_start..].find('>').map(|c| tag_start + c) else { break };
        i = close + 1;
        let mut parts = record[tag_start + 1..close].split(':');
        let (Some(name), Some(len)) = (parts.next(), parts.next().and_then(|l| l.trim().parse::<usize>().ok())) else { continue };
        if record.get(close + 1..close + 1 + len).is_none() {
            continue;
        }
        out.push(RecordField { name: name.trim().to_ascii_lowercase(), tag_start, value_start: close + 1, value_end: close + 1 + len });
        i = close + 1 + len;
    }
    out
}

/// Il record con il campo `name` (in minuscolo) messo a `value`. Il campo che c'e' gia' cambia sul posto, con il nome scritto com'era;
/// quello che manca si aggiunge prima di `<eor>`; un valore vuoto toglie il campo (con `keep_empty` resta, lungo zero, come fa JTDX
/// con il locatore).
fn record_with(record: &str, name: &str, value: &str, keep_empty: bool) -> String {
    if let Some(f) = record_fields(record).iter().find(|f| f.name == name) {
        if value.is_empty() && !keep_empty {
            let start = if record[..f.tag_start].ends_with(' ') { f.tag_start - 1 } else { f.tag_start };
            return format!("{}{}", &record[..start], &record[f.value_end..]);
        }
        let written = record[f.tag_start + 1..f.value_start].split(':').next().unwrap_or(name);
        return format!("{}<{written}:{}>{value}{}", &record[..f.tag_start], value.len(), &record[f.value_end..]);
    }
    if value.is_empty() {
        return record.to_string();
    }
    let Some(at) = record.to_ascii_lowercase().rfind("<eor>") else { return record.to_string() };
    let name = if record[at..].starts_with("<EOR>") { name.to_ascii_uppercase() } else { name.to_string() };
    format!("{} <{name}:{}>{value} {}", record[..at].trim_end_matches(' '), value.len(), &record[at..])
}

/// Il valore di una QSL di carta come va a log: `Y`, `N`, `R` (richiesta), `Q` (in coda), `I` (ignora) o vuoto (qualunque altra cosa =
/// non indicato).
pub fn qsl_flag(s: &str) -> &'static str {
    qsl::status_flag(s)
}

/// Scrive tutti gli stati per servizio di un QSO (i trigger ricalcolano `confirmed`).
fn write_services(conn: &Connection, id: i64, services: &[QslStatus]) -> Result<(), LogError> {
    let cols = qsl::columns();
    let set: Vec<String> = cols.iter().enumerate().map(|(i, c)| format!("{c} = ?{}", i + 1)).collect();
    let sql = format!("UPDATE qso SET {} WHERE id = ?{}", set.join(", "), cols.len() + 1);
    let mut values: Vec<rusqlite::types::Value> = Vec::with_capacity(cols.len() + 1);
    for svc in qsl::SERVICES.iter() {
        let s = qsl::find(services, svc.key).map(|s| qsl::normalized(svc, s)).unwrap_or_default();
        for v in [s.sent, s.rcvd, s.sent_date, s.rcvd_date, s.sent_via, s.rcvd_via] {
            values.push(v.into());
        }
    }
    values.push(id.into());
    conn.execute(&sql, rusqlite::params_from_iter(values))?;
    Ok(())
}

/// Il testo di un file ADIF con il QSO corretto: nel record che corrisponde a com'era il QSO (stesso nominativo, data, banda e ora di
/// inizio al minuto) cambiano i soli campi corretti; ritorna anche quanti record ha cambiato. Tutto il resto (intestazione, campi in
/// piu', altri QSO, ritorni a capo) resta byte per byte com'era.
pub fn adif_with_edit(text: &str, change: &LogChange) -> (String, usize) {
    let (old, new) = (&change.old, &change.new);
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len() + 64);
    let mut start = 0;
    let mut changed = 0;
    if let Some(h) = lower.find("<eoh>") {
        start = h + 5;
        out.push_str(&text[..start]);
    }
    while let Some(rel) = lower[start..].find("<eor>") {
        let end = start + rel + 5;
        let record = &text[start..end];
        start = end;
        let fields = record_fields(record);
        let field = |name: &str| fields.iter().find(|f| f.name == name).map(|f| record[f.value_start..f.value_end].trim()).unwrap_or("");
        let matches = field("call").eq_ignore_ascii_case(&old.call)
            && field("qso_date") == old.date
            && field("band").eq_ignore_ascii_case(&old.band)
            && field("time_on").get(0..4) == old.time.get(0..4);
        if !matches {
            out.push_str(record);
            continue;
        }
        let mut r = record.to_string();
        if new.call != old.call {
            r = record_with(&r, "call", &new.call, true);
        }
        if new.grid != old.grid {
            r = record_with(&r, "gridsquare", &new.grid, true);
        }
        if new.mode != old.mode {
            // i sottomodi ADIF (FT4, PSK31...) si scrivono come modo padre piu' SUBMODE, come nei record nuovi
            match adif::adif_mode_fields(&new.mode) {
                (parent, Some(sub)) => {
                    r = record_with(&r, "mode", &parent, true);
                    r = record_with(&r, "submode", &sub, true);
                }
                (parent, None) => {
                    r = record_with(&r, "mode", &parent, true);
                    r = record_with(&r, "submode", "", false);
                }
            }
        }
        if new.date != old.date || new.time != old.time {
            r = record_with(&r, "qso_date", &new.date, true);
            r = record_with(&r, "time_on", &new.time, true);
            r = record_with(&r, "qso_date_off", &change.date_off, true);
            r = record_with(&r, "time_off", &change.time_off, true);
        }
        if new.band != old.band {
            r = record_with(&r, "band", &new.band, true);
        }
        if new.freq_hz != old.freq_hz {
            let mhz = if new.freq_hz > 0 { adif::freq_mhz(new.freq_hz) } else { String::new() };
            r = record_with(&r, "freq", &mhz, false);
        }
        if new.rst_sent != old.rst_sent {
            r = record_with(&r, "rst_sent", &new.rst_sent, true);
        }
        if new.rst_rcvd != old.rst_rcvd {
            r = record_with(&r, "rst_rcvd", &new.rst_rcvd, true);
        }
        if new.name != old.name {
            r = record_with(&r, "name", &new.name, false);
        }
        if new.qth != old.qth {
            r = record_with(&r, "qth", &new.qth, false);
        }
        if new.state != old.state {
            r = record_with(&r, "state", &new.state, false);
        }
        if new.qsl_sent != old.qsl_sent {
            r = record_with(&r, "qsl_sent", &new.qsl_sent, false);
        }
        if new.qsl_rcvd != old.qsl_rcvd {
            r = record_with(&r, "qsl_rcvd", &new.qsl_rcvd, false);
        }
        for (svc, (n, o)) in qsl::SERVICES.iter().zip(new.services.iter().zip(old.services.iter())) {
            for ((tag, nv), (_, ov)) in qsl::adif_fields(svc, n).into_iter().zip(qsl::adif_fields(svc, o)) {
                if nv != ov && tag != "qsl_sent" && tag != "qsl_rcvd" {
                    r = record_with(&r, &tag, &nv, false);
                }
            }
        }
        if new.comment != old.comment {
            r = record_with(&r, "comment", &new.comment, false);
        }
        out.push_str(&r);
        changed += 1;
    }
    out.push_str(&text[start..]);
    (out, changed)
}
