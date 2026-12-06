//! Conferme per servizio, come in Log4OM: per QSL di carta, eQSL, LoTW, QRZ.com, HamQTH, HRDLog e Club Log una coppia inviata/ricevuta
//! (valori ADIF `Y` si', `N` no, `R` richiesta, `Q` in coda, `I` ignora; vuoto = non indicato), con data e via facoltative.
//! Il QSO e' confermato quando almeno una tra QSL di carta, eQSL, LoTW e QRZ.com e' ricevuta `Y`: la colonna `confirmed` la ricalcolano
//! i trigger del database (versione 9), mai il codice a mano.

use std::collections::HashMap;

/// Un servizio di conferma: prefisso delle colonne nel log e campi ADIF (vuoto = il servizio non ha quel campo).
#[derive(Debug, Clone, Copy)]
pub struct Service {
    /// Prefisso delle colonne (`lotw` -> `lotw_sent`, `lotw_rcvd`, `lotw_sdate`, `lotw_rdate`, `lotw_svia`, `lotw_rvia`).
    pub key: &'static str,
    pub sent: &'static str,
    pub rcvd: &'static str,
    pub sent_date: &'static str,
    pub rcvd_date: &'static str,
    pub sent_via: &'static str,
    pub rcvd_via: &'static str,
    /// La ricevuta conta per «confermato» (diplomi, DXCC).
    pub confirms: bool,
}

/// I servizi, nell'ordine della scheda del QSO.
pub const SERVICES: [Service; 7] = [
    Service { key: "qsl", sent: "QSL_SENT", rcvd: "QSL_RCVD", sent_date: "QSLSDATE", rcvd_date: "QSLRDATE", sent_via: "QSL_SENT_VIA", rcvd_via: "QSL_RCVD_VIA", confirms: true },
    Service { key: "eqsl", sent: "EQSL_QSL_SENT", rcvd: "EQSL_QSL_RCVD", sent_date: "EQSL_QSLSDATE", rcvd_date: "EQSL_QSLRDATE", sent_via: "", rcvd_via: "", confirms: true },
    Service { key: "lotw", sent: "LOTW_QSL_SENT", rcvd: "LOTW_QSL_RCVD", sent_date: "LOTW_QSLSDATE", rcvd_date: "LOTW_QSLRDATE", sent_via: "", rcvd_via: "", confirms: true },
    Service {
        key: "qrz",
        sent: "QRZCOM_QSO_UPLOAD_STATUS",
        rcvd: "QRZCOM_QSO_DOWNLOAD_STATUS",
        sent_date: "QRZCOM_QSO_UPLOAD_DATE",
        rcvd_date: "QRZCOM_QSO_DOWNLOAD_DATE",
        sent_via: "",
        rcvd_via: "",
        confirms: true,
    },
    Service { key: "hamqth", sent: "HAMQTH_QSO_UPLOAD_STATUS", rcvd: "", sent_date: "HAMQTH_QSO_UPLOAD_DATE", rcvd_date: "", sent_via: "", rcvd_via: "", confirms: false },
    Service { key: "hrdlog", sent: "HRDLOG_QSO_UPLOAD_STATUS", rcvd: "", sent_date: "HRDLOG_QSO_UPLOAD_DATE", rcvd_date: "", sent_via: "", rcvd_via: "", confirms: false },
    Service { key: "clublog", sent: "CLUBLOG_QSO_UPLOAD_STATUS", rcvd: "", sent_date: "CLUBLOG_QSO_UPLOAD_DATE", rcvd_date: "", sent_via: "", rcvd_via: "", confirms: false },
];

/// I sei campi di un servizio, nell'ordine delle colonne.
pub const PARTS: [&str; 6] = ["sent", "rcvd", "sdate", "rdate", "svia", "rvia"];

/// Lo stato di un servizio per un QSO.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct QslStatus {
    /// `qsl`, `eqsl`, `lotw`, `qrz`, `hamqth`, `hrdlog`, `clublog`.
    pub service: String,
    #[serde(default)]
    pub sent: String,
    #[serde(default)]
    pub rcvd: String,
    /// `AAAAMMGG` o vuoto.
    #[serde(default)]
    pub sent_date: String,
    #[serde(default)]
    pub rcvd_date: String,
    /// `B` bureau, `D` diretta, `E` elettronica, `M` manager, o vuoto.
    #[serde(default)]
    pub sent_via: String,
    #[serde(default)]
    pub rcvd_via: String,
}

