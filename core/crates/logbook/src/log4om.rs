//! Lettura (solo lettura) del log di Log4OM2: database SQLite, tabella `Log`.

use std::path::Path;

use aurora_core::adif::AdifQso;
use rusqlite::{Connection, OpenFlags};

use crate::LogError;

/// Un QSO del log di Log4OM2, con i soli campi che Aurora mostra.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Log4omQso {
    pub date: String,
    pub call: String,
    pub band: String,
    pub mode: String,
    pub rst_sent: String,
    pub rst_rcvd: String,
    pub country: String,
    pub grid: String,
    /// Frequenza in Hz (0 se il log non la dice), nome e QTH del corrispondente (vuoti se il log non li ha).
    pub freq_hz: u64,
    pub name: String,
    pub qth: String,
    /// Il numero del QSO nel log interno di Aurora (per correggerlo o cancellarlo); assente nel log di Log4OM2, che e' in sola lettura.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    /// Il numero della riga nel database di Log4OM2 (`qsoid`), per cancellarla da Aurora quando l'utente lo ha acceso; assente se il file non lo ha.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub l4id: Option<i64>,
    /// Lo scambio del contest mandato e ricevuto (vuoti fuori da un contest e nel log di Log4OM2).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub exch_sent: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub exch_rcvd: String,
}

/// La frequenza di Log4OM2 in Hz: il campo puo' essere in MHz (14.074), in kHz (14074) o in Hz (14074000).
fn freq_to_hz(text: &str) -> u64 {
    let Ok(v) = text.trim().replace(',', ".").parse::<f64>() else { return 0 };
    if !v.is_finite() || v <= 0.0 {
        return 0;
    }
    let hz = if v < 1000.0 { v * 1e6 } else if v < 1e6 { v * 1e3 } else { v };
    hz.round() as u64
}

/// Totale dei QSO e gli ultimi `limit`, dal piu' recente.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Log4omView {
    pub total: u64,
    pub qsos: Vec<Log4omQso>,
}

/// Apre il file senza poterlo modificare: Log4OM2 puo' essere acceso e usarlo nello stesso momento.
pub fn read_recent(path: &Path, limit: usize) -> Result<Log4omView, LogError> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    conn.busy_timeout(std::time::Duration::from_secs(2))?;
    let total: i64 = conn.query_row("SELECT COUNT(*) FROM Log", [], |r| r.get(0))?;
    // le colonne in piu' (frequenza, nome, QTH) si leggono solo se il file le ha
    let columns: Vec<String> = {
        let mut stmt = conn.prepare("PRAGMA table_info(Log)")?;
        let names = stmt.query_map([], |r| r.get::<_, String>(1))?.collect::<Result<Vec<_>, _>>()?;
        names.into_iter().map(|n| n.to_lowercase()).collect()
    };
    let col = |c: &str| if columns.iter().any(|x| x == c) { format!("COALESCE(CAST({c} AS TEXT), '')") } else { "''".to_string() };
    let sql = format!(
        "SELECT COALESCE(qsodate, ''), COALESCE(callsign, ''), COALESCE(band, ''), COALESCE(mode, ''),
                COALESCE(rstsent, ''), COALESCE(rstrcvd, ''), COALESCE(country, ''), COALESCE(gridsquare, ''), {}, {}, {}, {}
         FROM Log ORDER BY qsodate DESC LIMIT ?1",
        col("freq"),
        col("name"),
        col("qth"),
        col("qsoid")
    );
    let mut stmt = conn.prepare(&sql)?;
    let qsos = stmt
        .query_map([limit as i64], |r| {
            Ok(Log4omQso {
                date: r.get(0)?,
                call: r.get(1)?,
                band: r.get(2)?,
                mode: r.get(3)?,
                rst_sent: r.get(4)?,
                rst_rcvd: r.get(5)?,
                country: r.get(6)?,
                grid: r.get(7)?,
                freq_hz: freq_to_hz(&r.get::<_, String>(8)?),
                name: r.get(9)?,
                qth: r.get(10)?,
                id: None,
                l4id: r.get::<_, String>(11)?.trim().parse::<i64>().ok(),
                exch_sent: String::new(),
                exch_rcvd: String::new(),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Log4omView { total: total.max(0) as u64, qsos })
}

/// Log4OM2 e' acceso? (Windows: un processo il cui nome comincia per «Log4OM»; altrove non si sa e si risponde di no.)
#[cfg(windows)]
pub fn is_running() -> bool {
    use std::os::windows::process::CommandExt;
    // CREATE_NO_WINDOW: nessuna finestra nera
    let out = std::process::Command::new("tasklist").args(["/FI", "IMAGENAME eq Log4OM*", "/NH"]).creation_flags(0x0800_0000).output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout).to_lowercase().contains("log4om"),
        Err(_) => false,
    }
}

