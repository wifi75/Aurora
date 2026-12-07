//! HRDLOG.NET: invio, modifica e cancellazione dei QSO, stato «in onda» e invio via UDP per i programmi di contest.
//!
//! Riassunto dei fatti pratici della specifica dell'autore del sito (revisione 6, marzo 2013); dettagli in `docs/integrazioni-log.md`:
//! - **QSO** (`NewEntry.aspx`, solo POST, modulo): `Callsign` (proprietario del log), `Code` (codice di caricamento del profilo), `App`
//!   (il programma, consigliato) e `ADIFData` (un record). Risposta XML: `<insert>N</insert>` con N>0 inserito (con `<id>`), `<insert>0</insert>`
//!   doppione (stesso proprietario, nominativo, data e ora di inizio), `<error>Unknown user</error>` nominativo o codice sbagliati.
//! - **Modifica**: stesso indirizzo con `Cmd=UPDATE`, `ADIFKey` (almeno `CALL`, `QSO_DATE`, `TIME_ON` del QSO **prima** della modifica) e
//!   `ADIFData` con i dati nuovi. Risposta `<update>N</update>`, `<error>Unable to find QSO</error>` se la chiave non trova niente.
//! - **Cancellazione**: `Cmd=DELETE` con `ADIFKey`. Risposta `<delete>N</delete>` o lo stesso «Unable to find QSO».
//! - **In onda** (`OnAir.aspx`, POST): `Frequency` (Hz), `Mode`, `Radio`; facoltativi `Station` (se diverso da `Callsign`), `Azimuth`, `Lat`,
//!   `Long` e `Status` (un messaggio che compare nella chat pubblica del sito). Risposta `<insert>OK</insert>`.
//! - **UDP** (porta 4739 dello stesso server, per i programmi di contest): un pacchetto XML `<QSO>` con i campi del QSO e le credenziali in
//!   chiaro; nessuna risposta, i QSO si importano ogni 5 minuti.
//! - Data e ora sempre UTC; se il server non risponde si riprova qualche volta.
//!
//! «Prova» non manda niente: controlla solo che nominativo e codice ci siano (nessun invio di prova verso il server vero).

use std::{fmt::Write as _, net::UdpSocket, time::Duration};

use logbook::LogEntry;

use crate::upload::{Outcome, agent, network, short};

pub const URL: &str = "https://robot.hrdlog.net/NewEntry.aspx";
/// Lo stato «in onda».
pub const ONAIR_URL: &str = "https://robot.hrdlog.net/OnAir.aspx";
/// Dove vanno i pacchetti UDP dei programmi di contest.
pub const UDP_TARGET: &str = "robot.hrdlog.net:4739";

/// Attesa massima di una risposta: il server di HRDLOG.NET risponde in 0,5 s come in 30 s, con 20 s molti invii scadevano e restavano in coda.
pub const TIMEOUT: Duration = Duration::from_secs(45);

/// Il comando di una richiesta a `NewEntry.aspx`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Insert,
    Update,
    Delete,
}

fn tag(body: &str, name: &str) -> Option<String> {
    let lower = body.to_ascii_lowercase();
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = lower.find(&open)? + open.len();
    let end = lower[start..].find(&close)? + start;
    Some(body[start..end].trim().to_string())
}

/// Come e' andato un invio.
pub fn read_reply(status: u16, body: &str) -> Outcome {
    read_reply_coded(status, body).0
}

