//! Ogni QSO registrato viene salvato nel log di Aurora e inviato ai log esterni configurati, con lo stesso record ADIF che JTDX produce
//! (`LogQSO::accept`: datagramma per il secondo server UDP, riga di `wsjtx_log.adi` per il file).
//!
//! Attenzione ai doppioni: con il motore JTDX e' JTDX a mandare i QSO a Log4OM2 con il suo server UDP secondario; aggiungere qui lo stesso
//! destinatario li registrerebbe due volte. Con il motore proprio JTDX non c'e' e il destinatario e' proprio quello (un solo invio per QSO).

use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, RwLock,
    },
};

use aurora_core::{Bus, Event, QsoRecord};
use logbook::{
    adif::{self, Station},
    Logbook,
};
use tokio::{net::UdpSocket, sync::broadcast::error::RecvError};

pub mod inbound;
pub mod waiting;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Il record ADIF di JTDX in un datagramma UDP, senza intestazione e senza andare a capo (Log4OM2, GridTracker2 in ascolto ADIF).
    UdpAdif(SocketAddr),
    /// Aggiunge una riga al file ADIF nel formato di `wsjtx_log.adi` (intestazione `WSJT-X ADIF Export<eoh>` se il file e' nuovo, CR LF).
    File(PathBuf),
    /// Il messaggio XML `contactinfo` di N1MM Logger+ in un datagramma (di norma porta 12060): HRD Logbook e i programmi che imitano N1MM.
    N1mmXml(SocketAddr),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportStats {
    pub sent: u64,
    pub failed: u64,
    pub last_error: Option<String>,
}

/// Dato un elenco di (nominativo, banda, modo, istante in secondi Unix), dice per ciascuno se il log di destinazione ha gia' il QSO.
pub type AlreadyThere = Arc<dyn Fn(&[(String, String, String, u64)]) -> Vec<bool> + Send + Sync>;

/// Quanti QSO al massimo si recuperano in una volta sola (50 ms l'uno: l'esportatore non resta fermo piu' di una decina di secondi).
const CATCH_UP_MAX: usize = 200;

/// I QSO degli ultimi giorni che Aurora ha e il log di destinazione no: (nominativo, banda, modo, istante in secondi Unix, record ADIF da mandare).
/// `None` = non si e' potuto guardare (il database del log e' ancora occupato): si riprova fra poco; un elenco vuoto vuol dire «niente da mandare».
pub type CatchUp = Arc<dyn Fn() -> Option<Vec<(String, String, String, u64, String)>> + Send + Sync>;

#[derive(Clone)]
pub struct Exporter {
    stats: Arc<Mutex<ExportStats>>,
}

/// La guardia contro i doppioni. In FT8 e FT4 lo stesso nominativo, sulla stessa banda e con lo stesso modo, registrato di nuovo entro
/// `DIGI_DUPE_WINDOW_MS` non e' un altro QSO: un QSO scritto a mano e lo stesso registrato dopo da Aurora possono avere orari lontani
/// anche qualche minuto (#261). Negli altri modi resta la guardia di JTDX (`m_lastloggedcall`/`m_lastloggedtime`): due periodi (30 s).
#[derive(Default)]
struct DupeGuard {
    last: Option<(String, String, u64)>,
}

/// Finestra dei doppioni in FT8/FT4: 10 minuti.
const DIGI_DUPE_WINDOW_MS: u64 = 600_000;

impl DupeGuard {
    /// `stamp_ms`: l'istante del QSO. Vero se va registrato.
    fn accept(&mut self, call: &str, band: &str, mode: &str, stamp_ms: u64) -> bool {
        let window = match mode {
            "FT8" | "FT4" => DIGI_DUPE_WINDOW_MS,
            _ => 30_000,
        };
        let call = call.to_uppercase();
        let band = band.to_uppercase();
        if let Some((last, last_band, at)) = &self.last
            && *last == call
            && (*last_band == band || band.is_empty() || last_band.is_empty())
            && stamp_ms.abs_diff(*at) <= window
        {
            return false;
        }
        self.last = Some((call, band, stamp_ms));
        true
    }
}