#[cfg(not(windows))]
pub fn is_running() -> bool {
    false
}

/// Perche' una cancellazione in Log4OM2 non e' stata fatta.
#[derive(Debug, Clone, PartialEq)]
pub enum DeleteError {
    /// Log4OM2 e' aperto: va chiuso prima.
    Running,
    /// Il file e' occupato da un altro programma.
    Busy,
    /// Il QSO non c'e' (piu') nel file.
    NotFound,
    /// La copia di sicurezza non e' riuscita: non si e' toccato niente.
    Backup(String),
    Other(String),
}

/// Quante copie di sicurezza prima delle cancellazioni si tengono vicino al database.
const BACKUPS_KEPT: usize = 10;

/// Cancella il QSO `qsoid` dal database di Log4OM2. Prima, con Log4OM2 chiuso, fa una copia di sicurezza accanto al file
/// (`<nome>.aurora-copia-<secondi>.sqlite`, le ultime dieci); poi blocca il file in esclusiva e toglie quella riga sola.
/// Restituisce il percorso della copia.
pub fn delete_qso(path: &Path, qsoid: i64) -> Result<std::path::PathBuf, DeleteError> {
    delete_qso_checked(path, qsoid, is_running())
}

fn delete_qso_checked(path: &Path, qsoid: i64, running: bool) -> Result<std::path::PathBuf, DeleteError> {
    if running {
        return Err(DeleteError::Running);
    }
    let other = |e: rusqlite::Error| DeleteError::Other(e.to_string());
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(other)?;
    conn.busy_timeout(std::time::Duration::from_millis(1500)).map_err(other)?;
    let exists: i64 = conn.query_row("SELECT COUNT(*) FROM Log WHERE qsoid = ?1", [qsoid], |r| r.get(0)).map_err(other)?;
    if exists == 0 {
        return Err(DeleteError::NotFound);
    }
    // la copia coerente di tutto il database (anche con un file WAL): se non riesce non si cancella niente
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "log4om".to_string());
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let backup = dir.join(format!("{stem}.aurora-copia-{stamp}.sqlite"));
    let escaped = backup.to_string_lossy().replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{escaped}'")).map_err(|e| DeleteError::Backup(e.to_string()))?;
    if !backup.is_file() {
        return Err(DeleteError::Backup("il file della copia non c'e'".to_string()));
    }
    if let Err(e) = conn.execute_batch("BEGIN EXCLUSIVE") {
        let _ = std::fs::remove_file(&backup);
        let why = e.to_string();
        return Err(if why.contains("locked") || why.contains("busy") { DeleteError::Busy } else { DeleteError::Other(why) });
    }
    match conn.execute("DELETE FROM Log WHERE qsoid = ?1", [qsoid]) {
        Ok(1) => conn.execute_batch("COMMIT").map_err(other)?,
        Ok(_) => {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(DeleteError::NotFound);
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(other(e));
        }
    }
    // si tengono le ultime copie, le altre si tolgono (solo quelle fatte da Aurora)
    if let Ok(read) = std::fs::read_dir(dir) {
        let prefix = format!("{stem}.aurora-copia-");
        let mut all: Vec<std::path::PathBuf> = read.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&prefix))).collect();
        all.sort();
        while all.len() > BACKUPS_KEPT {
            let _ = std::fs::remove_file(all.remove(0));
        }
    }
    Ok(backup)
}