impl QslStatus {
    fn parts(&self) -> [&str; 6] {
        [&self.sent, &self.rcvd, &self.sent_date, &self.rcvd_date, &self.sent_via, &self.rcvd_via]
    }
}

/// Lo stato di un servizio come va a log: `Y`, `N`, `R`, `Q`, `I` o vuoto (qualunque altra cosa = non indicato).
pub fn status_flag(s: &str) -> &'static str {
    match s.trim().to_ascii_uppercase().as_str() {
        "Y" => "Y",
        "N" => "N",
        "R" => "R",
        "Q" => "Q",
        "I" => "I",
        _ => "",
    }
}

/// La via di una QSL: `B`, `D`, `E`, `M` o vuoto.
pub fn via_flag(s: &str) -> &'static str {
    match s.trim().to_ascii_uppercase().as_str() {
        "B" => "B",
        "D" => "D",
        "E" => "E",
        "M" => "M",
        _ => "",
    }
}

/// Una data `AAAAMMGG` valida (anche scritta `AAAA-MM-GG`), altrimenti vuoto.
pub fn date_flag(s: &str) -> String {
    let d: String = s.trim().chars().filter(|c| *c != '-').collect();
    let ok = d.len() == 8
        && d.chars().all(|c| c.is_ascii_digit())
        && matches!(d[4..6].parse::<u32>(), Ok(1..=12))
        && matches!(d[6..8].parse::<u32>(), Ok(1..=31));
    if ok { d } else { String::new() }
}

/// Lo stato normalizzato: valori fuori dall'insieme ADIF diventano vuoti; i campi che il servizio non ha restano vuoti.
pub fn normalized(svc: &Service, s: &QslStatus) -> QslStatus {
    QslStatus {
        service: svc.key.to_string(),
        sent: status_flag(&s.sent).to_string(),
        rcvd: if svc.rcvd.is_empty() { String::new() } else { status_flag(&s.rcvd).to_string() },
        sent_date: date_flag(&s.sent_date),
        rcvd_date: if svc.rcvd.is_empty() { String::new() } else { date_flag(&s.rcvd_date) },
        sent_via: via_flag(&s.sent_via).to_string(),
        rcvd_via: if svc.rcvd.is_empty() { String::new() } else { via_flag(&s.rcvd_via).to_string() },
    }
}

/// Le colonne di tutti i servizi, nell'ordine di [`SERVICES`] e [`PARTS`].
pub fn columns() -> Vec<String> {
    SERVICES.iter().flat_map(|s| PARTS.iter().map(move |p| format!("{}_{p}", s.key))).collect()
}

/// Gli stati letti da 42 valori consecutivi di una riga (a partire da `first`).
pub fn from_row(r: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<Vec<QslStatus>> {
    let mut out = Vec::with_capacity(SERVICES.len());
    for (i, svc) in SERVICES.iter().enumerate() {
        let at = first + i * PARTS.len();
        out.push(QslStatus {
            service: svc.key.to_string(),
            sent: r.get(at)?,
            rcvd: r.get(at + 1)?,
            sent_date: r.get(at + 2)?,
            rcvd_date: r.get(at + 3)?,
            sent_via: r.get(at + 4)?,
            rcvd_via: r.get(at + 5)?,
        });
    }
    Ok(out)
}

/// Gli stati vuoti di tutti i servizi.
pub fn empty() -> Vec<QslStatus> {
    SERVICES.iter().map(|s| QslStatus { service: s.key.to_string(), ..QslStatus::default() }).collect()
}

/// Lo stato del servizio `key` in un elenco (vuoto se manca).
pub fn find<'a>(list: &'a [QslStatus], key: &str) -> Option<&'a QslStatus> {
    list.iter().find(|s| s.service == key)
}

/// Gli stati dei servizi da un record ADIF (nomi dei campi in maiuscolo, come da `parse_records`).
pub fn from_adif(record: &HashMap<String, String>) -> Vec<QslStatus> {
    let get = |k: &str| if k.is_empty() { String::new() } else { record.get(k).cloned().unwrap_or_default() };
    SERVICES
        .iter()
        .map(|svc| {
            normalized(
                svc,
                &QslStatus {
                    service: svc.key.to_string(),
                    sent: get(svc.sent),
                    rcvd: get(svc.rcvd),
                    sent_date: get(svc.sent_date),
                    rcvd_date: get(svc.rcvd_date),
                    sent_via: get(svc.sent_via),
                    rcvd_via: get(svc.rcvd_via),
                },
            )
        })
        .collect()
}