#[cfg(test)]
mod dupe_guard_tests {
    use super::*;

    #[test]
    fn ft8_doppione_a_tre_minuti_si_scarta() {
        let mut g = DupeGuard::default();
        assert!(g.accept("EA3CUU", "15m", "FT8", 1_000_000));
        assert!(!g.accept("ea3cuu", "15m", "FT8", 1_000_000 + 180_000));
    }

    #[test]
    fn ft8_altra_banda_o_oltre_dieci_minuti_si_registra() {
        let mut g = DupeGuard::default();
        assert!(g.accept("EA3CUU", "15m", "FT8", 1_000_000));
        assert!(g.accept("EA3CUU", "20m", "FT8", 1_060_000));
        assert!(g.accept("EA3CUU", "20m", "FT8", 1_060_000 + 601_000));
    }

    #[test]
    fn altri_modi_restano_a_trenta_secondi() {
        let mut g = DupeGuard::default();
        assert!(g.accept("EA3CUU", "40m", "CW", 1_000_000));
        assert!(g.accept("EA3CUU", "40m", "CW", 1_000_000 + 60_000));
    }
}

impl Exporter {
    /// Va chiamato dentro un runtime Tokio. `now` = secondi Unix. `station`: nominativo, locatore e potenza che JTDX scrive in ogni record.
    pub fn spawn(bus: &Bus, book: Arc<Logbook>, targets: Vec<Target>, station: Station, now: Arc<dyn Fn() -> u64 + Send + Sync>) -> Exporter {
        Exporter::spawn_shared(bus, book, Arc::new(RwLock::new(targets)), station, now)
    }

    /// Come `spawn`, ma i destinatari stanno in una lista condivisa che si puo' cambiare a programma acceso (le impostazioni di Aurora): ogni QSO
    /// usa la lista com'e' in quel momento.
    pub fn spawn_shared(bus: &Bus, book: Arc<Logbook>, targets: Arc<RwLock<Vec<Target>>>, station: Station, now: Arc<dyn Fn() -> u64 + Send + Sync>) -> Exporter {
        Exporter::spawn_shared_eqsl(bus, book, targets, station, now, Arc::new(AtomicBool::new(false)))
    }

    /// Come `spawn_shared`; con `eqsl` acceso i record portano i campi `EQSL_QSL_SENT`/`EQSL_QSLSDATE` come in JTDX con l'invio a eQSL acceso.
    pub fn spawn_shared_eqsl(
        bus: &Bus,
        book: Arc<Logbook>,
        targets: Arc<RwLock<Vec<Target>>>,
        station: Station,
        now: Arc<dyn Fn() -> u64 + Send + Sync>,
        eqsl: Arc<AtomicBool>,
    ) -> Exporter {
        Exporter::spawn_with_resend(bus, book, targets, station, now, eqsl, Arc::new(RwLock::new(Vec::new())), None, None, None)
    }

