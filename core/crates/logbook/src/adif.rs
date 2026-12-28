//! Formato ADIF: ogni campo e' `<NOME:lunghezza-in-byte>valore`.

use std::fmt::Write;

use aurora_core::{
    version::{APP_NAME, APP_VERSION},
    QsoRecord,
};

/// La versione ADIF scritta nelle intestazioni.
pub const ADIF_VERSION: &str = "3.1.8";

/// Il contest a cui appartiene uno scambio (per i campi speciali di Field Day e RTTY Roundup).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Contest {
    #[default]
    None,
    /// ARRL Field Day: `classe sezione` (`2A EMA`).
    FieldDay,
    /// ARRL RTTY Roundup / FT Roundup: `rapporto stato` o `rapporto seriale`.
    Rtty,
}

/// I campi ADIF di uno scambio di contest inviato (`x_sent`) e ricevuto (`x_rcvd`), con le regole di `AdifQso::to_adif` di WSJT-X 3.2
/// (`logbook/AdifQso.cpp`, GPL-3.0): due parole con l'ultima numerica = seriale (`STX`/`SRX`); due parole con la prima numerica di piu'
/// di tre cifre = rapporto+seriale del contest EU VHF (si tiene il seriale); Field Day = `CONTEST_ID`, `SRX_STRING`, `CLASS`, `ARRL_SECT`;
/// RTTY Roundup con lo stato = `STATE`; altrimenti lo scambio intero in `STX_STRING`/`SRX_STRING`. Una parola sola non e' uno scambio.
pub fn contest_fields(x_sent: &str, x_rcvd: &str, contest: Contest) -> Vec<(&'static str, String)> {
    let positive = |w: &str| w.parse::<u32>().is_ok_and(|n| n > 0);
    let mut out = Vec::new();
    let sent: Vec<&str> = x_sent.split_whitespace().collect();
    if sent.len() > 1 {
        if sent.len() == 2 && positive(sent[1]) {
            out.push(("STX", sent[1].to_string()));
        } else if sent.len() == 2 && positive(sent[0]) && sent[0].len() > 3 {
            out.push(("STX", sent[0][2..].to_string()));
        } else {
            out.push(("STX_STRING", x_sent.trim().to_string()));
        }
    }
    let rcvd: Vec<&str> = x_rcvd.split_whitespace().collect();
    if rcvd.len() > 1 {
        if rcvd.len() == 2 && positive(rcvd[1]) {
            out.push(("SRX", rcvd[1].to_string()));
        } else if rcvd.len() == 2 && positive(rcvd[0]) && rcvd[0].len() > 3 {
            out.push(("SRX", rcvd[0][2..].to_string()));
        } else if rcvd.len() == 2 && contest == Contest::FieldDay {
            out.push(("CONTEST_ID", "ARRL-FIELD-DAY".to_string()));
            out.push(("SRX_STRING", x_rcvd.trim().to_string()));
            out.push(("CLASS", rcvd[0].to_string()));
            out.push(("ARRL_SECT", rcvd[1].to_string()));
        } else if rcvd.len() == 2 && contest == Contest::Rtty {
            out.push(("STATE", rcvd[1].to_string()));
        } else {
            out.push(("SRX_STRING", x_rcvd.trim().to_string()));
        }
    }
    out
}

impl Contest {
    /// Il contest di uno scambio ricevuto, dalla sua forma: `2A EMA` (classe con lettera A-F e sezione) e' Field Day, `579 WI` (rapporto e
    /// sigla di stato) e' RTTY Roundup; il resto non ha campi speciali.
    pub fn guess(x_rcvd: &str) -> Contest {
        let w: Vec<&str> = x_rcvd.split_whitespace().collect();
        let [a, b] = w.as_slice() else { return Contest::None };
        let letters = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphabetic());
        let class = a.len() >= 2 && a[..a.len() - 1].chars().all(|c| c.is_ascii_digit()) && a.ends_with(|c: char| ('A'..='F').contains(&c));
        if class && letters(b) {
            Contest::FieldDay
        } else if a.len() == 3 && a.starts_with('5') && a.chars().all(|c| c.is_ascii_digit()) && letters(b) {
            Contest::Rtty
        } else {
            Contest::None
        }
    }
}

/// I campi dello scambio di contest di un QSO (` <NOME:n>valore` ciascuno), vuoto fuori dai contest.
fn contest_suffix(q: &QsoRecord, lower: bool) -> String {
    let mut out = String::new();
    for (name, value) in contest_fields(&q.exch_sent, &q.exch_rcvd, Contest::guess(&q.exch_rcvd)) {
        let name = if lower { name.to_ascii_lowercase() } else { name.to_string() };
        jtdx_field(&mut out, &name, &value);
    }
    out
}

pub fn field(out: &mut String, name: &str, value: &str) {
    if !value.is_empty() {
        let _ = write!(out, "<{name}:{}>{value}", value.len());
    }
}