/// Le coppie (campo ADIF in minuscolo, valore) di uno stato, solo per i campi che il servizio ha.
pub fn adif_fields(svc: &Service, s: &QslStatus) -> Vec<(String, String)> {
    let tags = [svc.sent, svc.rcvd, svc.sent_date, svc.rcvd_date, svc.sent_via, svc.rcvd_via];
    tags.iter().zip(s.parts()).filter(|(t, _)| !t.is_empty()).map(|(t, v)| (t.to_ascii_lowercase(), v.to_string())).collect()
}

/// L'espressione SQL «il QSO e' confermato» sulle colonne della riga.
fn confirmed_expr(fallback: &str) -> String {
    let rcvd: Vec<String> = SERVICES.iter().filter(|s| s.confirms).map(|s| format!("{}_rcvd", s.key)).collect();
    let any_yes = rcvd.iter().map(|c| format!("{c} = 'Y'")).collect::<Vec<_>>().join(" OR ");
    let any_set = rcvd.iter().map(|c| format!("{c} <> ''")).collect::<Vec<_>>().join(" OR ");
    format!("CASE WHEN {any_yes} THEN 1 WHEN {any_set} THEN 0 ELSE {fallback} END")
}

/// La migrazione alla versione 9 (dentro una transazione di chi chiama): colonne per servizio, conferme di prima nel servizio giusto,
/// trigger che tengono `confirmed` calcolato.
pub(crate) fn migrate_v9(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    let existing: Vec<String> = {
        let mut stmt = conn.prepare("PRAGMA table_info(qso)")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
        rows.collect::<Result<_, _>>()?
    };
    let mut sql = String::new();
    for c in columns() {
        if !existing.iter().any(|e| e.eq_ignore_ascii_case(&c)) {
            sql.push_str(&format!("ALTER TABLE qso ADD COLUMN {c} TEXT NOT NULL DEFAULT '';\n"));
        }
    }
    // Prima della versione 9 la colonna `confirmed` univa tutto e il log non diceva da dove veniva la conferma (importazione ADIF con
    // carta, LoTW o eQSL; dalla versione 8 anche QSL di carta a mano e scarico da LoTW). Nessun QSO confermato smette di esserlo:
    // - QSL di carta non indicata: la conferma passa alla carta (il ripiego richiesto, e il caso di tutti i log prima della versione 8);
    // - QSL di carta indicata ma non ricevuta (N, R, Q, I): la carta non e' la fonte, quindi «LoTW ricevuta» (scarico da LoTW).
    sql.push_str("UPDATE qso SET lotw_rcvd = 'Y' WHERE confirmed = 1 AND qsl_rcvd NOT IN ('Y', '');\n");
    sql.push_str("UPDATE qso SET qsl_rcvd = 'Y' WHERE confirmed = 1 AND qsl_rcvd = '';\n");
    sql.push_str(&format!(
        "CREATE TRIGGER IF NOT EXISTS qso_confirmed_insert AFTER INSERT ON qso BEGIN
             UPDATE qso SET confirmed = {} WHERE id = NEW.id;
         END;
         CREATE TRIGGER IF NOT EXISTS qso_confirmed_update AFTER UPDATE OF {} ON qso BEGIN
             UPDATE qso SET confirmed = {} WHERE id = NEW.id;
         END;
         PRAGMA user_version = 9;",
        confirmed_expr("CASE WHEN NEW.confirmed = 1 THEN 0 ELSE NEW.confirmed END"),
        SERVICES.iter().filter(|s| s.confirms).map(|s| format!("{}_rcvd", s.key)).collect::<Vec<_>>().join(", "),
        confirmed_expr("NULL"),
    ));
    conn.execute_batch(&sql)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_and_dates_are_normalized() {
        assert_eq!((status_flag("y"), status_flag(" q "), status_flag("si"), status_flag("V")), ("Y", "Q", "", ""));
        assert_eq!((via_flag("b"), via_flag("x")), ("B", ""));
        assert_eq!((date_flag("2026-12-06"), date_flag("20261340"), date_flag("")), ("20261206".to_string(), String::new(), String::new()));
    }

    #[test]
    fn services_without_receipt_keep_it_empty() {
        let hamqth = SERVICES[4];
        let s = normalized(&hamqth, &QslStatus { sent: "Y".into(), rcvd: "Y".into(), ..QslStatus::default() });
        assert_eq!((s.sent.as_str(), s.rcvd.as_str()), ("Y", ""));
    }
}