    /// Come `spawn_shared_eqsl`, con «Rimanda i QSO persi» (vedi [`waiting`]): per gli indirizzi di `resend` (ADIF su UDP e XML N1MM) un
    /// QSO fatto con il log chiuso resta in coda nel file `queue_file` e parte quando il log si riapre.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_with_resend(
        bus: &Bus,
        book: Arc<Logbook>,
        targets: Arc<RwLock<Vec<Target>>>,
        station: Station,
        now: Arc<dyn Fn() -> u64 + Send + Sync>,
        eqsl: Arc<AtomicBool>,
        resend: Arc<RwLock<Vec<SocketAddr>>>,
        queue_file: Option<PathBuf>,
        already_there: Option<AlreadyThere>,
        catch_up: Option<CatchUp>,
    ) -> Exporter {
        let stats = Arc::new(Mutex::new(ExportStats::default()));
        let shared = Arc::clone(&stats);
        let mut events = bus.subscribe_events();
        tokio::spawn(async move {
            let socket = UdpSocket::bind("0.0.0.0:0").await.ok();
            let mut guard = DupeGuard::default();
            let mut queue = waiting::Queue::load(queue_file);
            let mut reconcile = waiting::Reconcile::default();
            let mut lag = aurora_core::lag::LagWatch::critical("log e invio dei QSO (qso-export)");
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(5));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                let event = tokio::select! {
                    e = events.recv() => e,
                    _ = tick.tick() => {
                        if !queue.is_empty() {
                            let wanted = resend.read().map(|r| r.clone()).unwrap_or_default();
                            let due = queue.due(&wanted, now());
                            // si manda solo quello che al log manca: quelli che ha gia' (per esempio importati a mano) non si rimandano
                            let present = match &already_there {
                                Some(check) if due.iter().any(|w| w.when > 0) => {
                                    let keys: Vec<(String, String, String, u64)> = due.iter().map(|w| (w.call.clone(), w.band.clone(), w.mode.clone(), w.when)).collect();
                                    let check = Arc::clone(check);
                                    tokio::task::spawn_blocking(move || check(&keys)).await.unwrap_or_default()
                                }
                                _ => Vec::new(),
                            };
                            for (i, w) in due.into_iter().enumerate() {
                                // la coda ha appena rimandato a questo log: il confronto di questa volta non serve (niente doppioni)
                                reconcile.mark_done(w.to);
                                if present.get(i).copied().unwrap_or(false) {
                                    tracing::info!("QSO con {} non rimandato a {}: il log ce l'ha gia'", w.call, w.to);
                                    continue;
                                }
                                let target = Target::UdpAdif(w.to);
                                let result = send(&target, socket.as_ref(), &w.record).await;
                                if result.is_ok() {
                                    tracing::info!("QSO con {} rimandato a {} (era in coda)", w.call, w.to);
                                }
                                record_result(&shared, &target, result);
                                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                            }
                        }
                        // log appena riaperto: i QSO che gli mancano (persi quando era chiuso) si cercano una volta sola e si mandano
                        if let Some(catch_up) = &catch_up {
                            let wanted = resend.read().map(|r| r.clone()).unwrap_or_default();
                            let udp: Vec<SocketAddr> = targets.read().map(|t| t.iter().filter_map(|x| if let Target::UdpAdif(to) = x { Some(*to) } else { None }).filter(|to| wanted.contains(to)).collect()).unwrap_or_default();
                            // i QSO mancanti si cercano nel log di UN programma: con piu' destinatari non si sa a quale dei due appartiene il confronto e gli altri
                            // riceverebbero doppioni (la coda dei QSO persi non ha questo limite)
                            for to in if udp.len() == 1 { udp } else { Vec::new() } {
                                if !reconcile.step(to, waiting::listening(to), queue.has_for(to)) {
                                    continue;
                                }
                                let find = Arc::clone(catch_up);
                                let Some(mut missing) = tokio::task::spawn_blocking(move || find()).await.unwrap_or(Some(Vec::new())) else {
                                    // database occupato: non si e' guardato davvero, si riprova (poche volte)
                                    reconcile.retry(to);
                                    continue;
                                };
                                // un tetto come quello della coda: l'esportatore non resta fermo a lungo (i piu' recenti per primi)
                                if missing.len() > CATCH_UP_MAX {
                                    tracing::warn!("{} QSO mancano al log su {to}: se ne mandano gli ultimi {CATCH_UP_MAX}", missing.len());
                                    missing.drain(..missing.len() - CATCH_UP_MAX);
                                }
                                if !missing.is_empty() {
                                    tracing::info!("{} QSO di Aurora mancano al log su {to}: si mandano", missing.len());
                                }
                                for (call, _band, _mode, _when, record) in missing {
                                    let target = Target::UdpAdif(to);
                                    let result = send(&target, socket.as_ref(), &record).await;
                                    if result.is_ok() {
                                        tracing::info!("QSO con {call} mandato a {to} (al log mancava)");
                                    }
                                    record_result(&shared, &target, result);
                                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                                }
                            }
                        }
                        continue;
                    }
                };
                match event {
                    Ok(Event::QsoLogged(q)) => {
                        let stamp = if q.time_off_unix_ms > 0 { q.time_off_unix_ms } else { now() * 1000 };
                        if !guard.accept(&q.call, &q.band, &q.mode, stamp) {
                            tracing::info!("QSO con {} gia' registrato da poco: non si registra due volte", q.call);
                            continue;
                        }
                        if q.band.is_empty() {
                            tracing::warn!("QSO con {}: banda sconosciuta (frequenza della radio non letta), il record ADIF sara' incompleto", q.call);
                        }
                        // fuori dal runtime: il log puo' essere occupato a lungo (importazione, esportazione) e un thread di tokio resterebbe fermo
                        let (writer, logged) = (Arc::clone(&book), q.clone());
                        match tokio::task::spawn_blocking(move || writer.add(&logged).map_err(|e| e.to_string())).await {
                            Ok(Ok(_)) => {}
                            Ok(Err(e)) => tracing::warn!("QSO non salvato nel log di Aurora: {e}"),
                            Err(e) => tracing::warn!("QSO non salvato nel log di Aurora: {e}"),
                        }
                        let date = adif::utc_date(now());
                        let current = targets.read().map(|t| t.clone()).unwrap_or_default();
                        let eqsl_on = eqsl.load(Ordering::Relaxed);
                        let held = resend.read().map(|r| r.clone()).unwrap_or_default();
                        for target in &current {
                            let record = match target {
                                Target::UdpAdif(_) => adif::jtdx_record_with(&q, &station, &date, eqsl_on.then_some(date.as_str())),
                                Target::File(_) => adif::jtdx_file_record_with(&q, &station, &date, eqsl_on),
                                Target::N1mmXml(_) => n1mm_contact_info(&q, &station, now() * 1000),
                            };
                            if let Target::UdpAdif(to) | Target::N1mmXml(to) = target
                                && held.contains(to)
                                && queue.should_hold(*to)
                            {
                                queue.push(waiting::Waiting { to: *to, record, at: now(), call: q.call.clone(), band: q.band.clone(), mode: q.mode.clone(), when: stamp / 1000 });
                                continue;
                            }
                            let result = send(target, socket.as_ref(), &record).await;
                            record_result(&shared, target, result);
                        }
                    }
                    Ok(_) => {}
                    Err(RecvError::Lagged(n)) => lag.lost(n),
                    Err(RecvError::Closed) => break,
                }
            }
        });
        Exporter { stats }
    }

    pub fn stats(&self) -> ExportStats {
        self.stats.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

fn record_result(stats: &Mutex<ExportStats>, target: &Target, result: Result<(), String>) {
    let Ok(mut s) = stats.lock() else { return };
    match result {
        Ok(()) => s.sent += 1,
        Err(e) => {
            tracing::warn!("QSO non inviato a {target:?}: {e}");
            s.failed += 1;
            s.last_error = Some(e);
        }
    }
}

async fn send(target: &Target, socket: Option<&UdpSocket>, record: &str) -> Result<(), String> {
    match target {
        Target::UdpAdif(addr) | Target::N1mmXml(addr) => {
            let socket = socket.ok_or("socket UDP non disponibile")?;
            socket.send_to(record.as_bytes(), addr).await.map(|_| ()).map_err(|e| format!("{addr}: {e}"))
        }
        Target::File(path) => {
            // fuori dal runtime: si legge la coda del file per i doppioni
            let (path, record) = (path.clone(), record.to_string());
            match tokio::task::spawn_blocking(move || append_adif_record(&path, &record)).await {
                Ok(Ok(_)) => Ok(()),
                Ok(Err(e)) => Err(e),
                Err(e) => Err(e.to_string()),
            }
        }
    }
}

/// Quanto della fine del file si guarda per riconoscere un QSO gia' scritto.
const DUPE_TAIL_BYTES: u64 = 256 * 1024;

/// Esito dell'aggiunta di un record a un file ADIF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appended {
    /// Record aggiunto in coda.
    Written,
    /// Lo stesso QSO (nominativo, data, ora, banda, modo) c'era gia': il file non si tocca.
    AlreadyThere,
}

