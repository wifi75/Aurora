//! QSL Manager (pagina «QSL» del menu Log, come in Log4OM): ricerca dei QSO per stato di un servizio di conferma e cambio a gruppi
//! dell'inviata o della ricevuta di quel servizio. Si scrivono solo le colonne del servizio scelto; `confirmed` lo ricalcolano i trigger.

use rusqlite::params_from_iter;

use crate::{entry_from_row, qsl, LogEntry, LogError, Logbook, ENTRY_COLUMNS};

/// Il filtro di uno stato: vuoto = qualunque; `Y`, `N`, `R`, `Q`, `I` = quel valore; `none` = non indicato (vuoto nel log);
/// `noty` = tutto tranne `Y` (non inviata / non ricevuta, comprese le non indicate).
fn flag_clause(col: &str, filter: &str, sql: &mut Vec<String>, values: &mut Vec<rusqlite::types::Value>) -> Result<(), LogError> {
    match filter.trim().to_ascii_lowercase().as_str() {
        "" => {}
        "none" => sql.push(format!("{col} = ''")),
        "noty" => sql.push(format!("{col} <> 'Y'")),
        other => {
            let f = qsl::status_flag(other);
            if f.is_empty() {
                return Err(LogError::Storage(format!("stato non valido: {other}")));
            }
            sql.push(format!("{col} = ?"));
            values.push(f.to_string().into());
        }
    }
    Ok(())
}

/// I criteri della ricerca. Le date sono `AAAAMMGG` (anche `AAAA-MM-GG`), estremi compresi; nominativo anche parziale.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QslFilter {
    /// `qsl`, `eqsl`, `lotw`, `qrz`, `hamqth`, `hrdlog`, `clublog`.
    pub service: String,
    pub sent: String,
    pub rcvd: String,
    pub from: String,
    pub to: String,
    pub band: String,
    pub mode: String,
    pub call: String,
}

/// L'esito della ricerca: quanti QSO, tutti i loro numeri (per «Seleziona tutti i trovati») e i primi `limit` QSO.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QslSearch {
    pub total: usize,
    pub ids: Vec<i64>,
    pub entries: Vec<LogEntry>,
}

/// Il lato da cambiare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QslSide {
    Sent,
    Rcvd,
}

/// Il cambio a gruppi: stato del lato scelto, data (`AAAAMMGG`; vuota = resta com'era) e via (`B`, `D`, `E`, `M`; vuota = resta com'era,
/// solo per la QSL di carta).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QslMark {
    pub service: String,
    pub side: QslSide,
    pub flag: String,
    pub date: String,
    pub via: String,
}

fn service_of(key: &str) -> Result<&'static qsl::Service, LogError> {
    qsl::SERVICES.iter().find(|s| s.key == key.trim()).ok_or_else(|| LogError::Storage(format!("servizio sconosciuto: {key}")))
}

impl Logbook {
    /// I QSO che passano il filtro, dal piu' recente; `entries` ne tiene al piu' `limit`.
    pub fn qsl_search(&self, f: &QslFilter, limit: usize) -> Result<QslSearch, LogError> {
        let svc = service_of(&f.service)?;
        let mut sql: Vec<String> = Vec::new();
        let mut values: Vec<rusqlite::types::Value> = Vec::new();
        flag_clause(&format!("{}_sent", svc.key), &f.sent, &mut sql, &mut values)?;
        if !svc.rcvd.is_empty() {
            flag_clause(&format!("{}_rcvd", svc.key), &f.rcvd, &mut sql, &mut values)?;
        }
        for (raw, op) in [(&f.from, ">="), (&f.to, "<=")] {
            if raw.trim().is_empty() {
                continue;
            }
            let d = qsl::date_flag(raw);
            if d.is_empty() {
                return Err(LogError::Storage(format!("data non valida: {raw}")));
            }
            sql.push(format!("date {op} ?"));
            values.push(d.into());
        }
        if !f.band.trim().is_empty() {
            sql.push("band = ? COLLATE NOCASE".into());
            values.push(f.band.trim().to_string().into());
        }
        if !f.mode.trim().is_empty() {
            sql.push("mode = ? COLLATE NOCASE".into());
            values.push(f.mode.trim().to_string().into());
        }
        if !f.call.trim().is_empty() {
            // `instr` e non LIKE: `/`, `%` e `_` nel nominativo valgono per quello che sono
            sql.push("instr(upper(call), ?) > 0".into());
            values.push(f.call.trim().to_uppercase().into());
        }
        let filter = if sql.is_empty() { String::new() } else { format!(" WHERE {}", sql.join(" AND ")) };
        let conn = self.conn()?;
        let mut stmt = conn.prepare(&format!("SELECT {} FROM qso{filter} ORDER BY date DESC, time_on DESC, id DESC", *ENTRY_COLUMNS))?;
        let mut rows = stmt.query(params_from_iter(values))?;
        let mut out = QslSearch::default();
        while let Some(r) = rows.next()? {
            let id: i64 = r.get(0)?;
            out.ids.push(id);
            if out.entries.len() < limit {
                out.entries.push(entry_from_row(r)?);
            }
        }
        out.total = out.ids.len();
        Ok(out)
    }