pub fn header() -> String {
    let mut h = String::from("Esportazione Aurora\n");
    // 3.1.8 come WSJT-X 3.3 (`Network/MessageClient.cpp`, `logbook/WorkedBefore.cpp`)
    field(&mut h, "ADIF_VER", ADIF_VERSION);
    field(&mut h, "PROGRAMID", APP_NAME);
    field(&mut h, "PROGRAMVERSION", APP_VERSION);
    h.push_str("<EOH>\n");
    h
}

/// `date` e' `AAAAMMGG` (UTC) del momento in cui il QSO e' stato registrato.
pub fn record(q: &QsoRecord, date: &str) -> String {
    let secs = q.time_ms / 1000;
    let time_on = format!("{:02}{:02}{:02}", secs / 3600 % 24, secs / 60 % 60, secs % 60);
    let freq_mhz = format!("{}.{:06}", q.freq_hz / 1_000_000, q.freq_hz % 1_000_000);
    let mut r = String::new();
    field(&mut r, "CALL", &q.call);
    field(&mut r, "GRIDSQUARE", &q.grid);
    field(&mut r, "BAND", &q.band);
    field(&mut r, "MODE", &q.mode);
    field(&mut r, "FREQ", &freq_mhz);
    field(&mut r, "RST_SENT", &q.rst_sent);
    field(&mut r, "RST_RCVD", &q.rst_rcvd);
    field(&mut r, "QSO_DATE", date);
    field(&mut r, "TIME_ON", &time_on);
    r.push_str("<EOR>\n");
    r
}

/// Chi registra il QSO: i dati della stazione che JTDX mette in ogni record (`STATION_CALLSIGN`, `MY_GRIDSQUARE`, `TX_PWR`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Station {
    pub call: String,
    pub grid: String,
    /// Potenza in watt come l'ha scritta l'operatore; vuota = nessun `TX_PWR` (come JTDX con «Save Tx power» spento).
    pub tx_power: String,
}

/// Data (`AAAAMMGG`) e ora (`HHMMSS`) UTC da millisecondi Unix.
pub fn utc_datetime(unix_ms: u64) -> (String, String) {
    let secs = unix_ms / 1000;
    (utc_date(secs), format!("{:02}{:02}{:02}", secs / 3600 % 24, secs / 60 % 60, secs % 60))
}

/// Inizio e fine del QSO come `(QSO_DATE, TIME_ON, QSO_DATE_OFF, TIME_OFF)`. Senza gli istanti completi si usa l'ora del giorno di `time_ms`
/// con la data `fallback_date`, per inizio e fine.
pub(crate) fn qso_times(q: &QsoRecord, fallback_date: &str) -> (String, String, String, String) {
    if q.time_on_unix_ms == 0 {
        let secs = q.time_ms / 1000;
        let time = format!("{:02}{:02}{:02}", secs / 3600 % 24, secs / 60 % 60, secs % 60);
        return (fallback_date.to_string(), time.clone(), fallback_date.to_string(), time);
    }
    let (date_on, time_on) = utc_datetime(q.time_on_unix_ms);
    let off = if q.time_off_unix_ms >= q.time_on_unix_ms { q.time_off_unix_ms } else { q.time_on_unix_ms };
    let (date_off, time_off) = utc_datetime(off);
    (date_on, time_on, date_off, time_off)
}

pub(crate) fn freq_mhz(freq_hz: u64) -> String {
    format!("{}.{:06}", freq_hz / 1_000_000, freq_hz % 1_000_000)
}

/// Un campo come lo scrive JTDX: sempre, anche vuoto (`<RST_SENT:0>`), preceduto da uno spazio.
fn jtdx_field(out: &mut String, name: &str, value: &str) {
    let _ = write!(out, " <{name}:{}>{value}", value.len());
}

/// Il modo ADIF dei modi che la specifica tratta come sottomodi (`AdifQso.cpp` di WSJT-X 3.3.0-beta6): FT4, Q65, FST4, FST4W in `MFSK`, PSK31, PSK63 e QPSK31
/// in `PSK`, THROB1-4 e THRBX1-4 in `THRB`, AMTORFEC e SITORB in `TOR`. `None` per i modi che sono gia' un modo ADIF (FT8, JT65, JT9, MSK144, RTTY, CW, SSTV...).
pub fn adif_parent_mode(mode: &str) -> Option<&'static str> {
    match mode {
        "FT4" | "Q65" | "FST4" | "FST4W" | "JTTY" => Some("MFSK"),
        "PSK31" | "PSK63" | "PSK125" | "QPSK31" => Some("PSK"),
        // Throb e ThrobX: sottomodi di THRB (ADIF 3.1.4)
        "THROB1" | "THROB2" | "THROB4" | "THRBX" | "THRBX1" | "THRBX2" | "THRBX4" => Some("THRB"),
        // Amtor FEC e SITOR-B: sottomodi di TOR (ADIF 3.1.4)
        "AMTORFEC" | "SITORB" => Some("TOR"),
        _ => None,
    }
}

/// I sottomodi di Olivia che ADIF 3.1.4 definisce (tabella «Submode Enumeration»): gli altri toni e bande non hanno un sottomodo valido.
const OLIVIA_SUBMODES: &[&str] = &["OLIVIA 4/125", "OLIVIA 4/250", "OLIVIA 8/250", "OLIVIA 8/500", "OLIVIA 16/500", "OLIVIA 16/1000", "OLIVIA 32/1000"];