/// I campi di un testo ADIF, nome in minuscolo e valore, record per record (`<eor>` chiude il record; quello che sta prima di `<eoh>` si
/// scarta). Le lunghezze contano i caratteri come le scrivono i programmi di log (byte UTF-8 o caratteri: si accettano entrambi senza panico).
fn adif_records(text: &str) -> Vec<Vec<(String, String)>> {
    let mut records = Vec::new();
    let mut current: Vec<(String, String)> = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find('>') else { break };
        let spec = rest[..close].to_ascii_lowercase();
        rest = &rest[close + 1..];
        let mut parts = spec.split(':');
        let name = parts.next().unwrap_or_default().trim().to_string();
        match name.as_str() {
            "eoh" => current.clear(),
            "eor" => records.push(std::mem::take(&mut current)),
            _ => {
                let len: usize = parts.next().and_then(|l| l.trim().parse().ok()).unwrap_or(0);
                // il valore: `len` caratteri (non oltre il prossimo `<` se il file e' scritto male)
                let value: String = rest.chars().take(len).collect();
                let value = value.split('<').next().unwrap_or_default().to_string();
                rest = &rest[value.len()..];
                current.push((name, value));
            }
        }
    }
    records
}

/// La chiave di un QSO per i doppioni: nominativo, data, ora (HHMM), banda, modo, tutto in maiuscolo.
fn qso_key(fields: &[(String, String)]) -> Option<[String; 5]> {
    let get = |n: &str| fields.iter().find(|(k, _)| k == n).map(|(_, v)| v.trim().to_uppercase()).unwrap_or_default();
    let call = get("call");
    if call.is_empty() {
        return None;
    }
    let time: String = get("time_on").chars().take(4).collect();
    Some([call, get("qso_date"), time, get("band"), get("mode")])
}