    /// Cambia a gruppi, in una sola transazione, l'inviata o la ricevuta di un servizio dei QSO `ids` (gli id che non ci sono si saltano).
    /// Si scrivono solo stato, data e via di quel lato di quel servizio. Ritorna quanti QSO ha cambiato. Rifiuta la ricevuta per i
    /// servizi solo di invio e `Q` sulla ricevuta (in ADIF «in coda» vale solo per l'invio).
    pub fn qsl_mark(&self, m: &QslMark, ids: &[i64]) -> Result<usize, LogError> {
        let svc = service_of(&m.service)?;
        let flag = qsl::status_flag(&m.flag);
        if flag.is_empty() && !m.flag.trim().is_empty() {
            return Err(LogError::Storage(format!("stato non valido: {}", m.flag)));
        }
        let (part, date_col, via_col) = match m.side {
            QslSide::Sent => ("sent", "sdate", "svia"),
            QslSide::Rcvd => {
                if svc.rcvd.is_empty() {
                    return Err(LogError::Storage(format!("{} non ha la ricevuta", svc.key)));
                }
                if flag == "Q" {
                    return Err(LogError::Storage("la ricevuta non puo' essere in coda".into()));
                }
                ("rcvd", "rdate", "rvia")
            }
        };
        let date = qsl::date_flag(&m.date);
        if date.is_empty() && !m.date.trim().is_empty() {
            return Err(LogError::Storage(format!("data non valida: {}", m.date)));
        }
        let via = if svc.sent_via.is_empty() { "" } else { qsl::via_flag(&m.via) };
        let k = svc.key;
        let mut set = vec![format!("{k}_{part} = ?1")];
        if !date.is_empty() {
            set.push(format!("{k}_{date_col} = ?2"));
        }
        if !via.is_empty() {
            set.push(format!("{k}_{via_col} = ?3"));
        }
        let sql = format!("UPDATE qso SET {} WHERE id = ?4", set.join(", "));
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let mut changed = 0;
        {
            let mut stmt = tx.prepare_cached(&sql)?;
            for &id in ids {
                changed += stmt.execute(rusqlite::params![flag, date, via, id])?;
            }
        }
        tx.commit()?;
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADIF: &str = "<EOH>\n\
        <CALL:6>IU3ABC<BAND:3>20m<MODE:3>FT8<QSO_DATE:8>20261101<TIME_ON:6>100000<EOR>\n\
        <CALL:6>IU3ABC<BAND:3>40m<MODE:2>CW<QSO_DATE:8>20261105<TIME_ON:6>110000<QSL_SENT:1>Y<EOR>\n\
        <CALL:6>DL1ABC<BAND:3>20m<MODE:3>FT8<QSO_DATE:8>20261110<TIME_ON:6>120000<LOTW_QSL_RCVD:1>Y<EOR>\n\
        <CALL:8>IU3ABC/P<BAND:3>20m<MODE:3>SSB<QSO_DATE:8>20261120<TIME_ON:6>130000<QSL_RCVD:1>N<EOR>\n";

    fn book() -> Logbook {
        let b = Logbook::open_in_memory().unwrap();
        assert_eq!(b.import_adif(ADIF).unwrap().added, 4);
        b
    }

    fn filter(service: &str) -> QslFilter {
        QslFilter { service: service.into(), ..QslFilter::default() }
    }

    fn calls(s: &QslSearch) -> Vec<String> {
        s.entries.iter().map(|e| format!("{} {}", e.call, e.band)).collect()
    }

    fn svc<'a>(e: &'a LogEntry, key: &str) -> &'a qsl::QslStatus {
        qsl::find(&e.services, key).unwrap()
    }

    #[test]
    fn search_filters_by_state_dates_band_mode_and_call() {
        let b = book();
        assert_eq!(b.qsl_search(&filter("qsl"), 100).unwrap().total, 4);
        let sent = b.qsl_search(&QslFilter { sent: "Y".into(), ..filter("qsl") }, 100).unwrap();
        assert_eq!(calls(&sent), ["IU3ABC 40m"]);
        let not_sent = b.qsl_search(&QslFilter { sent: "noty".into(), ..filter("qsl") }, 100).unwrap();
        assert_eq!(not_sent.total, 3);
        let none = b.qsl_search(&QslFilter { rcvd: "none".into(), ..filter("qsl") }, 100).unwrap();
        assert_eq!(none.total, 3);
        let n = b.qsl_search(&QslFilter { rcvd: "N".into(), ..filter("qsl") }, 100).unwrap();
        assert_eq!(calls(&n), ["IU3ABC/P 20m"]);
        let lotw = b.qsl_search(&QslFilter { rcvd: "y".into(), ..filter("lotw") }, 100).unwrap();
        assert_eq!(calls(&lotw), ["DL1ABC 20m"]);
        let dates = b.qsl_search(&QslFilter { from: "2026-11-05".into(), to: "20261110".into(), ..filter("qsl") }, 100).unwrap();
        assert_eq!(calls(&dates), ["DL1ABC 20m", "IU3ABC 40m"]);
        let band_mode = b.qsl_search(&QslFilter { band: "20M".into(), mode: "ft8".into(), ..filter("qsl") }, 100).unwrap();
        assert_eq!(band_mode.total, 2);
        // parziale, e la barra conta per quello che e'
        assert_eq!(b.qsl_search(&QslFilter { call: "u3a".into(), ..filter("qsl") }, 100).unwrap().total, 3);
        assert_eq!(calls(&b.qsl_search(&QslFilter { call: "C/P".into(), ..filter("qsl") }, 100).unwrap()), ["IU3ABC/P 20m"]);
        // il limite tiene pochi QSO ma tutti i numeri
        let few = b.qsl_search(&filter("qsl"), 1).unwrap();
        assert_eq!((few.total, few.ids.len(), few.entries.len()), (4, 4, 1));
        // la ricevuta dei servizi solo di invio non filtra
        assert_eq!(b.qsl_search(&QslFilter { rcvd: "Y".into(), ..filter("clublog") }, 100).unwrap().total, 4);
        assert!(b.qsl_search(&filter("pippo"), 10).is_err());
        assert!(b.qsl_search(&QslFilter { sent: "X".into(), ..filter("qsl") }, 10).is_err());
        assert!(b.qsl_search(&QslFilter { from: "2026-13-40".into(), ..filter("qsl") }, 10).is_err());
    }

    #[test]
    fn group_mark_writes_only_that_service_and_side() {
        let b = book();
        let all = b.qsl_search(&filter("qsl"), 100).unwrap();
        let before: Vec<LogEntry> = all.entries.clone();
        let mark = QslMark { service: "qsl".into(), side: QslSide::Sent, flag: "Y".into(), date: "2026-12-06".into(), via: "b".into() };
        assert_eq!(b.qsl_mark(&mark, &all.ids).unwrap(), 4);
        for old in &before {
            let new = b.entry(old.id).unwrap().unwrap();
            let q = svc(&new, "qsl");
            assert_eq!((q.sent.as_str(), q.sent_date.as_str(), q.sent_via.as_str()), ("Y", "20261206", "B"));
            // la ricevuta della carta e gli altri servizi restano com'erano
            assert_eq!(q.rcvd, svc(old, "qsl").rcvd);
            for key in ["eqsl", "lotw", "qrz", "hamqth", "hrdlog", "clublog"] {
                assert_eq!(svc(&new, key), svc(old, key), "{key}");
            }
            assert_eq!(new.qsl_sent, "Y");
            assert_eq!(new.confirmed, old.confirmed);
        }
        // id che non c'e': saltato
        assert_eq!(b.qsl_mark(&mark, &[9999]).unwrap(), 0);
    }

    #[test]
    fn confirmed_is_recomputed_and_other_receipts_keep_it() {
        let b = book();
        let find = |call: &str, band: &str| b.qsl_search(&QslFilter { call: call.into(), band: band.into(), ..filter("qsl") }, 10).unwrap().ids[0];
        let first = find("IU3ABC", "20m");
        let dl = find("DL1ABC", "20m");
        let rcvd = |flag: &str| QslMark { service: "qsl".into(), side: QslSide::Rcvd, flag: flag.into(), date: String::new(), via: String::new() };
        assert!(!b.entry(first).unwrap().unwrap().confirmed);
        b.qsl_mark(&rcvd("Y"), &[first]).unwrap();
        let e = b.entry(first).unwrap().unwrap();
        assert!(e.confirmed);
        assert_eq!((svc(&e, "qsl").rcvd_date.as_str(), svc(&e, "qsl").rcvd_via.as_str()), ("", ""));
        b.qsl_mark(&rcvd("N"), &[first]).unwrap();
        assert!(!b.entry(first).unwrap().unwrap().confirmed);
        // carta No ma LoTW Si': resta confermato
        b.qsl_mark(&rcvd("N"), &[dl]).unwrap();
        let e = b.entry(dl).unwrap().unwrap();
        assert!(e.confirmed);
        assert_eq!(svc(&e, "lotw").rcvd, "Y");
    }

    #[test]
    fn card_registration_by_callsign() {
        let b = book();
        // si scrive una parte del nominativo, si spuntano due QSO, si salva con data e via
        let found = b.qsl_search(&QslFilter { call: "IU3".into(), ..filter("qsl") }, 100).unwrap();
        assert_eq!(found.total, 3);
        let chosen: Vec<i64> = found.entries.iter().filter(|e| e.call == "IU3ABC").map(|e| e.id).collect();
        let mark = QslMark { service: "qsl".into(), side: QslSide::Rcvd, flag: "Y".into(), date: "20261206".into(), via: "D".into() };
        assert_eq!(b.qsl_mark(&mark, &chosen).unwrap(), 2);
        let confirmed = b.qsl_search(&QslFilter { rcvd: "Y".into(), ..filter("qsl") }, 100).unwrap();
        assert_eq!(confirmed.total, 2);
        assert!(confirmed.entries.iter().all(|e| e.confirmed && svc(e, "qsl").rcvd_via == "D" && svc(e, "qsl").rcvd_date == "20261206"));
        // l'altro QSO del nominativo parziale non e' toccato
        let other = found.entries.iter().find(|e| e.call == "IU3ABC/P").unwrap();
        assert_eq!(svc(&b.entry(other.id).unwrap().unwrap(), "qsl").rcvd, "N");
    }

    #[test]
    fn refused_marks_change_nothing() {
        let b = book();
        let ids = b.qsl_search(&filter("qsl"), 100).unwrap().ids;
        let m = |service: &str, side, flag: &str| QslMark { service: service.into(), side, flag: flag.into(), date: String::new(), via: String::new() };
        assert!(b.qsl_mark(&m("clublog", QslSide::Rcvd, "Y"), &ids).is_err());
        assert!(b.qsl_mark(&m("qsl", QslSide::Rcvd, "Q"), &ids).is_err());
        assert!(b.qsl_mark(&m("qsl", QslSide::Sent, "X"), &ids).is_err());
        assert!(b.qsl_mark(&QslMark { date: "31/12".into(), ..m("qsl", QslSide::Sent, "Y") }, &ids).is_err());
        assert_eq!(b.qsl_search(&QslFilter { sent: "Y".into(), ..filter("qsl") }, 100).unwrap().total, 1);
        // in coda e richiesta sull'invio; la via vale solo per la carta
        assert_eq!(b.qsl_mark(&QslMark { via: "B".into(), ..m("lotw", QslSide::Sent, "Q") }, &ids).unwrap(), 4);
        let q = b.qsl_search(&QslFilter { sent: "Q".into(), ..filter("lotw") }, 100).unwrap();
        assert_eq!(q.total, 4);
        assert!(q.entries.iter().all(|e| svc(e, "lotw").sent_via.is_empty()));
    }
}