/// Come si scrive un modo nell'ADIF: il `MODE` e, se c'e', il `SUBMODE`. I sottomodi ADIF (FT4, PSK31...) escono come modo padre con
/// `SUBMODE`; Olivia e' `OLIVIA` (con il sottomodo, per esempio `OLIVIA 8/250`, solo se e' uno di quelli di ADIF); Contestia e' `CONTESTI`
/// e per ADIF non ha sottomodi; gli altri col proprio nome.
pub fn adif_mode_fields(mode: &str) -> (String, Option<String>) {
    if let Some(parent) = adif_parent_mode(mode) {
        return (parent.to_string(), Some(mode.to_string()));
    }
    let upper = mode.trim().to_ascii_uppercase();
    if upper.starts_with("OLIVIA") {
        let sub = OLIVIA_SUBMODES.iter().find(|s| **s == upper).map(|s| (*s).to_string());
        return ("OLIVIA".to_string(), sub);
    }
    if upper.starts_with("CONTESTI") {
        return ("CONTESTI".to_string(), None);
    }
    (mode.to_string(), None)
}

/// Per i programmi di log che non leggono `SUBMODE` (per esempio EasyLog5, #251): ogni `MODE=PSK` seguito da `SUBMODE=PSK31`, `PSK63`, `PSK125`, `QPSK31`...
/// diventa `MODE=PSK31` (ecc.) e il `SUBMODE` sparisce. Il file che ne esce NON e' ADIF valido per LoTW, Club Log o QRZ: si usa solo su richiesta.
/// Si riconosce la coppia come la scrive `jtdx_mode` (`<mode:3>PSK <submode:N>VALORE`, maiuscole o minuscole); il resto del testo non cambia.
pub fn flatten_psk_submodes(text: &str) -> String {
    const HEAD: &str = "<mode:3>psk <submode:";
    let low = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(rel) = low[at..].find(HEAD) {
        let start = at + rel;
        let after = start + HEAD.len();
        let Some(close) = low[after..].find('>') else { break };
        let len_end = after + close;
        let value = low[after..len_end].parse::<usize>().ok().and_then(|n| text.get(len_end + 1..len_end + 1 + n).map(|v| (n, v)));
        match value {
            Some((n, v)) if v.to_ascii_uppercase().starts_with("PSK") || v.to_ascii_uppercase().starts_with("QPSK") => {
                out.push_str(&text[at..start]);
                // la scritta «mode» resta com'era (maiuscola o minuscola)
                out.push_str(&format!("<{}:{n}>{v}", &text[start + 1..start + 5]));
                at = len_end + 1 + n;
            }
            _ => {
                out.push_str(&text[at..after]);
                at = after;
            }
        }
    }
    out.push_str(&text[at..]);
    out
}

/// Il modo come lo scrive JTDX: i sottomodi ADIF (FT4, Q65, PSK31...) come modo padre con `SUBMODE`, gli altri col proprio nome. Prima solo FT4: PSK31,
/// PSK63 e Q65 uscivano come `MODE`, che per ADIF 3.1 non e' un modo valido (LoTW, ClubLog e QRZ potevano rifiutarli).
fn jtdx_mode(out: &mut String, mode: &str, upper: bool) {
    let (parent, sub) = adif_mode_fields(mode);
    jtdx_field(out, if upper { "MODE" } else { "mode" }, &parent);
    if let Some(sub) = sub {
        jtdx_field(out, if upper { "SUBMODE" } else { "submode" }, &sub);
    }
}

/// Il commento che la finestra di registrazione di JTDX propone (`LogQSO::initLogQSO`): con «Rapporto dB nel commento» il modo e i due rapporti
/// (`FT8  Sent: -10  Rcvd: -12`, il rapporto vuoto si salta), poi con «Distanza nei commenti» `Distance: <distanza>` (preceduto da due spazi se c'e' gia'
/// altro). `distance` e' il testo dell'etichetta della distanza come in JTDX (`1234 km` o `1234 mi`, vuoto se il locatore non si sa).
pub fn log_comment(mode: &str, rst_sent: &str, rst_rcvd: &str, distance: &str, report_in_comments: bool, distance_in_comments: bool) -> String {
    let mut t = String::new();
    if report_in_comments {
        t.push_str(mode);
        if !rst_sent.is_empty() {
            t.push_str("  Sent: ");
            t.push_str(rst_sent);
        }
        if !rst_rcvd.is_empty() {
            t.push_str("  Rcvd: ");
            t.push_str(rst_rcvd);
        }
    }
    if distance_in_comments {
        if t.is_empty() {
            t.push_str("Distance: ");
        } else {
            t.push_str("  Distance: ");
        }
        t.push_str(distance);
    }
    t
}