/// Gli esiti comuni a tutte le richieste: stato HTTP, `<error>` di credenziali o generico. `None` = la risposta va letta dal chiamante.
fn common_reply(status: u16, body: &str) -> Option<(Outcome, &'static str, String)> {
    if matches!(status, 408 | 429 | 500..=599) {
        return Some((Outcome::Retry(format!("HRDLOG.NET ha risposto {status}")), "hrdlog_retry_http", status.to_string()));
    }
    if status != 200 {
        return Some((Outcome::Rejected(format!("risposta {status}")), "hrdlog_rejected_status", status.to_string()));
    }
    let error = tag(body, "error")?;
    let reason = short(&error, 120);
    let lower = reason.to_lowercase();
    Some(if lower.contains("unable to find") {
        // lo dice la modifica o la cancellazione di un QSO che il log non ha: lo legge il chiamante
        (Outcome::Rejected(reason.clone()), "hrdlog_not_found", reason)
    } else if lower.contains("duplicat") || lower.contains("already") {
        (Outcome::Duplicate(reason.clone()), "hrdlog_duplicate", reason)
    } else if lower.contains("unknown user") || lower.contains("code") || lower.contains("token") || lower.contains("callsign") || lower.contains("auth") || lower.contains("user") {
        (Outcome::Blocked(format!("HRDLOG.NET ha rifiutato nominativo o codice ({reason})")), "hrdlog_denied", reason)
    } else {
        (Outcome::Rejected(reason.clone()), "hrdlog_rejected", reason)
    })
}

/// Una risposta che non si capisce: si riprova (l'inizio della risposta aiuta a capire: pagina d'errore, manutenzione...).
fn unreadable(body: &str) -> (Outcome, &'static str, String) {
    let start = short(body, 80);
    (Outcome::Retry(format!("risposta di HRDLOG.NET non leggibile ({start})")), "hrdlog_unreadable", start)
}

/// Come [`read_reply`], con il codice stabile dell'esito e il valore `detail` per tradurlo nell'interfaccia:
/// - `hrdlog_sent`: QSO inserito (`detail` = quanti);
/// - `hrdlog_duplicate`: gia' presente (`detail` = testo di HRDLOG.NET, vuoto per `<insert>0</insert>`);
/// - `hrdlog_denied`: nominativo o codice di caricamento rifiutati («Unknown user»; `detail` = il testo); l'invio si ferma;
/// - `hrdlog_rejected`: QSO rifiutato con un errore di HRDLOG.NET (`detail` = il testo);
/// - `hrdlog_retry_http`: 408, 429 o 5xx (si riprova); `hrdlog_rejected_status`: ogni altro numero;
/// - `hrdlog_unreadable`: risposta che non si capisce (si riprova; `detail` = l'inizio della risposta).
pub fn read_reply_coded(status: u16, body: &str) -> (Outcome, &'static str, String) {
    read_command_reply(Command::Insert, status, body)
}

/// La risposta di un comando di `NewEntry.aspx`. Oltre ai codici di [`read_reply_coded`]:
/// - modifica: `<update>N</update>` con N>0 = `hrdlog_updated`; N=0 o «Unable to find QSO» = `hrdlog_not_found` (rifiutato, non si riprova);
/// - cancellazione: `<delete>N</delete>` con N>0 = `hrdlog_deleted`; N=0 o «Unable to find QSO» = `hrdlog_delete_missing` (il QSO non c'e'
///   piu': vale come fatto, non si riprova).
pub fn read_command_reply(command: Command, status: u16, body: &str) -> (Outcome, &'static str, String) {
    if let Some(found) = common_reply(status, body) {
        return match (command, found.1) {
            (Command::Delete, "hrdlog_not_found") => (Outcome::Duplicate("QSO gia' assente da HRDLOG.NET".into()), "hrdlog_delete_missing", found.2),
            (Command::Insert, "hrdlog_not_found") => (Outcome::Rejected(found.2.clone()), "hrdlog_rejected", found.2),
            _ => found,
        };
    }
    let count = |name: &str| tag(body, name).and_then(|n| n.parse::<u32>().ok());
    match command {
        Command::Insert => match count("insert") {
            Some(0) => (Outcome::Duplicate("HRDLOG.NET non ha inserito il QSO (gia' presente)".into()), "hrdlog_duplicate", String::new()),
            Some(n) => (Outcome::Sent(format!("{n} QSO")), "hrdlog_sent", String::new()),
            None => unreadable(body),
        },
        Command::Update => match count("update") {
            Some(0) => (Outcome::Rejected("HRDLOG.NET non ha trovato il QSO da modificare".into()), "hrdlog_not_found", String::new()),
            Some(_) => (Outcome::Sent("QSO modificato".into()), "hrdlog_updated", String::new()),
            None => unreadable(body),
        },
        Command::Delete => match count("delete") {
            Some(0) => (Outcome::Duplicate("QSO gia' assente da HRDLOG.NET".into()), "hrdlog_delete_missing", String::new()),
            Some(_) => (Outcome::Sent("QSO cancellato".into()), "hrdlog_deleted", String::new()),
            None => unreadable(body),
        },
    }
}

