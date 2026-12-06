//! Conferme arrivate da fuori (scarico da LoTW): si abbinano ai QSO che il log ha gia' e ne accendono «LoTW ricevuta» (con la data).
//! Non si crea nessun QSO, non si tocca nessun altro servizio (la QSL di carta resta com'e'), non si cancella niente e una conferma non
//! si toglie mai. Il segno «confermato» lo ricalcola il log.

use aurora_core::adif::{unix_ms, AdifQso};
use rusqlite::params;

use crate::{LogError, Logbook};

/// Scarto massimo, in minuti, tra l'ora del QSO nel log e quella della conferma (gli orologi e i programmi arrotondano in modo diverso).
pub const CONFIRM_TOLERANCE_MIN: u64 = 15;

/// L'esito dell'abbinamento delle conferme.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct ConfirmReport {
    /// Conferme ricevute (record con QSL ricevuta).
    pub received: usize,
    /// QSO del log con «LoTW ricevuta» accesa adesso.
    pub newly_confirmed: usize,
    /// Conferme che valevano per QSO con «LoTW ricevuta» gia' accesa.
    pub already: usize,
    /// Conferme senza un QSO corrispondente nel log (non si crea niente).
    pub unmatched: usize,
}

/// Il gruppo del modo come lo usa LoTW (`APP_LoTW_MODEGROUP`): CW, PHONE o DATA.
pub fn mode_group(mode: &str) -> &'static str {
    match mode.trim().to_ascii_uppercase().as_str() {
        "CW" => "CW",
        "SSB" | "USB" | "LSB" | "AM" | "FM" | "PHONE" | "DIGITALVOICE" | "C4FM" | "DSTAR" => "PHONE",
        _ => "DATA",
    }
}

impl Logbook {
    /// Abbina le conferme (`confirmed == Some(true)`, con nominativo, data, ora, banda e modo) ai QSO del log: stesso nominativo e banda,
    /// ora entro `tolerance_min` minuti, stesso modo o almeno lo stesso gruppo (CW/fonia/digitali). Fra piu' QSO vale il piu' vicino
    /// nel tempo, a parita' quello con lo stesso modo. Cambiano solo `lotw_rcvd` (a `Y`) e `lotw_rdate` (la data di oggi, UTC) dei QSO
    /// che non l'avevano ancora.
    pub fn apply_confirmations(&self, confirmations: &[AdifQso], tolerance_min: u64) -> Result<ConfirmReport, LogError> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let today = crate::adif::utc_date(now);
        let mut report = ConfirmReport::default();
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        for c in confirmations.iter().filter(|c| c.confirmed == Some(true)) {
            report.received += 1;
            let Some(at) = unix_ms(&c.date, &c.time_on) else {
                report.unmatched += 1;
                continue;
            };
            let mut stmt = tx.prepare_cached("SELECT id, date, time_on, mode, lotw_rcvd FROM qso WHERE call = ?1 COLLATE NOCASE AND band = ?2 COLLATE NOCASE")?;
            let rows = stmt.query_map(params![c.call.trim(), c.band.trim()], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?))
            })?;
            let mut best: Option<(u64, bool, i64, bool)> = None;
            for row in rows {
                let (id, date, time, mode, confirmed) = row?;
                let Some(when) = unix_ms(&date, &time) else { continue };
                let gap = when.abs_diff(at);
                if gap > tolerance_min * 60_000 {
                    continue;
                }
                let same_mode = mode.trim().eq_ignore_ascii_case(c.mode.trim());
                if !same_mode && mode_group(&mode) != mode_group(&c.mode) {
                    continue;
                }
                let better = best.is_none_or(|(g, s, _, _)| gap < g || (gap == g && same_mode && !s));
                if better {
                    best = Some((gap, same_mode, id, confirmed == "Y"));
                }
            }
            match best {
                None => report.unmatched += 1,
                Some((_, _, _, true)) => report.already += 1,
                Some((_, _, id, false)) => {
                    tx.execute("UPDATE qso SET lotw_rcvd = 'Y', lotw_rdate = ?2 WHERE id = ?1", params![id, today])?;
                    report.newly_confirmed += 1;
                }
            }
        }
        tx.commit()?;
        Ok(report)
    }
}