/// Il modo che finisce nel record: con «Converti il modo in RTTY» (`toRTTY`) i modi che cominciano per `JT9` diventano `RTTY` (`LogQSO::initLogQSO`,
/// `log_as_RTTY() and mode.left(3)=="JT9"`). FT8 e FT4 non cambiano mai: l'opzione di JTDX riguarda solo JT9.
pub fn log_mode(mode: &str, to_rtty: bool) -> String {
    if to_rtty && mode.starts_with("JT9") { "RTTY".to_string() } else { mode.to_string() }
}

/// Il record ADIF che JTDX manda al secondo server UDP (`myadif2` di `LogQSO::accept`, quello di Log4OM2): campi in questo ordine,
/// nomi in maiuscolo, separati da uno spazio, nessuna intestazione, chiuso da `<EOR>` senza andare a capo.
/// `NAME` e `COMMENT` (dopo il locatore) solo se non vuoti; la potenza del QSO vale piu' di quella della stazione.
pub fn jtdx_record(q: &QsoRecord, station: &Station, fallback_date: &str) -> String {
    jtdx_record_with(q, station, fallback_date, None)
}

/// Come [`jtdx_record`]; con `eqsl_date` (`AAAAMMGG`, oggi UTC) aggiunge ` <EQSL_QSL_SENT:1>Y <EQSL_QSLSDATE:8>data` come JTDX con l'invio a eQSL acceso.
pub fn jtdx_record_with(q: &QsoRecord, station: &Station, fallback_date: &str, eqsl_date: Option<&str>) -> String {
    let (date_on, time_on, date_off, time_off) = qso_times(q, fallback_date);
    let mut r = String::new();
    jtdx_field(&mut r, "BAND", &q.band);
    jtdx_field(&mut r, "STATION_CALLSIGN", &station.call);
    // JTDX: 8 caratteri se il locatore ne ha almeno 8, intero se ne ha almeno 4, altrimenti niente
    if station.grid.len() > 7 {
        jtdx_field(&mut r, "MY_GRIDSQUARE", station.grid.get(..8).unwrap_or(&station.grid));
    } else if station.grid.len() > 3 {
        jtdx_field(&mut r, "MY_GRIDSQUARE", &station.grid);
    }
    jtdx_field(&mut r, "CALL", &q.call);
    jtdx_field(&mut r, "FREQ", &freq_mhz(q.freq_hz));
    jtdx_mode(&mut r, &q.mode, true);
    jtdx_field(&mut r, "QSO_DATE", &date_on);
    jtdx_field(&mut r, "TIME_ON", &time_on);
    jtdx_field(&mut r, "QSO_DATE_OFF", &date_off);
    jtdx_field(&mut r, "TIME_OFF", &time_off);
    jtdx_field(&mut r, "RST_SENT", &q.rst_sent);
    jtdx_field(&mut r, "RST_RCVD", &q.rst_rcvd);
    let power = if q.tx_power.is_empty() { &station.tx_power } else { &q.tx_power };
    if !power.is_empty() {
        jtdx_field(&mut r, "TX_PWR", power);
    }
    if q.grid.len() > 3 {
        jtdx_field(&mut r, "GRIDSQUARE", &q.grid);
    }
    if !q.name.is_empty() {
        jtdx_field(&mut r, "NAME", &q.name);
    }
    if !q.qth.is_empty() {
        jtdx_field(&mut r, "QTH", &q.qth);
    }
    // lo stato dalla ricerca dei nominativi; nei contest «STATE» puo' essere gia' lo scambio ricevuto
    if !q.state.is_empty() && q.exch_rcvd.is_empty() {
        jtdx_field(&mut r, "STATE", &q.state);
    }
    if !q.country.is_empty() {
        jtdx_field(&mut r, "COUNTRY", &q.country);
    }
    if !q.comment.is_empty() {
        jtdx_field(&mut r, "COMMENT", &q.comment);
    }
    if !q.prop_mode.is_empty() {
        jtdx_field(&mut r, "PROP_MODE", &q.prop_mode);
    }
    // il parco POTA del corrispondente dagli spot (#176): `SIG`/`SIG_INFO`, non `MY_SIG` (quello e' il parco dell'attivatore)
    if !q.pota_ref.is_empty() {
        jtdx_field(&mut r, "SIG", "POTA");
        jtdx_field(&mut r, "SIG_INFO", &q.pota_ref);
    }
    r.push_str(&contest_suffix(q, false));
    if let Some(date) = eqsl_date {
        r.push_str(" <EQSL_QSL_SENT:1>Y");
        jtdx_field(&mut r, "EQSL_QSLSDATE", date);
    }
    r.push_str(" <EOR>");
    r.trim().to_string()
}

/// L'intestazione del file ADIF di JTDX (`wsjtx_log.adi`): una riga, poi i record. Va a capo come JTDX su Windows (CR LF).
pub const JTDX_FILE_HEADER: &str = "WSJT-X ADIF Export<eoh>\r\n";