/// Un quadrato locatore (4 caratteri) con almeno un QSO: quanti e su quali bande.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct WorkedSquare {
    pub grid: String,
    pub count: u64,
    pub bands: Vec<String>,
}

/// I quadrati locatore gia' lavorati, per la mappa: raggruppati per quadrato e per banda direttamente nel database (decine di migliaia
/// di QSO diventano qualche migliaio di righe). I QSO senza locatore valido non contano.
pub fn worked_squares(path: &Path) -> Result<Vec<WorkedSquare>, LogError> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    conn.busy_timeout(std::time::Duration::from_secs(2))?;
    let mut stmt = conn.prepare(
        "SELECT UPPER(SUBSTR(gridsquare, 1, 4)) AS g, COALESCE(band, ''), COUNT(*)
         FROM Log WHERE LENGTH(gridsquare) >= 4 GROUP BY g, band ORDER BY g",
    )?;
    let mut rows = stmt.query([])?;
    let mut squares: Vec<WorkedSquare> = Vec::new();
    while let Some(r) = rows.next()? {
        let (grid, band, count): (String, String, i64) = (r.get(0)?, r.get(1)?, r.get(2)?);
        if !is_square(&grid) {
            continue;
        }
        let count = count.max(0) as u64;
        match squares.last_mut() {
            Some(last) if last.grid == grid => {
                last.count += count;
                if !band.is_empty() && !last.bands.contains(&band) {
                    last.bands.push(band);
                }
            }
            _ => squares.push(WorkedSquare { grid, count, bands: if band.is_empty() { Vec::new() } else { vec![band] } }),
        }
    }
    Ok(squares)
}

/// Uno stato USA gia' lavorato, con le bande.
#[derive(Clone, Debug, serde::Serialize, PartialEq, Eq)]
pub struct WorkedState {
    pub state: String,
    pub bands: Vec<String>,
}

/// Gli stati USA gia' lavorati (colonna `state` dei QSO con gli Stati Uniti: `dxcc` 291 o il paese che comincia con «United States»),
/// per «nuovo stato» e «nuovo stato sulla banda». Vuoto se il log non ha la colonna.
pub fn worked_states(path: &Path) -> Result<Vec<WorkedState>, LogError> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    conn.busy_timeout(std::time::Duration::from_secs(2))?;
    let columns: Vec<String> = {
        let mut stmt = conn.prepare("PRAGMA table_info(Log)")?;
        let names = stmt.query_map([], |r| r.get::<_, String>(1))?.collect::<Result<Vec<_>, _>>()?;
        names.into_iter().map(|n| n.to_lowercase()).collect()
    };
    let has = |c: &str| columns.iter().any(|x| x == c);
    if !has("state") {
        return Ok(Vec::new());
    }
    let usa = match (has("dxcc"), has("country")) {
        (true, true) => "(dxcc = 291 OR UPPER(country) LIKE 'UNITED STATES%')",
        (true, false) => "dxcc = 291",
        (false, true) => "UPPER(country) LIKE 'UNITED STATES%'",
        (false, false) => return Ok(Vec::new()),
    };
    let sql = format!("SELECT DISTINCT UPPER(TRIM(state)), LOWER(COALESCE(band, '')) FROM Log WHERE {usa} AND LENGTH(TRIM(state)) = 2 ORDER BY 1");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([])?;
    let mut out: Vec<WorkedState> = Vec::new();
    while let Some(r) = rows.next()? {
        let (state, band): (String, String) = (r.get(0)?, r.get(1)?);
        match out.last_mut() {
            Some(last) if last.state == state => {
                if !band.is_empty() && !last.bands.contains(&band) {
                    last.bands.push(band);
                }
            }
            _ => out.push(WorkedState { state, bands: if band.is_empty() { Vec::new() } else { vec![band] } }),
        }
    }
    Ok(out)
}