/// La risposta dello stato «in onda»: `<insert>OK</insert>` = `hrdlog_onair_ok`; gli errori come per i QSO.
pub fn read_onair_reply(status: u16, body: &str) -> (Outcome, &'static str, String) {
    if let Some(found) = common_reply(status, body) {
        return found;
    }
    match tag(body, "insert") {
        Some(v) if v.eq_ignore_ascii_case("ok") => (Outcome::Sent("in onda".into()), "hrdlog_onair_ok", String::new()),
        _ => unreadable(body),
    }
}

fn post(url: &str, form: &[(&str, &str)], timeout: Duration, user_agent: &str) -> Result<(u16, String), (Outcome, &'static str, String)> {
    match agent(timeout, user_agent).post(url).send_form(form.iter().copied()) {
        Ok(mut response) => {
            let status = response.status().as_u16();
            let text = response.body_mut().read_to_string().unwrap_or_default();
            Ok((status, text))
        }
        Err(e) => {
            let outcome = network(&e);
            let cause = match &outcome {
                Outcome::Retry(m) => m.clone(),
                _ => String::new(),
            };
            Err((outcome, "hrdlog_retry_network", cause))
        }
    }
}

/// Invia un QSO (bloccante).
pub fn upload(url: &str, call: &str, code: &str, record: &str, timeout: Duration, user_agent: &str) -> Outcome {
    upload_coded(url, call, code, record, timeout, user_agent).0
}

/// Come [`upload`], con codice e `detail` dell'esito (vedi [`read_reply_coded`]); un errore di rete e' `hrdlog_retry_network` con la causa.
pub fn upload_coded(url: &str, call: &str, code: &str, record: &str, timeout: Duration, user_agent: &str) -> (Outcome, &'static str, String) {
    match post(url, &[("Callsign", call), ("Code", code), ("App", user_agent), ("ADIFData", record)], timeout, user_agent) {
        Ok((status, text)) => read_reply_coded(status, &text),
        Err(failed) => failed,
    }
}

/// Modifica (`record` = dati nuovi) o cancella un QSO gia' su HRDLOG.NET; `key` = record ADIF con nominativo, data e ora del QSO prima della
/// modifica. Bloccante.
pub fn command_coded(url: &str, command: Command, call: &str, code: &str, key: &str, record: &str, timeout: Duration, user_agent: &str) -> (Outcome, &'static str, String) {
    let mut form = vec![("Callsign", call), ("Code", code), ("App", user_agent)];
    match command {
        Command::Insert => form.push(("ADIFData", record)),
        Command::Update => form.extend([("Cmd", "UPDATE"), ("ADIFKey", key), ("ADIFData", record)]),
        Command::Delete => form.extend([("Cmd", "DELETE"), ("ADIFKey", key)]),
    }
    match post(url, &form, timeout, user_agent) {
        Ok((status, text)) => read_command_reply(command, status, &text),
        Err(failed) => failed,
    }
}

/// Lo stato «in onda» da mandare: frequenza e modo (vuoti se l'utente non li vuole pubblici), radio, posizione e messaggio solo se scritti.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnAir {
    /// Hz; 0 = non mandata.
    pub frequency_hz: u64,
    pub mode: String,
    pub radio: String,
    /// Latitudine e longitudine come le ha scritte l'utente (gradi decimali); vuote = non mandate.
    pub lat: String,
    pub lon: String,
    /// Il messaggio per la chat pubblica del sito; vuoto = non mandato.
    pub status: String,
}