/// La riga che JTDX aggiunge a `wsjtx_log.adi` (`ADIF::addQSOToFile`), con CR LF: nomi in minuscolo, locatore anche se vuoto
/// (`<gridsquare:0>`), `STATION_CALLSIGN` e `MY_GRIDSQUARE` interi, `TX_PWR` solo se c'e'. Ordine diverso da quello del datagramma UDP.
pub fn jtdx_file_record(q: &QsoRecord, station: &Station, fallback_date: &str) -> String {
    jtdx_file_record_with(q, station, fallback_date, false)
}

/// Come [`jtdx_file_record`]; con `eqsl` aggiunge ` <eqsl_qsl_sent:1>Y` (invio a eQSL acceso).
pub fn jtdx_file_record_with(q: &QsoRecord, station: &Station, fallback_date: &str, eqsl: bool) -> String {
    let (date_on, time_on, date_off, time_off) = qso_times(q, fallback_date);
    let mut r = String::from("<call:");
    let _ = write!(r, "{}>{}", q.call.len(), q.call);
    jtdx_field(&mut r, "gridsquare", &q.grid);
    jtdx_mode(&mut r, &q.mode, false);
    jtdx_field(&mut r, "rst_sent", &q.rst_sent);
    jtdx_field(&mut r, "rst_rcvd", &q.rst_rcvd);
    jtdx_field(&mut r, "qso_date", &date_on);
    jtdx_field(&mut r, "time_on", &time_on);
    jtdx_field(&mut r, "qso_date_off", &date_off);
    jtdx_field(&mut r, "time_off", &time_off);
    jtdx_field(&mut r, "band", &q.band);
    jtdx_field(&mut r, "freq", &freq_mhz(q.freq_hz));
    jtdx_field(&mut r, "station_callsign", &station.call);
    jtdx_field(&mut r, "my_gridsquare", &station.grid);
    let power = if q.tx_power.is_empty() { &station.tx_power } else { &q.tx_power };
    if !power.is_empty() {
        jtdx_field(&mut r, "tx_pwr", power);
    }
    // `ADIF::addQSOToFile`: prima il commento, poi il nome, poi (con eQSL) `eqsl_qsl_sent`
    if !q.comment.is_empty() {
        jtdx_field(&mut r, "comment", &q.comment);
    }
    if !q.name.is_empty() {
        jtdx_field(&mut r, "name", &q.name);
    }
    if !q.qth.is_empty() {
        jtdx_field(&mut r, "qth", &q.qth);
    }
    // dalla ricerca QRZ.com/HamQTH (#162); nei contest «state» puo' essere gia' lo scambio ricevuto
    if !q.state.is_empty() && q.exch_rcvd.is_empty() {
        jtdx_field(&mut r, "state", &q.state);
    }
    if !q.country.is_empty() {
        jtdx_field(&mut r, "country", &q.country);
    }
    if !q.prop_mode.is_empty() {
        jtdx_field(&mut r, "prop_mode", &q.prop_mode);
    }
    // il parco POTA del corrispondente dagli spot (#176): `SIG`/`SIG_INFO`, non `MY_SIG` (quello e' il parco dell'attivatore)
    if !q.pota_ref.is_empty() {
        jtdx_field(&mut r, "sig", "POTA");
        jtdx_field(&mut r, "sig_info", &q.pota_ref);
    }
    // la QSL di carta scritta a mano (Y o N); vuota = non indicata, niente campo
    for (name, v) in [("qsl_sent", &q.qsl_sent), ("qsl_rcvd", &q.qsl_rcvd)] {
        let v = crate::qsl_flag(v);
        if !v.is_empty() {
            jtdx_field(&mut r, name, v);
        }
    }
    r.push_str(&contest_suffix(q, true));
    if eqsl {
        r.push_str(" <eqsl_qsl_sent:1>Y");
    }
    r.push_str(" <eor>\r\n");
    r
}

/// Data civile UTC (`AAAAMMGG`) da secondi Unix (algoritmo di Howard Hinnant).
pub fn utc_date(unix_secs: u64) -> String {
    format!("{:08}", aurora_core::adif::utc_day(unix_secs))
}

#[cfg(test)]
mod prop_mode_tests {
    use super::*;

    #[test]
    fn eme_qso_writes_prop_mode_in_udp_and_file_records() {
        let station = Station { call: "IU3ABC".into(), grid: "IO91wm".into(), tx_power: String::new() };
        let q = QsoRecord { call: "IU3ABC".into(), band: "2m".into(), mode: "Q65".into(), freq_hz: 144_120_000, prop_mode: "EME".into(), ..Default::default() };
        assert!(jtdx_record(&q, &station, "20261201").contains("<PROP_MODE:3>EME"));
        assert!(jtdx_file_record(&q, &station, "20261201").contains("<prop_mode:3>EME"));
        let plain = QsoRecord { prop_mode: String::new(), ..q };
        assert!(!jtdx_record(&plain, &station, "20261201").contains("PROP_MODE"));
    }

