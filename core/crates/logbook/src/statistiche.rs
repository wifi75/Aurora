//! Statistiche del log interno (scheda «Statistiche del log»): aggregati calcolati in SQL, senza leggere tutte le righe in memoria.
//! Filtri facoltativi per anno, banda e modo. Il paese (DXCC) non e' nel log: chi chiama riceve i nominativi distinti e lo ricava dal
//! database DXCC.

use rusqlite::params;

use crate::{LogError, Logbook};

/// I filtri della scheda: `None` = tutti.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatsFilter {
    /// Anno (`2026`).
    pub year: Option<u16>,
    /// Banda in minuscolo (`20m`).
    pub band: Option<String>,
    /// Modo in maiuscolo (`FT8`).
    pub mode: Option<String>,
}

/// Un conteggio per voce (banda o modo).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Count {
    pub key: String,
    pub qsos: u64,
}

/// Il QSO piu' lontano (dal locatore della stazione).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Farthest {
    pub call: String,
    pub grid: String,
    pub km: u32,
    /// `AAAAMMGG`.
    pub date: String,
}

/// Gli aggregati del log con i filtri.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct LogStats {
    pub total: u64,
    /// QSO confermati (almeno una tra QSL di carta, eQSL, LoTW e QRZ.com ricevuta).
    pub confirmed: u64,
    /// Nominativi diversi.
    pub calls: u64,
    /// QSO per mese, da gennaio a dicembre (con l'anno scelto, oppure di tutti gli anni insieme).
    pub by_month: [u64; 12],
    /// QSO per banda e per modo, dal piu' numeroso.
    pub by_band: Vec<Count>,
    pub by_mode: Vec<Count>,
    /// QSO per giorno della settimana (0 = lunedi') e ora UTC.
    pub by_hour: [[u64; 24]; 7],
    /// QSO confermati per servizio: `qsl` (carta), `eqsl`, `lotw`, `qrz`.
    pub confirmed_by: Vec<Count>,
    /// Il QSO piu' lontano, se il locatore della stazione e quelli dei QSO lo permettono.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub farthest: Option<Farthest>,
    /// Anni, bande e modi presenti in tutto il log (per i filtri, senza filtri).
    pub years: Vec<u16>,
    pub bands: Vec<String>,
    pub modes: Vec<String>,
    /// Nominativi distinti con lo stato USA (se c'e') dei QSO filtrati: per paesi, zone e stati di chi chiama. Non si manda al browser.
    #[serde(skip)]
    pub distinct_calls: Vec<(String, String)>,
}

/// Il centro di un locatore Maidenhead di 4 o 6 caratteri (latitudine, longitudine), `None` se non e' valido.
pub fn grid_center(grid: &str) -> Option<(f64, f64)> {
    let g: Vec<u8> = grid.trim().to_ascii_uppercase().bytes().collect();
    if g.len() < 4 {
        return None;
    }
    let field = |c: u8| (b'A'..=b'R').contains(&c).then(|| f64::from(c - b'A'));
    let digit = |c: u8| c.is_ascii_digit().then(|| f64::from(c - b'0'));
    let mut lon = -180.0 + field(g[0])? * 20.0 + digit(g[2])? * 2.0;
    let mut lat = -90.0 + field(g[1])? * 10.0 + digit(g[3])?;
    let sub = |c: u8| (b'A'..=b'X').contains(&c).then(|| f64::from(c - b'A'));
    match (g.get(4).copied().and_then(sub), g.get(5).copied().and_then(sub)) {
        (Some(a), Some(b)) => {
            lon += a * (2.0 / 24.0) + 1.0 / 24.0;
            lat += b * (1.0 / 24.0) + 0.5 / 24.0;
        }
        _ => {
            lon += 1.0;
            lat += 0.5;
        }
    }
    Some((lat, lon))
}