/// Controlla che `path` sia un database di Log4OM2: si apre in sola lettura e deve avere la tabella `Log` con le colonne che Aurora legge.
/// Restituisce quanti QSO contiene.
pub fn check(path: &Path) -> Result<u64, String> {
    if !path.is_file() {
        return Err(format!("file non trovato: {}", path.display()));
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|e| format!("non e' un database SQLite: {e}"))?;
    let _ = conn.busy_timeout(std::time::Duration::from_secs(2));
    // la stessa forma che leggono `read_all` e `read_recent`
    conn.query_row("SELECT COUNT(*) FROM Log WHERE callsign IS NOT NULL OR qsodate IS NOT NULL OR band IS NOT NULL", [], |r| r.get::<_, i64>(0))
        .map(|n| n.max(0) as u64)
        // il motivo vero nel messaggio: «manca la tabella» solo quando manca davvero; un file occupato o illeggibile lo dice (issue #51:
        // con «Scegli» il messaggio era sempre «manca la tabella dei QSO» e non si capiva perche')
        .map_err(|e| {
            let why = e.to_string();
            if why.contains("no such table") || why.contains("no such column") {
                format!("non sembra un database di Log4OM2 (manca la tabella dei QSO): {}", path.display())
            } else {
                format!("database di Log4OM non leggibile ({why}): {}", path.display())
            }
        })
}

/// Le colonne di Log4OM2 che dicono se il QSO e' confermato (QSL cartacea, LoTW, eQSL): quelle che il file ha davvero.
const CONFIRMATION_COLUMNS: [&str; 6] = ["qslrcvd", "qslreceived", "lotwqslrcvd", "lotwreceived", "eqslqslrcvd", "eqslreceived"];

/// Tutti i QSO del log di Log4OM2 (sola lettura) con banda, modo, locatore, data e, se il file ha le colonne delle conferme, lo stato delle
/// conferme. Il modo e' quello di `mode`, o di `submode` quando `mode` e' `MFSK`.
pub fn read_all(path: &Path) -> Result<Vec<AdifQso>, LogError> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    conn.busy_timeout(std::time::Duration::from_secs(2))?;
    let columns: Vec<String> = {
        let mut stmt = conn.prepare("PRAGMA table_info(Log)")?;
        let names = stmt.query_map([], |r| r.get::<_, String>(1))?.collect::<Result<Vec<_>, _>>()?;
        names.into_iter().map(|n| n.to_lowercase()).collect()
    };
    let has = |c: &str| columns.iter().any(|x| x == c);
    let submode = if has("submode") { "COALESCE(submode, '')" } else { "''" };
    let confirmations: Vec<&str> = CONFIRMATION_COLUMNS.iter().copied().filter(|c| has(c)).collect();
    let confirmed_cols: String = confirmations.iter().map(|c| format!(", COALESCE({c}, '')")).collect();
    let sql = format!(
        "SELECT COALESCE(callsign, ''), COALESCE(band, ''), COALESCE(mode, ''), {submode}, COALESCE(gridsquare, ''), COALESCE(qsodate, ''),
                COALESCE(rstsent, ''), COALESCE(rstrcvd, ''){confirmed_cols} FROM Log"
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        let call: String = r.get(0)?;
        let band: String = r.get(1)?;
        if call.trim().is_empty() || band.trim().is_empty() {
            continue;
        }
        let (mode, submode): (String, String) = (r.get(2)?, r.get(3)?);
        let when: String = r.get(5)?;
        let digits: String = when.chars().filter(char::is_ascii_digit).collect();
        let mut yes = false;
        for i in 0..confirmations.len() {
            let v: String = r.get(8 + i)?;
            yes |= matches!(v.trim().to_uppercase().as_str(), "Y" | "V" | "YES" | "TRUE" | "1");
        }
        let mode = mode.trim().to_uppercase();
        let mode = if mode == "MFSK" && !submode.trim().is_empty() { submode.trim().to_uppercase() } else { mode };
        out.push(AdifQso {
            call: call.trim().to_uppercase(),
            band: band.trim().to_lowercase(),
            mode,
            grid: r.get::<_, String>(4)?.trim().to_string(),
            date: digits.chars().take(8).collect(),
            time_on: if digits.len() >= 14 { digits[8..14].to_string() } else { String::new() },
            rst_sent: r.get(6)?,
            rst_rcvd: r.get(7)?,
            confirmed: (!confirmations.is_empty()).then_some(yes),
            ..AdifQso::default()
        });
    }
    Ok(out)
}