impl OnAir {
    /// I campi del modulo (senza credenziali).
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let mut out = vec![
            ("Frequency", if self.frequency_hz > 0 { self.frequency_hz.to_string() } else { String::new() }),
            ("Mode", self.mode.clone()),
            ("Radio", self.radio.clone()),
        ];
        if !self.lat.is_empty() && !self.lon.is_empty() {
            out.push(("Lat", self.lat.clone()));
            out.push(("Long", self.lon.clone()));
        }
        if !self.status.is_empty() {
            out.push(("Status", self.status.clone()));
        }
        out
    }
}

/// Manda lo stato «in onda» (bloccante); vedi [`read_onair_reply`].
pub fn onair_coded(url: &str, call: &str, code: &str, state: &OnAir, timeout: Duration, user_agent: &str) -> (Outcome, &'static str, String) {
    let fields = state.fields();
    let mut form: Vec<(&str, &str)> = vec![("Callsign", call), ("Code", code), ("App", user_agent)];
    form.extend(fields.iter().map(|(k, v)| (*k, v.as_str())));
    match post(url, &form, timeout, user_agent) {
        Ok((status, text)) => read_onair_reply(status, &text),
        Err(failed) => failed,
    }
}

/// Un campo di un record ADIF (nome senza distinzione di maiuscole), se c'e'.
pub fn adif_field(record: &str, name: &str) -> Option<String> {
    let lower = record.to_ascii_lowercase();
    let open = format!("<{}:", name.to_ascii_lowercase());
    let mut from = 0;
    while let Some(pos) = lower[from..].find(&open) {
        let at = from + pos + open.len();
        let close = lower[at..].find('>')? + at;
        let spec = &lower[at..close];
        let len: usize = spec.split(':').next()?.trim().parse().ok()?;
        let start = close + 1;
        if let Some(value) = record.get(start..start + len) {
            return Some(value.to_string());
        }
        from = close;
    }
    None
}

fn field(out: &mut String, name: &str, value: &str) {
    if !value.is_empty() {
        let _ = write!(out, "<{name}:{}>{value} ", value.len());
    }
}

/// La chiave di un QSO per la modifica e la cancellazione: nominativo, data e ora di inizio (come li ha il record ADIF mandato all'inserimento).
pub fn key_of(call: &str, date: &str, time: &str) -> String {
    let mut out = String::new();
    field(&mut out, "CALL", &call.trim().to_uppercase());
    field(&mut out, "QSO_DATE", date.trim());
    field(&mut out, "TIME_ON", time.trim());
    out.push_str("<EOR>");
    out
}

/// La chiave di un QSO del log.
pub fn entry_key(e: &LogEntry) -> String {
    key_of(&e.call, &e.date, &e.time)
}

/// La chiave di un record ADIF (per riconoscere in coda lo stesso QSO); `None` se manca uno dei tre campi.
pub fn record_key(record: &str) -> Option<String> {
    let (call, date, time) = (adif_field(record, "CALL")?, adif_field(record, "QSO_DATE")?, adif_field(record, "TIME_ON")?);
    (!call.trim().is_empty() && !date.trim().is_empty() && !time.trim().is_empty()).then(|| key_of(&call, &date, &time))
}