/// Aggiunge un record in coda a un file ADIF senza riscrivere il resto: se il file manca (o e' vuoto) lo crea con l'intestazione; se
/// l'ultimo carattere non e' un a capo ne mette uno prima; se lo stesso QSO c'e' gia' nella parte finale del file non scrive niente.
/// Errori (cartella non creabile, file in sola lettura o aperto in modo esclusivo da un altro programma) come testo comprensibile.
pub fn append_adif_record(path: &std::path::Path, record: &str) -> Result<Appended, String> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let shown = path.display();
    if path.is_dir() {
        return Err(format!("{shown}: e' una cartella, non un file ADIF"));
    }
    // la cartella scelta dall'utente puo' mancare: si crea (se non riesce, l'errore resta di questo solo destinatario)
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty() && !d.exists()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: cartella non creata ({e})", dir.display()))?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("{shown}: file non apribile in scrittura ({e}); e' in sola lettura o aperto da un altro programma?"))?;
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut prefix = String::new();
    if size == 0 {
        prefix.push_str(adif::JTDX_FILE_HEADER);
    } else {
        let start = size.saturating_sub(DUPE_TAIL_BYTES);
        let mut tail = Vec::new();
        file.seek(SeekFrom::Start(start)).and_then(|_| file.read_to_end(&mut tail)).map_err(|e| format!("{shown}: file non leggibile ({e})"))?;
        let text = String::from_utf8_lossy(&tail);
        if let Some(new) = adif_records(record).first().and_then(|r| qso_key(r))
            && adif_records(&text).iter().filter_map(|r| qso_key(r)).any(|k| k == new)
        {
            return Ok(Appended::AlreadyThere);
        }
        if !matches!(tail.last(), Some(b'\n' | b'\r')) {
            prefix.push_str("\r\n");
        }
    }
    let text = format!("{prefix}{record}");
    file.write_all(text.as_bytes()).map_err(|e| format!("{shown}: scrittura non riuscita ({e})"))?;
    Ok(Appended::Written)
}