/// Un QSO di cui chiedere se c'e' gia' nel log di Log4OM.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QsoKey {
    pub call: String,
    pub band: String,
    pub mode: String,
    /// Istante del QSO (secondi Unix, UTC).
    pub when: u64,
}

/// Quanto possono differire gli orari dello stesso QSO nei due log (Log4OM scrive l'ora di inizio, Aurora quella di fine).
const SAME_QSO_SECS: u64 = 15 * 60;

/// Giorni dal 1970-01-01 per una data del calendario (algoritmo di H. Hinnant).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `AAAAMMGG` e `HHMMSS` (anche vuoto) in secondi Unix.
fn unix_of(date: &str, time: &str) -> Option<u64> {
    if date.len() != 8 || !date.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (y, m, d) = (date[0..4].parse::<i64>().ok()?, date[4..6].parse::<i64>().ok()?, date[6..8].parse::<i64>().ok()?);
    let t: String = time.chars().filter(char::is_ascii_digit).collect();
    let part = |i: usize| t.get(i..i + 2).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
    let secs = days_from_civil(y, m, d) * 86_400 + part(0) * 3600 + part(2) * 60 + part(4);
    u64::try_from(secs).ok()
}

/// La famiglia ADIF di un modo: PSK31/PSK63 e `PSK` sono la stessa, FT4/Q65/FST4 e `MFSK` pure, Contestia e `CONTESTI`, i toni di Olivia e `OLIVIA`.
/// Aurora scrive il sottomodo nel nome (`PSK31`) e manda l'ADIF come `MODE=PSK SUBMODE=PSK31`: un log che tiene il modo padre non va preso per diverso.
fn mode_family(mode: &str) -> String {
    crate::adif::adif_mode_fields(&mode.trim().to_uppercase()).0.to_uppercase()
}

/// Il QSO e' gia' nel log (`existing`, da [`read_all`])? Stesso nominativo, stessa banda, stesso modo e orario entro un quarto d'ora; se nel log
/// manca l'ora basta lo stesso giorno. Meglio un QSO in meno che un doppione: nel dubbio (un campo vuoto) non lo si considera presente solo
/// se il nominativo o la banda sono diversi.
pub fn contains(existing: &[AdifQso], key: &QsoKey) -> bool {
    let (call, band, mode) = (key.call.trim().to_uppercase(), key.band.trim().to_lowercase(), key.mode.trim().to_uppercase());
    existing.iter().any(|q| {
        if q.call != call || q.band != band || (!q.mode.is_empty() && !mode.is_empty() && q.mode != mode && mode_family(&q.mode) != mode_family(&mode)) {
            return false;
        }
        match unix_of(&q.date, &q.time_on) {
            Some(at) if !q.time_on.is_empty() => at.abs_diff(key.when) <= SAME_QSO_SECS,
            Some(at) => at / 86_400 == key.when / 86_400,
            None => false,
        }
    })
}