    /// Il parco POTA del corrispondente (#176) va in `SIG`/`SIG_INFO`; vuoto non scrive niente.
    #[test]
    fn hunted_park_writes_sig_and_sig_info() {
        let station = Station { call: "IU3ABC".into(), grid: "IO91wm".into(), tx_power: String::new() };
        let q = QsoRecord { call: "IU3ABC".into(), band: "20m".into(), mode: "FT8".into(), freq_hz: 14_074_000, pota_ref: "IT-0001".into(), ..Default::default() };
        assert!(jtdx_record(&q, &station, "20261201").contains("<SIG:4>POTA <SIG_INFO:7>IT-0001"));
        assert!(jtdx_file_record(&q, &station, "20261201").contains("<sig:4>POTA <sig_info:7>IT-0001"));
        let plain = QsoRecord { pota_ref: String::new(), ..q };
        assert!(!jtdx_record(&plain, &station, "20261201").contains("<SIG:"));
    }
}

#[cfg(test)]
mod tests {
    use aurora_core::QsoRecord;

    #[test]
    fn contest_exchanges_become_the_adif_fields_of_wsjtx() {
        use super::{contest_fields, header, Contest};
        let f = |s: &str, r: &str, c: Contest| contest_fields(s, r, c);
        assert_eq!(f("599 0013", "599 0042", Contest::None), vec![("STX", "0013".to_string()), ("SRX", "0042".to_string())]);
        // EU VHF: rapporto+seriale e locatore
        assert_eq!(f("59013 JN45", "57101 JO22", Contest::None), vec![("STX", "013".to_string()), ("SRX", "101".to_string())]);
        // Field Day
        assert_eq!(
            f("2A EMA", "3B WMA", Contest::FieldDay),
            vec![("STX_STRING", "2A EMA".to_string()), ("CONTEST_ID", "ARRL-FIELD-DAY".to_string()), ("SRX_STRING", "3B WMA".to_string()), ("CLASS", "3B".to_string()), ("ARRL_SECT", "WMA".to_string())]
        );
        // RTTY Roundup con lo stato
        assert_eq!(f("579 MA", "579 CT", Contest::Rtty), vec![("STX_STRING", "579 MA".to_string()), ("STATE", "CT".to_string())]);
        // scambio senza regole speciali: intero
        assert_eq!(f("", "R 2A", Contest::None), vec![("SRX_STRING", "R 2A".to_string())]);
        // un rapporto solo non e' uno scambio
        assert!(f("-10", "-12", Contest::None).is_empty());
        assert!(header().contains("<ADIF_VER:5>3.1.8"));
        assert_eq!(Contest::guess("2A EMA"), Contest::FieldDay);
        assert_eq!(Contest::guess("579 WI"), Contest::Rtty);
        assert_eq!(Contest::guess("579 0013"), Contest::None);
    }

    /// Lo scambio del QSO entra nei record (UDP e file) con i campi di `contest_fields`; senza scambio i record restano quelli di prima.
    #[test]
    fn the_contest_exchange_of_a_qso_goes_into_the_records() {
        let station = Station { call: "IU3ABC".into(), grid: "JN65".into(), tx_power: String::new() };
        let mut q = sample("FT8");
        let plain = jtdx_record(&q, &station, "20261024");
        assert!(!plain.contains("SRX") && !plain.contains("STATE"), "{plain}");
        q.exch_sent = "579 MA".into();
        q.exch_rcvd = "579 CT".into();
        let r = jtdx_record(&q, &station, "20261024");
        assert!(r.contains("<STX_STRING:6>579 MA <STATE:2>CT"), "{r}");
        let f = jtdx_file_record(&q, &station, "20261024");
        assert!(f.contains("<stx_string:6>579 MA <state:2>CT"), "{f}");
    }

    use super::{jtdx_file_record, jtdx_file_record_with, jtdx_record, utc_date, utc_datetime, Station};

    #[test]
    fn name_and_qth_from_the_lookup_go_in_the_record() {
        let mut q = sample("FT8");
        q.name = "Mario Rossi".into();
        q.qth = "Padova".into();
        let udp = jtdx_record(&q, &station(), "20000101");
        assert!(udp.contains("<NAME:11>Mario Rossi <QTH:6>Padova"), "{udp}");
        let file = jtdx_file_record_with(&q, &station(), "20000101", false);
        assert!(file.contains("<qth:6>Padova"), "{file}");
    }

    fn sample(mode: &str) -> QsoRecord {
        QsoRecord {
            call: "K1ABC".into(),
            grid: "FN42".into(),
            band: "20m".into(),
            mode: mode.into(),
            freq_hz: 14_075_084,
            rst_sent: "-16".into(),
            rst_rcvd: "-09".into(),
            time_ms: 0,
            // 2026-10-24 16:46:45 e 16:47:29 UTC
            time_on_unix_ms: 1_792_860_405_000,
            time_off_unix_ms: 1_792_860_449_000,
            ..Default::default()
        }
    }

    fn station() -> Station {
        Station { call: "IU3ABC".into(), grid: "IO91wm".into(), tx_power: String::new() }
    }