/// «Prova» del file ADIF esterno, senza scrivere nessun QSO: il file si apre in aggiunta (o, se non c'e', la cartella esiste) e, se ha
/// gia' del testo, sembra un file ADIF. `Ok` con una frase da mostrare.
pub fn check_adif_file(path: &std::path::Path) -> Result<String, String> {
    use std::io::Read;
    let shown = path.display();
    if path.is_dir() {
        return Err(format!("{shown}: e' una cartella, non un file ADIF"));
    }
    if !path.exists() {
        let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).ok_or_else(|| format!("{shown}: percorso senza cartella"))?;
        if !dir.is_dir() {
            return Err(format!("{}: la cartella non esiste", dir.display()));
        }
        return Ok(format!("{shown}: il file non c'e' ancora, verra' creato al primo QSO"));
    }
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("{shown}: file non apribile in scrittura ({e}); e' in sola lettura o aperto da un altro programma?"))?;
    let mut head = vec![0u8; 64 * 1024];
    let n = file.read(&mut head).map_err(|e| format!("{shown}: file non leggibile ({e})"))?;
    let text = String::from_utf8_lossy(&head[..n]).to_ascii_lowercase();
    if n > 0 && !text.contains("<eoh>") && !text.contains("<eor>") && !text.contains("<call:") {
        return Err(format!("{shown}: non sembra un file ADIF (niente <eoh> ne' <eor>)"));
    }
    Ok(format!("{shown}: scrivibile, i QSO verranno aggiunti in coda"))
}


/// Il caso XML di un testo (`&`, `<`, `>`, virgolette).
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

/// La banda come la scrive N1MM (MHz del limite inferiore: `14`, `3.5`, `1.8`, `144`...); dalla frequenza se la banda non e' nota.
fn n1mm_band(band: &str, freq_hz: u64) -> String {
    let known = match band.to_ascii_lowercase().as_str() {
        "2200m" => "0.136",
        "630m" => "0.472",
        "160m" => "1.8",
        "80m" => "3.5",
        "60m" => "5",
        "40m" => "7",
        "30m" => "10",
        "20m" => "14",
        "17m" => "18",
        "15m" => "21",
        "12m" => "24",
        "10m" => "28",
        "6m" => "50",
        "4m" => "70",
        "2m" => "144",
        "1.25m" => "222",
        "70cm" => "420",
        "23cm" => "1240",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_string();
    }
    (freq_hz / 1_000_000).to_string()
}

/// Un identificativo di 32 cifre esadecimali (come il GUID senza trattini di N1MM), stabile per lo stesso QSO: chi riceve due volte lo stesso
/// messaggio lo riconosce.
fn n1mm_id(q: &QsoRecord, station: &Station) -> String {
    // FNV-1a a 64 bit su due semi diversi
    let hash = |seed: u64| {
        let mut h = seed;
        for b in format!("{}|{}|{}|{}|{}", station.call, q.call, q.time_on_unix_ms, q.time_off_unix_ms, q.freq_hz).bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    };
    format!("{:016x}{:016x}", hash(0xcbf2_9ce4_8422_2325), hash(0x84222325_cbf29ce4))
}