/// Due lettere da A a R e due cifre: «JN45».
fn is_square(g: &str) -> bool {
    let b = g.as_bytes();
    b.len() == 4 && b[0].is_ascii_uppercase() && (b'A'..=b'R').contains(&b[0]) && (b'A'..=b'R').contains(&b[1]) && b[2].is_ascii_digit() && b[3].is_ascii_digit()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(dir: &Path) -> std::path::PathBuf {
        let path = dir.join("log4om-prova.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE Log (qsoid INTEGER PRIMARY KEY, callsign TEXT, band TEXT, mode TEXT, qsodate TEXT,
                               rstsent TEXT, rstrcvd TEXT, country TEXT, gridsquare TEXT);
             INSERT INTO Log VALUES (1, 'AA1AA', '20m', 'FT8', '2026-10-24 10:00:00Z', '-10', '-12', 'Italy', 'JN45');
             INSERT INTO Log VALUES (2, 'BB2BB', '15m', 'FT4', '2026-10-24 11:00:00Z', '-05', NULL, 'Japan', NULL);
             INSERT INTO Log VALUES (3, 'CC3CC', '40m', 'FT8', '2026-10-23 09:00:00Z', '-01', '-02', 'Spain', 'IN80');",
        )
        .unwrap();
        path
    }

    #[test]
    fn returns_total_and_the_latest_first() {
        let dir = std::env::temp_dir().join(format!("aurora-log4om-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let view = read_recent(&sample(&dir), 2).unwrap();
        assert_eq!(view.total, 3);
        assert_eq!(view.qsos.iter().map(|q| q.call.as_str()).collect::<Vec<_>>(), ["BB2BB", "AA1AA"]);
        assert_eq!(view.qsos[0].rst_rcvd, "", "i campi vuoti diventano testo vuoto");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn worked_squares_group_by_square_with_the_bands_and_skip_bad_locators() {
        let dir = std::env::temp_dir().join(format!("aurora-log4om-map-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("map.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE Log (qsoid INTEGER PRIMARY KEY, callsign TEXT, band TEXT, gridsquare TEXT);
             INSERT INTO Log VALUES (1, 'AA1AA', '20m', 'jn45xx');
             INSERT INTO Log VALUES (2, 'BB2BB', '15m', 'JN45');
             INSERT INTO Log VALUES (3, 'CC3CC', '15m', 'JN45AB');
             INSERT INTO Log VALUES (4, 'DD4DD', '40m', 'IN80');
             INSERT INTO Log VALUES (5, 'EE5EE', '40m', 'ZZ99');
             INSERT INTO Log VALUES (6, 'FF6FF', '40m', 'JN');
             INSERT INTO Log VALUES (7, 'GG7GG', '40m', NULL);",
        )
        .unwrap();
        drop(conn);
        let squares = worked_squares(&path).unwrap();
        assert_eq!(squares.len(), 2);
        let jn = squares.iter().find(|s| s.grid == "JN45").unwrap();
        assert_eq!(jn.count, 3);
        assert_eq!(jn.bands, ["15m", "20m"]);
        assert_eq!(squares.iter().find(|s| s.grid == "IN80").unwrap().count, 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn cannot_write_to_the_file() {
        let dir = std::env::temp_dir().join(format!("aurora-log4om-w-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let path = sample(&dir);
        let ro = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        assert!(ro.execute("DELETE FROM Log", []).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_missing_file_is_an_error_not_a_new_empty_log() {
        let path = std::env::temp_dir().join("aurora-non-esiste-12345.sqlite");
        assert!(read_recent(&path, 5).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn read_all_returns_every_qso_with_mode_submode_and_confirmations() {
        let dir = std::env::temp_dir().join(format!("aurora-log4om-all-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("all.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE Log (qsoid INTEGER PRIMARY KEY, callsign TEXT, band TEXT, mode TEXT, submode TEXT, qsodate TEXT, gridsquare TEXT,
                               rstsent TEXT, rstrcvd TEXT, lotwreceived TEXT, qslrcvd TEXT);
             INSERT INTO Log VALUES (1, 'aa1aa', '20M', 'FT8', NULL, '2026-10-24 10:00:00Z', 'jn45', '-10', '-12', 'Y', 'N');
             INSERT INTO Log VALUES (2, 'BB2BB', '15m', 'MFSK', 'FT4', '2026-10-24 11:30:15', NULL, '-05', NULL, 'N', 'N');
             INSERT INTO Log VALUES (3, 'CC3CC', '', 'SSB', NULL, '2026-10-23 09:00:00Z', 'IN80', '59', '59', NULL, NULL);
             INSERT INTO Log VALUES (4, NULL, '40m', 'CW', NULL, NULL, NULL, NULL, NULL, NULL, NULL);",
        )
        .unwrap();
        drop(conn);
        let all = read_all(&path).unwrap();
        assert_eq!(all.len(), 2, "senza banda o senza nominativo non vale");
        assert_eq!((all[0].call.as_str(), all[0].band.as_str(), all[0].mode.as_str(), all[0].grid.as_str()), ("AA1AA", "20m", "FT8", "jn45"));
        assert_eq!((all[0].date.as_str(), all[0].time_on.as_str(), all[0].confirmed), ("20261024", "100000", Some(true)));
        assert_eq!((all[1].mode.as_str(), all[1].time_on.as_str(), all[1].confirmed), ("FT4", "113015", Some(false)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn read_all_without_confirmation_columns_says_nothing_about_them() {
        let dir = std::env::temp_dir().join(format!("aurora-log4om-allnc-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let path = sample(&dir);
        let all = read_all(&path).unwrap();
        assert_eq!(all.len(), 3);
        assert!(all.iter().all(|q| q.confirmed.is_none()));
        std::fs::remove_dir_all(&dir).ok();
    }

    fn log_qso(call: &str, band: &str, mode: &str, date: &str, time: &str) -> AdifQso {
        AdifQso { call: call.into(), band: band.into(), mode: mode.into(), date: date.into(), time_on: time.into(), ..AdifQso::default() }
    }

    /// Un QSO gia' in Log4OM non si rimanda; uno che manca si'.
    #[test]
    fn a_qso_already_in_the_log_is_recognised_and_a_missing_one_is_not() {
        let log = vec![log_qso("IU3ABC", "20m", "FT8", "20261122", "130000")];
        let key = |call: &str, band: &str, mode: &str, hh: u64, mm: u64| QsoKey {
            call: call.into(),
            band: band.into(),
            mode: mode.into(),
            when: unix_of("20261122", "000000").unwrap() + hh * 3600 + mm * 60,
        };
        assert!(contains(&log, &key("IU3ABC", "20m", "FT8", 13, 0)), "stesso QSO");
        assert!(contains(&log, &key("iu3abc", "20M", "ft8", 13, 1)), "maiuscole diverse e un minuto dopo (ora di fine)");
        assert!(contains(&log, &key("IU3ABC", "20m", "FT8", 13, 14)), "entro un quarto d'ora");
        assert!(!contains(&log, &key("IU3ABC", "20m", "FT8", 13, 20)), "stesso nominativo piu' tardi: e' un altro QSO");
        assert!(!contains(&log, &key("IU3ABC", "40m", "FT8", 13, 0)), "altra banda");
        assert!(!contains(&log, &key("IU3ABC", "20m", "FT4", 13, 0)), "altro modo");
        assert!(!contains(&log, &key("IU3ABD", "20m", "FT8", 13, 0)), "altro nominativo");
        assert!(!contains(&[], &key("IU3ABC", "20m", "FT8", 13, 0)), "log vuoto");
    }

    /// Aurora chiama `PSK31` quello che nell'ADIF e' `MODE=PSK SUBMODE=PSK31` (e `CONTESTIA` quello che e' `CONTESTI`): un log che tiene il modo padre
    /// non e' un log che non ha il QSO, altrimenti ogni riavvio rimanderebbe tutti i QSO PSK della settimana.
    #[test]
    fn a_log_with_the_parent_adif_mode_still_has_the_psk_and_contestia_qsos() {
        let log = vec![log_qso("IU3ABC", "20m", "PSK", "20261122", "130000"), log_qso("IU3ABD", "40m", "CONTESTI", "20261122", "140000"), log_qso("IU3ABE", "20m", "FT4", "20261122", "150000")];
        let key = |call: &str, band: &str, mode: &str| QsoKey { call: call.into(), band: band.into(), mode: mode.into(), when: unix_of("20261122", "130000").unwrap() };
        assert!(contains(&log, &key("IU3ABC", "20m", "PSK31")), "PSK31 con il modo padre PSK");
        assert!(contains(&log, &key("IU3ABC", "20m", "PSK63")), "dello stesso QSO nel dubbio non si rimanda");
        let at = |call: &str, band: &str, mode: &str, time: &str| QsoKey { call: call.into(), band: band.into(), mode: mode.into(), when: unix_of("20261122", time).unwrap() };
        assert!(contains(&log, &at("IU3ABD", "40m", "CONTESTIA", "140000")), "Contestia come CONTESTI");
        assert!(contains(&log, &at("IU3ABE", "20m", "FT4", "150000")), "FT4 invariato");
        assert!(!contains(&log, &at("IU3ABC", "20m", "FT8", "130000")), "FT8 non e' PSK");
        assert!(!contains(&log, &at("IU3ABE", "20m", "PSK31", "150000")), "PSK31 non e' MFSK/FT4");
    }

    /// Senza l'ora nel log vale lo stesso giorno; una data illeggibile non fa mai dire «c'e' gia'».
    #[test]
    fn without_a_time_the_same_day_counts_and_an_unreadable_date_never_does() {
        let key = QsoKey { call: "IU3ABC".into(), band: "20m".into(), mode: "FT8".into(), when: unix_of("20261122", "235900").unwrap() };
        assert!(contains(&[log_qso("IU3ABC", "20m", "FT8", "20261122", "")], &key));
        assert!(!contains(&[log_qso("IU3ABC", "20m", "FT8", "20261121", "")], &key));
        assert!(!contains(&[log_qso("IU3ABC", "20m", "FT8", "", "")], &key));
    }

    #[test]
    fn cancella_un_qso_con_la_copia_di_sicurezza() {
        let dir = std::env::temp_dir().join(format!("aurora-log4om-del-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let path = sample(&dir);
        let backup = delete_qso_checked(&path, 2, false).unwrap();
        assert!(backup.is_file());
        // il file ha due QSO, la copia ancora tre
        assert_eq!(check(&path).unwrap(), 2);
        assert_eq!(check(&backup).unwrap(), 3);
        let calls: Vec<String> = read_recent(&path, 10).unwrap().qsos.into_iter().map(|q| q.call).collect();
        assert_eq!(calls, vec!["AA1AA".to_string(), "CC3CC".to_string()]);
        assert_eq!(delete_qso_checked(&path, 2, false), Err(DeleteError::NotFound));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn con_log4om_acceso_non_si_tocca_niente() {
        let dir = std::env::temp_dir().join(format!("aurora-log4om-run-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let path = sample(&dir);
        assert_eq!(delete_qso_checked(&path, 1, true), Err(DeleteError::Running));
        assert_eq!(check(&path).unwrap(), 3);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn un_file_occupato_non_viene_toccato() {
        let dir = std::env::temp_dir().join(format!("aurora-log4om-busy-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let path = sample(&dir);
        let other = Connection::open(&path).unwrap();
        other.execute_batch("BEGIN EXCLUSIVE").unwrap();
        assert!(delete_qso_checked(&path, 1, false).is_err());
        other.execute_batch("ROLLBACK").unwrap();
        assert_eq!(check(&path).unwrap(), 3);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }
}