/// Distanza sul cerchio massimo in km tra due locatori.
pub fn grid_distance_km(a: &str, b: &str) -> Option<f64> {
    let (lat1, lon1) = grid_center(a)?;
    let (lat2, lon2) = grid_center(b)?;
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dl = (lon2 - lon1).to_radians();
    let h = ((p2 - p1) / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    Some(6371.0 * 2.0 * h.sqrt().min(1.0).asin())
}

/// La condizione dei filtri (parametri ?1 anno, ?2 banda, ?3 modo; NULL = tutti).
const WHERE: &str = "(?1 IS NULL OR substr(date, 1, 4) = ?1) AND (?2 IS NULL OR LOWER(band) = ?2) AND (?3 IS NULL OR UPPER(mode) = ?3)";

impl Logbook {
    /// Gli aggregati del log con i filtri; `my_grid` (locatore della stazione, anche vuoto) serve per il QSO piu' lontano.
    pub fn stats(&self, filter: &StatsFilter, my_grid: &str) -> Result<LogStats, LogError> {
        let conn = self.conn()?;
        let year = filter.year.map(|y| format!("{y:04}"));
        let band = filter.band.as_ref().map(|b| b.trim().to_lowercase()).filter(|b| !b.is_empty());
        let mode = filter.mode.as_ref().map(|m| m.trim().to_uppercase()).filter(|m| !m.is_empty());
        let p = params![year, band, mode];
        let mut out = LogStats::default();

        let (total, confirmed, calls): (i64, i64, i64) = conn.query_row(
            &format!("SELECT COUNT(*), COALESCE(SUM(confirmed = 1), 0), COUNT(DISTINCT call) FROM qso WHERE {WHERE}"),
            p,
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        out.total = total.max(0) as u64;
        out.confirmed = confirmed.max(0) as u64;
        out.calls = calls.max(0) as u64;

        let mut stmt = conn.prepare(&format!("SELECT CAST(substr(date, 5, 2) AS INTEGER) AS m, COUNT(*) FROM qso WHERE {WHERE} GROUP BY m"))?;
        for row in stmt.query_map(p, |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, i64>(1)?)))? {
            let (m, n) = row?;
            if let Some(m) = m.filter(|m| (1..=12).contains(m)) {
                out.by_month[(m - 1) as usize] = n.max(0) as u64;
            }
        }

        let counts = |sql: &str| -> Result<Vec<Count>, LogError> {
            let mut stmt = conn.prepare(sql)?;
            let rows = stmt.query_map(p, |r| Ok(Count { key: r.get(0)?, qsos: r.get::<_, i64>(1)?.max(0) as u64 }))?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        };
        out.by_band = counts(&format!("SELECT LOWER(band) AS k, COUNT(*) AS n FROM qso WHERE {WHERE} AND band <> '' GROUP BY k ORDER BY n DESC, k"))?;
        out.by_mode = counts(&format!("SELECT UPPER(mode) AS k, COUNT(*) AS n FROM qso WHERE {WHERE} AND mode <> '' GROUP BY k ORDER BY n DESC, k"))?;

        // giorno della settimana da AAAAMMGG (strftime %w: 0 = domenica) e ora da HHMMSS
        let mut stmt = conn.prepare(&format!(
            "SELECT CAST(strftime('%w', substr(date, 1, 4) || '-' || substr(date, 5, 2) || '-' || substr(date, 7, 2)) AS INTEGER) AS d,
                    CAST(substr(time_on, 1, 2) AS INTEGER) AS h, COUNT(*) FROM qso WHERE {WHERE} AND length(date) = 8 AND length(time_on) >= 2 GROUP BY d, h"
        ))?;
        for row in stmt.query_map(p, |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, i64>(2)?)))? {
            let (d, h, n) = row?;
            if let (Some(d), Some(h)) = (d.filter(|d| (0..7).contains(d)), h.filter(|h| (0..24).contains(h))) {
                out.by_hour[((d + 6) % 7) as usize][h as usize] = n.max(0) as u64;
            }
        }

        for key in ["qsl", "eqsl", "lotw", "qrz"] {
            let n: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM qso WHERE {WHERE} AND UPPER({key}_rcvd) = 'Y'"), p, |r| r.get(0))?;
            out.confirmed_by.push(Count { key: key.to_string(), qsos: n.max(0) as u64 });
        }

        if grid_center(my_grid).is_some() {
            let mut stmt = conn.prepare(&format!("SELECT grid, call, MIN(date) FROM qso WHERE {WHERE} AND length(grid) >= 4 GROUP BY UPPER(grid)"))?;
            for row in stmt.query_map(p, |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))? {
                let (grid, call, date) = row?;
                let Some(km) = grid_distance_km(my_grid, &grid) else { continue };
                let km = km.round() as u32;
                if out.farthest.as_ref().is_none_or(|f| km > f.km) {
                    out.farthest = Some(Farthest { call, grid: grid.to_uppercase(), km, date });
                }
            }
        }

        let mut stmt = conn.prepare(&format!("SELECT UPPER(call), MAX(UPPER(state)) FROM qso WHERE {WHERE} GROUP BY UPPER(call)"))?;
        out.distinct_calls = stmt.query_map(p, |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default())))?.collect::<Result<Vec<_>, _>>()?;

        let mut stmt = conn.prepare("SELECT DISTINCT CAST(substr(date, 1, 4) AS INTEGER) AS y FROM qso WHERE length(date) = 8 ORDER BY y DESC")?;
        out.years = stmt.query_map([], |r| r.get::<_, Option<i64>>(0))?.filter_map(|y| y.ok().flatten()).filter_map(|y| u16::try_from(y).ok()).filter(|y| *y > 0).collect();
        let mut stmt = conn.prepare("SELECT DISTINCT LOWER(band) FROM qso WHERE band <> ''")?;
        out.bands = stmt.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        let mut stmt = conn.prepare("SELECT DISTINCT UPPER(mode) AS m FROM qso WHERE mode <> '' ORDER BY m")?;
        out.modes = stmt.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        Ok(out)
    }
}