    #[test]
    fn the_udp_record_is_the_one_jtdx_sends_to_its_second_server() {
        assert_eq!(
            jtdx_record(&sample("FT8"), &station(), "20000101"),
            "<BAND:3>20m <STATION_CALLSIGN:6>IU3ABC <MY_GRIDSQUARE:6>IO91wm <CALL:5>K1ABC <FREQ:9>14.075084 <MODE:3>FT8 \
             <QSO_DATE:8>20261024 <TIME_ON:6>164645 <QSO_DATE_OFF:8>20261024 <TIME_OFF:6>164729 \
             <RST_SENT:3>-16 <RST_RCVD:3>-09 <GRIDSQUARE:4>FN42 <EOR>"
        );
    }

    #[test]
    fn ft4_is_mfsk_with_the_ft4_submode_and_power_comes_after_the_reports() {
        let st = Station { tx_power: "50".into(), ..station() };
        let r = jtdx_record(&sample("FT4"), &st, "20000101");
        assert!(r.contains(" <MODE:4>MFSK <SUBMODE:3>FT4 <QSO_DATE:8>"), "{r}");
        assert!(r.contains("<RST_RCVD:3>-09 <TX_PWR:2>50 <GRIDSQUARE:4>FN42 <EOR>"), "{r}");
        assert!(!r.ends_with(' ') && !r.contains('\n'));
    }

    #[test]
    fn without_a_dx_grid_or_a_long_own_grid_the_fields_follow_jtdx() {
        let mut q = sample("FT8");
        q.grid.clear();
        q.rst_rcvd.clear();
        let st = Station { grid: "IO91wm12ab".into(), ..station() };
        let r = jtdx_record(&q, &st, "20000101");
        assert!(r.contains("<MY_GRIDSQUARE:8>IO91wm12 <CALL:5>"), "{r}");
        assert!(r.contains("<RST_RCVD:0> <EOR>"), "senza rapporto il campo c'e' lo stesso, vuoto: {r}");
        assert!(!r.contains("GRIDSQUARE:4"));
        let short = Station { grid: "IO9".into(), ..station() };
        assert!(!jtdx_record(&q, &short, "20000101").contains("MY_GRIDSQUARE"));
    }

    #[test]
    fn the_file_line_has_the_wsjtx_log_layout() {
        assert_eq!(
            jtdx_file_record(&sample("FT8"), &station(), "20000101"),
            "<call:5>K1ABC <gridsquare:4>FN42 <mode:3>FT8 <rst_sent:3>-16 <rst_rcvd:3>-09 <qso_date:8>20261024 <time_on:6>164645 \
             <qso_date_off:8>20261024 <time_off:6>164729 <band:3>20m <freq:9>14.075084 <station_callsign:6>IU3ABC \
             <my_gridsquare:6>IO91wm <eor>\r\n"
        );
        let mut q = sample("FT4");
        q.grid.clear();
        let r = jtdx_file_record(&q, &station(), "20000101");
        assert!(r.starts_with("<call:5>K1ABC <gridsquare:0> <mode:4>MFSK <submode:3>FT4 <rst_sent:3>"), "{r}");
    }

    #[test]
    fn a_qso_that_crosses_midnight_has_two_dates() {
        let mut q = sample("FT8");
        q.time_on_unix_ms = 1_792_886_390_000;
        q.time_off_unix_ms = 1_792_886_404_000;
        let r = jtdx_record(&q, &station(), "20000101");
        assert!(r.contains("<QSO_DATE:8>20261024 <TIME_ON:6>235950 <QSO_DATE_OFF:8>20261025 <TIME_OFF:6>000004"), "{r}");
    }

    #[test]
    fn without_full_times_the_fallback_date_and_the_time_of_day_are_used() {
        let mut q = sample("FT8");
        q.time_on_unix_ms = 0;
        q.time_off_unix_ms = 0;
        q.time_ms = 45_015_000;
        let r = jtdx_record(&q, &station(), "20261026");
        assert!(r.contains("<QSO_DATE:8>20261026 <TIME_ON:6>123015 <QSO_DATE_OFF:8>20261026 <TIME_OFF:6>123015"), "{r}");
        assert_eq!(utc_datetime(1_792_860_405_000), ("20261024".to_string(), "164645".to_string()));
    }

    #[test]
    fn flat_psk_writes_the_psk_mode_in_the_mode_field_for_programs_that_ignore_submode() {
        use super::flatten_psk_submodes;
        let rec = " <call:5>F1PWS <mode:3>PSK <submode:5>PSK63 <rst_sent:3>599 <eor>\n <call:4>DL1X <mode:3>FT8 <eor>\n <call:4>G0AB <mode:3>PSK <submode:5>PSK31 <eor>\n";
        let out = flatten_psk_submodes(rec);
        assert_eq!(out, " <call:5>F1PWS <mode:5>PSK63 <rst_sent:3>599 <eor>\n <call:4>DL1X <mode:3>FT8 <eor>\n <call:4>G0AB <mode:5>PSK31 <eor>\n");
        assert_eq!(flatten_psk_submodes(" <MODE:3>PSK <SUBMODE:6>QPSK31 <EOR>"), " <MODE:6>QPSK31 <EOR>", "maiuscole");
        assert_eq!(flatten_psk_submodes(" <mode:4>MFSK <submode:3>FT4 <eor>"), " <mode:4>MFSK <submode:3>FT4 <eor>", "gli altri modi non cambiano");
        assert_eq!(flatten_psk_submodes(" <mode:3>PSK <eor>"), " <mode:3>PSK <eor>", "PSK senza sottomodo resta com'e'");
        assert_eq!(flatten_psk_submodes(""), "");
    }