/// Il messaggio `contactinfo` di N1MM Logger+ (messaggi UDP esterni, porta 12060) per un QSO: nominativi, banda, frequenze in decine di Hz,
/// modo, rapporti, locatore, nome, potenza e commento; i campi di gara restano vuoti o a zero. `now_ms` serve se il QSO non ha l'ora di fine.
pub fn n1mm_contact_info(q: &QsoRecord, station: &Station, now_ms: u64) -> String {
    let stamp = if q.time_off_unix_ms > 0 { q.time_off_unix_ms } else if q.time_on_unix_ms > 0 { q.time_on_unix_ms } else { now_ms };
    let (date, time) = adif::utc_datetime(stamp);
    let part = |text: &str, a: usize, b: usize| text.get(a..b).unwrap_or("00").to_string();
    let timestamp = format!("{}-{}-{} {}:{}:{}", part(&date, 0, 4), part(&date, 4, 6), part(&date, 6, 8), part(&time, 0, 2), part(&time, 2, 4), part(&time, 4, 6));
    let tens = (q.freq_hz / 10).to_string();
    let power = if q.tx_power.is_empty() { station.tx_power.clone() } else { q.tx_power.clone() };
    let fields: [(&str, String); 26] = [
        ("app", "Aurora".to_string()),
        ("contestname", "DX".to_string()),
        ("contestnr", "0".to_string()),
        ("timestamp", timestamp),
        ("mycall", station.call.clone()),
        ("band", n1mm_band(&q.band, q.freq_hz)),
        ("rxfreq", tens.clone()),
        ("txfreq", tens),
        ("operator", station.call.clone()),
        ("mode", q.mode.clone()),
        ("call", q.call.clone()),
        ("snt", q.rst_sent.clone()),
        ("rcv", q.rst_rcvd.clone()),
        ("gridsquare", q.grid.clone()),
        ("exchange1", String::new()),
        ("comment", q.comment.clone()),
        ("name", q.name.clone()),
        ("power", power),
        ("misctext", String::new()),
        ("points", "1".to_string()),
        ("radionr", "1".to_string()),
        ("RadioInterfaced", "1".to_string()),
        ("NetworkedCompNr", "0".to_string()),
        ("IsOriginal", "True".to_string()),
        ("ID", n1mm_id(q, station)),
        ("IsClaimedQso", "True".to_string()),
    ];
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<contactinfo>\n");
    for (name, value) in fields {
        out.push_str(&format!("\t<{name}>{}</{name}>\n", xml_escape(&value)));
    }
    out.push_str("</contactinfo>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_n1mm_contact_info_carries_the_qso() {
        let q = QsoRecord {
            call: "K1ABC".into(),
            grid: "FN42".into(),
            band: "20m".into(),
            mode: "FT8".into(),
            freq_hz: 14_075_084,
            rst_sent: "-16".into(),
            rst_rcvd: "-09".into(),
            time_on_unix_ms: 1_792_860_405_000,
            time_off_unix_ms: 1_792_860_449_000,
            name: "Al & Bo".into(),
            ..Default::default()
        };
        let station = Station { call: "IU3ABC".into(), grid: "FN42".into(), tx_power: "50".into() };
        let xml = n1mm_contact_info(&q, &station, 0);
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<contactinfo>"));
        for part in ["<mycall>IU3ABC</mycall>", "<call>K1ABC</call>", "<band>14</band>", "<rxfreq>1407508</rxfreq>", "<mode>FT8</mode>", "<snt>-16</snt>", "<rcv>-09</rcv>", "<gridsquare>FN42</gridsquare>", "<power>50</power>", "<name>Al &amp; Bo</name>", "<timestamp>2026-10-24 16:47:29</timestamp>"] {
            assert!(xml.contains(part), "manca {part} in {xml}");
        }
        let id = xml.split("<ID>").nth(1).and_then(|r| r.split("</ID>").next()).unwrap_or_default().to_string();
        assert_eq!(id.len(), 32);
        assert_eq!(n1mm_contact_info(&q, &station, 0), xml, "lo stesso QSO ha lo stesso identificativo");
        assert_eq!(n1mm_band("", 7_074_000), "7");
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aurora-adif-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn record(call: &str, time: &str) -> String {
        let q = QsoRecord { call: call.into(), band: "20m".into(), mode: "FT8".into(), freq_hz: 14_075_000, time_on_unix_ms: 1_792_860_405_000, ..Default::default() };
        let r = adif::jtdx_file_record_with(&q, &Station { call: "IU3ABC".into(), grid: "IO91wm".into(), tx_power: String::new() }, "20261024", false);
        if time.is_empty() { r } else { r.replace("<time_on:6>164645", &format!("<time_on:6>{time}")) }
    }

    #[test]
    fn a_new_file_gets_the_header_and_an_empty_file_too() {
        let dir = temp_dir("new");
        let path = dir.join("sotto").join("log.adi");
        assert_eq!(append_adif_record(&path, &record("K1ABC", "")).unwrap(), Appended::Written);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with(adif::JTDX_FILE_HEADER) && text.contains("<call:5>K1ABC"), "{text}");
        let empty = dir.join("vuoto.adi");
        std::fs::write(&empty, "").unwrap();
        append_adif_record(&empty, &record("K1ABC", "")).unwrap();
        assert!(std::fs::read_to_string(&empty).unwrap().starts_with(adif::JTDX_FILE_HEADER));
    }

    #[test]
    fn an_existing_log_is_only_appended_to() {
        let dir = temp_dir("append");
        let path = dir.join("altro.adi");
        // un log di un altro programma, senza a capo finale e con nomi in maiuscolo
        let before = "Log di prova\n<ADIF_VER:5>3.1.4 <EOH>\n<CALL:6>IU3ABC <QSO_DATE:8>20250101 <TIME_ON:4>1200 <BAND:3>40M <MODE:3>SSB <EOR>";
        std::fs::write(&path, before).unwrap();
        assert_eq!(append_adif_record(&path, &record("K1ABC", "")).unwrap(), Appended::Written);
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(after.starts_with(before), "il resto del file non si tocca");
        assert!(after[before.len()..].starts_with("\r\n<call:5>K1ABC"), "a capo prima del record: {after}");
        assert_eq!(adif_records(&after).len(), 2);
    }

    #[test]
    fn the_same_qso_is_not_written_twice() {
        let dir = temp_dir("dupe");
        let path = dir.join("log.adi");
        assert_eq!(append_adif_record(&path, &record("K1ABC", "")).unwrap(), Appended::Written);
        assert_eq!(append_adif_record(&path, &record("K1ABC", "")).unwrap(), Appended::AlreadyThere);
        // stesso minuto con secondi diversi: e' lo stesso QSO; un altro minuto no
        assert_eq!(append_adif_record(&path, &record("K1ABC", "164659")).unwrap(), Appended::AlreadyThere);
        assert_eq!(append_adif_record(&path, &record("K1ABC", "170000")).unwrap(), Appended::Written);
        assert_eq!(append_adif_record(&path, &record("k1abd", "")).unwrap(), Appended::Written);
        assert_eq!(adif_records(&std::fs::read_to_string(&path).unwrap()).len(), 3);
    }

    #[test]
    fn errors_are_messages_and_never_panics() {
        let dir = temp_dir("err");
        let e = append_adif_record(&dir, &record("K1ABC", "")).unwrap_err();
        assert!(e.contains("cartella"), "{e}");
        let ro = dir.join("sola-lettura.adi");
        std::fs::write(&ro, "<eoh>\r\n").unwrap();
        let mut perms = std::fs::metadata(&ro).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&ro, perms.clone()).unwrap();
        let e = append_adif_record(&ro, &record("K1ABC", "")).unwrap_err();
        assert!(e.contains("non apribile"), "{e}");
        assert!(check_adif_file(&ro).is_err());
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        let _ = std::fs::set_permissions(&ro, perms);
    }

    #[test]
    fn the_check_does_not_write_anything() {
        let dir = temp_dir("check");
        let missing = dir.join("nuovo.adi");
        assert!(check_adif_file(&missing).unwrap().contains("creato"));
        assert!(!missing.exists());
        let text = dir.join("testo.adi");
        std::fs::write(&text, "solo testo").unwrap();
        assert!(check_adif_file(&text).is_err());
        let good = dir.join("buono.adi");
        std::fs::write(&good, "x<eoh>\r\n").unwrap();
        assert!(check_adif_file(&good).is_ok());
        assert_eq!(std::fs::read_to_string(&good).unwrap(), "x<eoh>\r\n");
        assert!(check_adif_file(&dir.join("manca").join("x.adi")).is_err());
    }
}