/// Il record ADIF di un QSO del log per la modifica (i campi che HRDLOG.NET legge, con il proprio nominativo come `STATION_CALLSIGN`).
pub fn entry_record(e: &LogEntry, station_call: &str) -> String {
    let mut out = String::new();
    field(&mut out, "QSO_DATE", &e.date);
    field(&mut out, "TIME_ON", &e.time);
    field(&mut out, "CALL", &e.call);
    field(&mut out, "BAND", &e.band);
    if e.freq_hz > 0 {
        field(&mut out, "FREQ", &format!("{}.{:06}", e.freq_hz / 1_000_000, e.freq_hz % 1_000_000));
    }
    match logbook::adif::adif_parent_mode(&e.mode) {
        Some(parent) => {
            field(&mut out, "MODE", parent);
            field(&mut out, "SUBMODE", &e.mode);
        }
        None => field(&mut out, "MODE", &e.mode),
    }
    field(&mut out, "RST_SENT", &e.rst_sent);
    field(&mut out, "RST_RCVD", &e.rst_rcvd);
    field(&mut out, "STATION_CALLSIGN", station_call);
    field(&mut out, "GRIDSQUARE", &e.grid);
    field(&mut out, "NAME", &e.name);
    field(&mut out, "QTH", &e.qth);
    field(&mut out, "STATE", &e.state);
    field(&mut out, "COMMENT", &e.comment);
    out.push_str("<EOR>");
    out
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Il prefisso del nominativo per `CtryPfx` (lettere e cifre fino all'ultima cifra della parte principale, `HB9DRV` -> `HB9`, `EA8/IU3ABC` -> `EA8`).
pub fn call_prefix(call: &str) -> String {
    let call = call.trim().to_uppercase();
    // con una barra vale la parte piu' corta che non sia un suffisso noto (P, M, QRP, MM, AM, numero)
    let parts: Vec<&str> = call.split('/').filter(|p| !p.is_empty()).collect();
    let main = match parts.as_slice() {
        [a, b, ..] if a.len() <= b.len() && !matches!(*a, "P" | "M" | "QRP" | "MM" | "AM") => a,
        [a, ..] => a,
        [] => "",
    };
    match main.rfind(|c: char| c.is_ascii_digit()) {
        Some(i) => main[..=i].to_string(),
        None => main.to_string(),
    }
}

/// Il pacchetto XML di un QSO per l'invio UDP dei programmi di contest. Formato scelto come nell'esempio della specifica: banda senza «m»
/// (`40`), frequenza in kHz intera (`7073`), ora `HHMM`; il resto come l'ADIF (data `AAAAMMGG`, rapporto inviato). Le credenziali viaggiano in
/// chiaro (lo dice la pagina delle impostazioni).
pub fn udp_packet(record: &str, owner: &str, code: &str, app: &str) -> Option<String> {
    let get = |name: &str| adif_field(record, name).map(|v| v.trim().to_string()).unwrap_or_default();
    let call = get("CALL");
    let date = get("QSO_DATE");
    let time = get("TIME_ON");
    if call.is_empty() || date.len() != 8 || time.len() < 4 {
        return None;
    }
    let band = get("BAND").to_ascii_lowercase();
    let band = band.trim_end_matches('m').to_string();
    let freq_khz = get("FREQ").parse::<f64>().ok().filter(|f| *f > 0.0).map(|mhz| format!("{:.0}", mhz * 1000.0)).unwrap_or_default();
    let mode = {
        let sub = get("SUBMODE");
        if sub.is_empty() { get("MODE") } else { sub }
    };
    let station = {
        let s = get("STATION_CALLSIGN");
        if s.is_empty() { owner.to_string() } else { s }
    };
    let mut out = String::from("<?xml version=\"1.0\"?><QSO>");
    for (name, value) in [
        ("Call", call.as_str()),
        ("Date", date.as_str()),
        ("Time", &time[..4]),
        ("Band", band.as_str()),
        ("Freq", freq_khz.as_str()),
        ("Mode", mode.as_str()),
        ("Rst", get("RST_SENT").as_str()),
        ("CtryPfx", call_prefix(&call).as_str()),
        ("Station_callsign", station.as_str()),
        ("APP_LOGNET_USER", owner),
        ("APP_LOGNET_CODE", code),
        ("APP_LOGNET_PRG", app),
    ] {
        let _ = write!(out, "<{name}>{}</{name}>", xml_escape(value));
    }
    out.push_str("</QSO>");
    Some(out)
}

/// Manda un pacchetto UDP (bloccante; nessuna risposta da aspettare).
pub fn send_udp(target: &str, packet: &str) -> Result<(), String> {
    let socket = UdpSocket::bind(("0.0.0.0", 0)).map_err(|e| format!("UDP non disponibile: {e}"))?;
    socket.send_to(packet.as_bytes(), target).map(|_| ()).map_err(|e| format!("pacchetto UDP non partito: {e}"))
}

/// La prova: non si manda niente al server, si controlla che i dati ci siano.
pub fn check(call: &str, has_code: bool) -> Result<String, String> {
    if call.is_empty() {
        return Err("manca il nominativo del log".into());
    }
    if !has_code {
        return Err("manca il codice di caricamento".into());
    }
    Ok(format!("dati presenti per {call} (la prova non manda niente a HRDLOG.NET: il codice si verifica al primo invio)"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::{BufRead, BufReader, Read, Write}, net::TcpListener};

    /// Un server finto che risponde `reply` a una richiesta e restituisce il corpo ricevuto.
    fn fake_server(reply: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/x.aspx", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut len = 0;
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
                if h == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; len];
            reader.read_exact(&mut body).unwrap();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).unwrap();
            String::from_utf8(body).unwrap()
        });
        (url, server)
    }

    const NS: &str = "<?xml version=\"1.0\" ?><HrdLog xmlns=\"http://xml.hrdlog.com\"><NewEntry>";

    #[test]
    fn waits_longer_than_the_generic_upload() {
        assert!(TIMEOUT > crate::upload::HTTP_TIMEOUT);
        assert_eq!(crate::Endpoints::default().hrdlog_timeout, TIMEOUT);
    }

    #[test]
    fn replies_are_read() {
        assert_eq!(read_reply(200, "<?xml version=\"1.0\"?><HRDLOG><insert>1</insert></HRDLOG>"), Outcome::Sent("1 QSO".into()));
        assert!(matches!(read_reply(200, "<insert>0</insert>"), Outcome::Duplicate(_)));
        assert!(matches!(read_reply(200, "<error>Invalid upload code</error>"), Outcome::Blocked(_)));
        assert!(matches!(read_reply(200, "<error>Duplicate QSO</error>"), Outcome::Duplicate(_)));
        assert!(matches!(read_reply(200, "<error>bad adif</error>"), Outcome::Rejected(_)));
        assert!(matches!(read_reply(503, ""), Outcome::Retry(_)));
        assert!(matches!(read_reply(200, "<html>"), Outcome::Retry(_)));
        assert_eq!(read_reply_coded(200, "<error>Invalid upload code</error>").1, "hrdlog_denied");
        assert_eq!(read_reply_coded(200, "<insert>1</insert>").1, "hrdlog_sent");
        assert_eq!(read_reply_coded(503, "").1, "hrdlog_retry_http");
        let (_, code, detail) = read_reply_coded(200, "<html><body>Service Unavailable</body></html>");
        assert_eq!((code, detail.as_str()), ("hrdlog_unreadable", "Service Unavailable"));
        assert!(check("IU3ABC", true).is_ok());
        assert!(check("IU3ABC", false).is_err());
    }

    #[test]
    fn the_replies_of_the_specification_are_read() {
        // inserito: N>0 con l'id (anche 2, come nell'esempio della specifica)
        let ok = format!("{NS}<insert>2</insert>\n<id>123456</id></NewEntry></HrdLog>");
        assert_eq!(read_reply_coded(200, &ok).1, "hrdlog_sent");
        let dupe = format!("{NS}<insert>0</insert></NewEntry></HrdLog>");
        assert_eq!(read_reply_coded(200, &dupe).1, "hrdlog_duplicate");
        let unknown = format!("{NS}<error>Unknown user</error></NewEntry></HrdLog>");
        let (outcome, code, detail) = read_reply_coded(200, &unknown);
        assert!(matches!(outcome, Outcome::Blocked(_)));
        assert_eq!((code, detail.as_str()), ("hrdlog_denied", "Unknown user"));
        // modifica
        let up = format!("{NS}<update>1</update>\n<id>123456</id></NewEntry></HrdLog>");
        assert_eq!(read_command_reply(Command::Update, 200, &up).1, "hrdlog_updated");
        let missing = format!("{NS}<error>Unable to find QSO</error></NewEntry></HrdLog>");
        let (outcome, code, _) = read_command_reply(Command::Update, 200, &missing);
        assert!(matches!(outcome, Outcome::Rejected(_)), "modifica di un QSO che non c'e': rifiutata, non si riprova");
        assert_eq!(code, "hrdlog_not_found");
        assert!(matches!(read_command_reply(Command::Update, 200, &unknown).0, Outcome::Blocked(_)));
        // cancellazione: «Unable to find QSO» vale come fatto (non c'e' piu'), niente nuovi tentativi
        let del = format!("{NS}<delete>1</delete></NewEntry></HrdLog>");
        assert_eq!(read_command_reply(Command::Delete, 200, &del).1, "hrdlog_deleted");
        let (outcome, code, _) = read_command_reply(Command::Delete, 200, &missing);
        assert!(matches!(outcome, Outcome::Duplicate(_)));
        assert_eq!(code, "hrdlog_delete_missing");
        assert!(matches!(read_command_reply(Command::Delete, 503, "").0, Outcome::Retry(_)));
        assert!(matches!(read_command_reply(Command::Delete, 200, &unknown).0, Outcome::Blocked(_)));
        // in onda
        let air = "<?xml version=\"1.0\" ?><HrdLog xmlns=\"http://xml.hrdlog.com\"><OnAir><insert>OK</insert></OnAir></HrdLog>";
        assert_eq!(read_onair_reply(200, air).1, "hrdlog_onair_ok");
        assert_eq!(read_onair_reply(200, &unknown).1, "hrdlog_denied");
        assert_eq!(read_onair_reply(200, "<html>").1, "hrdlog_unreadable");
    }

    #[test]
    fn the_form_reaches_a_fake_server() {
        let (url, server) = fake_server("<insert>1</insert>");
        let out = upload(&url, "IU3ABC", "abc123", "<CALL:6>IU3XYZ <EOR>", Duration::from_secs(5), "Aurora/test");
        assert_eq!(out, Outcome::Sent("1 QSO".into()));
        let form = server.join().unwrap();
        assert!(form.contains("Callsign=IU3ABC") && form.contains("Code=abc123") && form.contains("ADIFData="));
        assert!(!form.contains("Cmd="), "l'inserimento non ha comando");
    }

    #[test]
    fn update_and_delete_carry_the_old_key() {
        let key = key_of("iu3xyz", "20261207", "101500");
        assert_eq!(key, "<CALL:6>IU3XYZ <QSO_DATE:8>20261207 <TIME_ON:6>101500 <EOR>");
        let (url, server) = fake_server("<HrdLog><NewEntry><update>1</update><id>9</id></NewEntry></HrdLog>");
        let (out, code, _) = command_coded(&url, Command::Update, "IU3ABC", "abc123", &key, "<CALL:6>IU3XYZ <EOR>", Duration::from_secs(5), "Aurora/test");
        assert_eq!((out, code), (Outcome::Sent("QSO modificato".into()), "hrdlog_updated"));
        let form = server.join().unwrap();
        assert!(form.contains("Cmd=UPDATE") && form.contains("ADIFKey=") && form.contains("ADIFData="), "{form}");
        let (url, server) = fake_server("<HrdLog><NewEntry><delete>1</delete></NewEntry></HrdLog>");
        let (_, code, _) = command_coded(&url, Command::Delete, "IU3ABC", "abc123", &key, "", Duration::from_secs(5), "Aurora/test");
        assert_eq!(code, "hrdlog_deleted");
        let form = server.join().unwrap();
        assert!(form.contains("Cmd=DELETE") && form.contains("ADIFKey=") && !form.contains("ADIFData="), "{form}");
    }

    #[test]
    fn onair_sends_only_what_is_given() {
        let state = OnAir { frequency_hz: 14_074_000, mode: "FT8".into(), radio: String::new(), lat: String::new(), lon: String::new(), status: String::new() };
        let names: Vec<&str> = state.fields().iter().map(|(k, _)| *k).collect();
        assert_eq!(names, vec!["Frequency", "Mode", "Radio"], "niente posizione ne' messaggio se non scritti");
        let full = OnAir { lat: "45.5".into(), lon: "12.25".into(), status: "QRV FT8".into(), ..state.clone() };
        let names: Vec<&str> = full.fields().iter().map(|(k, _)| *k).collect();
        assert_eq!(names, vec!["Frequency", "Mode", "Radio", "Lat", "Long", "Status"]);
        let (url, server) = fake_server("<HrdLog><OnAir><insert>OK</insert></OnAir></HrdLog>");
        let (out, code, _) = onair_coded(&url, "IU3ABC", "abc123", &state, Duration::from_secs(5), "Aurora/test");
        assert_eq!((out, code), (Outcome::Sent("in onda".into()), "hrdlog_onair_ok"));
        let form = server.join().unwrap();
        assert!(form.contains("Frequency=14074000") && form.contains("Mode=FT8") && !form.contains("Lat=") && !form.contains("Status="), "{form}");
    }

    #[test]
    fn the_key_matches_what_the_insert_sent() {
        // il record dell'inserimento e il QSO salvato nel log devono dare la stessa chiave (nominativo, data e ora al secondo)
        let q = aurora_core::QsoRecord {
            call: "IU3XYZ".into(),
            band: "20m".into(),
            mode: "FT8".into(),
            freq_hz: 14_074_000,
            time_on_unix_ms: 1_796_558_117_000,
            time_off_unix_ms: 1_796_558_177_000,
            ..Default::default()
        };
        let station = logbook::adif::Station { call: "IU3ABC".into(), grid: "IO91wm".into(), tx_power: String::new() };
        let record = logbook::adif::jtdx_record(&q, &station, "20261207");
        let book = logbook::Logbook::open_in_memory().unwrap();
        let id = book.add(&q).unwrap();
        let entry = book.entry(id).unwrap().unwrap();
        assert_eq!(record_key(&record), Some(entry_key(&entry)), "{record}");
        let edited = entry_record(&entry, "IU3ABC");
        assert_eq!(record_key(&edited), Some(entry_key(&entry)));
        assert!(edited.contains("<STATION_CALLSIGN:6>IU3ABC") && edited.contains("<FREQ:9>14.074000"), "{edited}");
    }

    #[test]
    fn the_udp_packet_follows_the_example() {
        let record = "<BAND:3>40m <STATION_CALLSIGN:6>IU3ABC <CALL:6>HB9XYZ <FREQ:8>7.073000 <MODE:3>SSB <QSO_DATE:8>20261207 <TIME_ON:6>173512 <RST_SENT:2>59 <EOR>";
        let p = udp_packet(record, "IU3ABC", "a&b<c", "Aurora/1").unwrap();
        assert!(p.starts_with("<?xml version=\"1.0\"?><QSO>") && p.ends_with("</QSO>"), "{p}");
        for part in ["<Call>HB9XYZ</Call>", "<Date>20261207</Date>", "<Time>1735</Time>", "<Band>40</Band>", "<Freq>7073</Freq>", "<Mode>SSB</Mode>", "<Rst>59</Rst>", "<CtryPfx>HB9</CtryPfx>", "<Station_callsign>IU3ABC</Station_callsign>", "<APP_LOGNET_USER>IU3ABC</APP_LOGNET_USER>", "<APP_LOGNET_CODE>a&amp;b&lt;c</APP_LOGNET_CODE>", "<APP_LOGNET_PRG>Aurora/1</APP_LOGNET_PRG>"] {
            assert!(p.contains(part), "{part} in {p}");
        }
        assert!(udp_packet("<BAND:3>40m <EOR>", "IU3ABC", "x", "a").is_none(), "senza nominativo, data e ora niente pacchetto");
        assert_eq!((call_prefix("EA8/IU3ABC"), call_prefix("IU3ABC/P"), call_prefix("hb9drv")), ("EA8".to_string(), "IU3".to_string(), "HB9".to_string()));
    }

    #[test]
    fn the_udp_packet_reaches_a_local_socket() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let target = socket.local_addr().unwrap().to_string();
        send_udp(&target, "<QSO></QSO>").unwrap();
        let mut buf = [0u8; 64];
        let (n, _) = socket.recv_from(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"<QSO></QSO>");
    }
}