    #[test]
    fn the_comment_follows_the_jtdx_log_dialog() {
        use super::{log_comment, log_mode};
        assert_eq!(log_comment("FT8", "-10", "-12", "1234 km", false, false), "");
        assert_eq!(log_comment("FT8", "-10", "-12", "1234 km", true, false), "FT8  Sent: -10  Rcvd: -12");
        assert_eq!(log_comment("FT8", "-10", "", "1234 km", true, false), "FT8  Sent: -10", "il rapporto vuoto si salta");
        assert_eq!(log_comment("FT4", "", "", "1234 km", true, false), "FT4");
        assert_eq!(log_comment("FT8", "-10", "-12", "1234 km", false, true), "Distance: 1234 km");
        assert_eq!(log_comment("FT8", "-10", "-12", "1234 km", true, true), "FT8  Sent: -10  Rcvd: -12  Distance: 1234 km");
        assert_eq!(log_comment("FT8", "-10", "-12", "", false, true), "Distance: ", "senza locatore l'etichetta e' vuota, come in JTDX");
        assert_eq!(log_mode("JT9", true), "RTTY");
        assert_eq!(log_mode("JT9H", true), "RTTY");
        assert_eq!((log_mode("FT8", true).as_str(), log_mode("FT4", true).as_str(), log_mode("JT9", false).as_str()), ("FT8", "FT4", "JT9"));
    }

    #[test]
    fn name_comment_power_and_eqsl_go_in_the_record_like_jtdx() {
        use super::{jtdx_file_record_with, jtdx_record_with};
        let q = QsoRecord { name: "Mario".into(), comment: "FT8  Sent: -16  Rcvd: -09".into(), tx_power: "20".into(), ..sample("FT8") };
        let udp = jtdx_record_with(&q, &station(), "20000101", Some("20261025"));
        assert!(
            udp.ends_with("<RST_RCVD:3>-09 <TX_PWR:2>20 <GRIDSQUARE:4>FN42 <NAME:5>Mario <COMMENT:25>FT8  Sent: -16  Rcvd: -09 <EQSL_QSL_SENT:1>Y <EQSL_QSLSDATE:8>20261025 <EOR>"),
            "{udp}"
        );
        let file = jtdx_file_record_with(&q, &station(), "20000101", true);
        assert!(file.ends_with("<tx_pwr:2>20 <comment:25>FT8  Sent: -16  Rcvd: -09 <name:5>Mario <eqsl_qsl_sent:1>Y <eor>\r\n"), "{file}");
        // senza nome, commento e eQSL il record e' quello di sempre
        assert!(!jtdx_record(&sample("FT8"), &station(), "20000101").contains("NAME"));
    }

    #[test]
    fn utc_date_known_values() {
        assert_eq!(utc_date(0), "19700101");
        assert_eq!(utc_date(951_782_400), "20000229");
        assert_eq!(utc_date(1_793_000_000), "20261026");
    }

    /// Olivia e Contestia come ADIF 3.1.4: `OLIVIA` col sottomodo solo se e' uno dei sette definiti, `CONTESTI` senza sottomodi.
    #[test]
    fn olivia_and_contestia_use_the_adif_mode_names() {
        use super::adif_mode_fields;
        assert_eq!(adif_mode_fields("OLIVIA"), ("OLIVIA".to_string(), None));
        assert_eq!(adif_mode_fields("OLIVIA 8/250"), ("OLIVIA".to_string(), Some("OLIVIA 8/250".to_string())));
        assert_eq!(adif_mode_fields("olivia 32/1000"), ("OLIVIA".to_string(), Some("OLIVIA 32/1000".to_string())));
        // toni e banda che ADIF non ha come sottomodo: solo il modo padre, mai un sottomodo non valido
        assert_eq!(adif_mode_fields("OLIVIA 8/1000"), ("OLIVIA".to_string(), None));
        assert_eq!(adif_mode_fields("CONTESTIA"), ("CONTESTI".to_string(), None));
        assert_eq!(adif_mode_fields("CONTESTIA 16/500"), ("CONTESTI".to_string(), None));
        // gli altri modi come prima
        assert_eq!(adif_mode_fields("PSK31"), ("PSK".to_string(), Some("PSK31".to_string())));
        assert_eq!(adif_mode_fields("FT8"), ("FT8".to_string(), None));
        let r = jtdx_record(&sample("CONTESTIA"), &station(), "20000101");
        assert!(r.contains("<MODE:8>CONTESTI "), "{r}");
        assert!(!r.contains("SUBMODE"), "{r}");
        let r = jtdx_record(&sample("OLIVIA 8/250"), &station(), "20000101");
        assert!(r.contains("<MODE:6>OLIVIA <SUBMODE:12>OLIVIA 8/250 "), "{r}");
    }
}
