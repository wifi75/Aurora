//! Il rotore d'antenna con Hamlib `rotctld`, lo stesso approccio del CAT: Aurora lancia `rotctld` (accanto a `rigctld`, nella stessa cartella
//! di Hamlib) come processo nascosto, oppure si collega a un `rotctld` gia' acceso (di base `127.0.0.1:4533`), e ci parla con il suo protocollo
//! di testo su TCP.
//!
//! In alternativa **PSTRotator** (programma per Windows che pilota molti rotori): un secondo tipo di collegamento che gli manda i comandi
//! in UDP (di base `127.0.0.1:12000`), vedi [`PstClient`]. Per ora solo l'invio: la posizione di PSTRotator resta sconosciuta.
//!
//! Comandi usati: `p` (posizione: due righe, azimut ed elevazione), `P az el` (vai a), `S` (ferma). Le risposte di errore sono `RPRT <codice>`.
//! Tutto il lavoro con il rotore sta in un thread suo: le rotte e il motore non aspettano mai il rotore. La posizione si rilegge ogni secondo;
//! se il collegamento cade si riprova da soli dopo qualche secondo. Una lettura sbagliata ogni tanto (timeout o `RPRT`) non fa cadere il
//! collegamento: si tollera fino a [`MAX_READ_ERRORS`] errori di fila, rallentando le letture; una connessione chiusa invece cade subito.

use std::{
    io::{BufRead, BufReader, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{self, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use crate::{
    RigError,
    hamlib::{RigModel, check_token, hamlib_error, parse_model_list, parse_rprt},
};

/// La porta TCP di base di `rotctld`.
pub const DEFAULT_ROTCTLD_PORT: u16 = 4533;
/// La porta UDP di base di PSTRotator.
pub const DEFAULT_PST_PORT: u16 = 12000;
/// Ogni quanto si rilegge la posizione.
const POLL: Duration = Duration::from_secs(1);
/// Attesa prima di riprovare dopo un collegamento non riuscito o caduto.
const RETRY: Duration = Duration::from_secs(5);
/// Dopo [`SLOW_AFTER`] aperture non riuscite di fila con lo stesso errore si riprova solo ogni tanto: non si tiene a martellare la porta
/// (alcuni driver USB-seriale si piantano) per un guasto che non passa da solo. Alla prima riuscita, o cambiando le impostazioni, si torna a [`RETRY`].
const RETRY_SLOW: Duration = Duration::from_secs(30);
/// Quante aperture non riuscite di fila, con lo stesso errore, prima del passo lento.
const SLOW_AFTER: u32 = 5;
/// Quante righe di `rotctld` si tengono per dire perche' si e' fermato (la causa vera sta in fondo, dopo le righe di registrazione dei modelli).
const STDERR_TAIL_LINES: usize = 20;
/// Quanto puo' essere lungo il testo di `rotctld` dentro l'errore mostrato all'utente.
const RAW_ERROR_MAX: usize = 900;
/// Entro quanti gradi l'antenna e' arrivata sul bersaglio.
const ARRIVED_DEG: f64 = 2.0;
/// Dopo quanto tempo, con un'elevazione comandata e la letta ferma, si dice che il controller non la segue.
const EL_WAIT: Duration = Duration::from_secs(45);
/// Un'elevazione letta che si e' mossa di almeno tanto gradi dall'inizio prova che il controller la segue.
const EL_MOVED_DEG: f64 = 1.0;
/// Sotto questa elevazione comandata non si controlla niente (a terra il rotore puo' non muoversi).
const EL_MIN_CHECK_DEG: f64 = 10.0;

/// Il controllo dell'elevazione: dove si e' chiesto di andare e che cosa si leggeva quando si e' cominciato.
#[derive(Debug, Clone, Copy)]
struct ElCheck {
    target: f64,
    start: f64,
    since: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ElVerdict {
    /// Troppo presto per dire.
    Waiting,
    /// L'elevazione si muove o e' arrivata: il controller la segue.
    Follows,
    /// Comandata ma ferma da troppo tempo: il controller non risponde all'elevazione.
    Ignored,
}

fn el_verdict(check: &ElCheck, read: f64, now: Instant) -> ElVerdict {
    if (read - check.start).abs() >= EL_MOVED_DEG || (read - check.target).abs() <= 3.0 {
        ElVerdict::Follows
    } else if now.saturating_duration_since(check.since) >= EL_WAIT {
        ElVerdict::Ignored
    } else {
        ElVerdict::Waiting
    }
}

const EL_IGNORED_TEXT: &str = "L'elevazione non si muove: il controller segue l'azimut ma non risponde ai comandi di elevazione. Controlla il modello scelto (alcuni sono solo azimut), la velocita' e che il controller abbia l'elevazione abilitata.";
/// Quante letture di posizione sbagliate di fila si tollerano prima di dare il collegamento per perso. Un controller seriale lento
/// (o uno che ogni tanto risponde `RPRT -x`) non deve far cadere e rilanciare `rotctld` a ogni intoppo: prima cadeva al primo errore e lo
/// stato oscillava tra Collegato ed Errore senza che il comando di posizione arrivasse mai. Cinque errori di fila (5-15 s con il
/// rallentamento qui sotto) bastano a distinguere un intoppo da un rotore davvero sparito.
const MAX_READ_ERRORS: u32 = 5;
/// Il passo di lettura piu' lungo con errori di fila: 1 s, poi 2 s, poi 3 s, per non soffocare un controller lento con domande che non
/// riesce a smaltire. Alla prima lettura buona si torna a [`POLL`].
const MAX_POLL: Duration = Duration::from_secs(3);
/// Quanto si aspetta ogni risposta di `rotctld`.
const IO_TIMEOUT: Duration = Duration::from_secs(3);

/// Dopo l'avvio di `rotctld` su una porta seriale si aspetta un poco prima di chiedere la posizione: alcuni controller (con un Arduino
/// all'interno) si riavviano quando la porta si apre e per un paio di secondi non rispondono. Non costa nulla agli altri.
const SERIAL_SETTLE: Duration = Duration::from_millis(2000);

/// La porta del rotore e' una seriale (COMx su Windows, /dev/... altrove), non un indirizzo di rete.
pub fn is_serial_port(port: &str) -> bool {
    let p = port.trim();
    let up = p.to_ascii_uppercase();
    let com = up.strip_prefix(r"\\.\").unwrap_or(&up);
    (com.len() > 3 && com.starts_with("COM") && com[3..].chars().all(|c| c.is_ascii_digit())) || p.starts_with("/dev/")
}

/// I tempi del thread del rotore: quelli veri in esercizio, piu' corti nelle prove automatiche.
#[derive(Debug, Clone, Copy)]
struct Timing {
    poll: Duration,
    max_poll: Duration,
    io_timeout: Duration,
    reconnect: Duration,
    /// Attesa prima di riprovare dopo un'apertura non riuscita, e il passo lento dopo `slow_after` fallimenti di fila con lo stesso errore.
    retry: Duration,
    retry_slow: Duration,
    slow_after: u32,
    /// Attesa dopo l'avvio di `rotctld` su una porta seriale, prima della prima lettura (0 nelle prove).
    serial_settle: Duration,
}

impl Timing {
    const REAL: Timing = Timing { poll: POLL, max_poll: MAX_POLL, io_timeout: IO_TIMEOUT, reconnect: Duration::from_secs(3), retry: RETRY, retry_slow: RETRY_SLOW, slow_after: SLOW_AFTER, serial_settle: SERIAL_SETTLE };

    /// Il passo di lettura dopo `errors` errori di fila: cresce di un passo per errore fino a `max_poll`.
    fn poll_after(&self, errors: u32) -> Duration {
        self.poll.saturating_mul(errors.saturating_add(1)).min(self.max_poll.max(self.poll))
    }
}

/// Conta le aperture del rotore non riuscite di fila con lo stesso errore, per rallentare i tentativi.
#[derive(Debug, Default)]
struct RetryTracker {
    last: Option<String>,
    same: u32,
}

impl RetryTracker {
    /// Registra un fallimento e dice quanto aspettare prima di riprovare.
    fn failed(&mut self, error: &str, timing: Timing) -> Duration {
        if self.last.as_deref() == Some(error) {
            self.same = self.same.saturating_add(1);
        } else {
            self.last = Some(error.to_string());
            self.same = 1;
        }
        if self.same >= timing.slow_after { timing.retry_slow } else { timing.retry }
    }

    /// Una riuscita o nuove impostazioni: si riparte dal passo normale.
    fn reset(&mut self) {
        self.last = None;
        self.same = 0;
    }
}

/// Le porte seriali della radio (CAT e PTT), per accorgersi che il rotore ne usa una uguale.
type RadioPorts = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// Due nomi di porta seriale sono la stessa porta (`COM4`, `com4`, `\\.\COM4`).
pub fn same_serial_port(a: &str, b: &str) -> bool {
    let norm = |p: &str| p.trim().trim_start_matches(r"\\.\").to_ascii_uppercase();
    is_serial_port(a) && is_serial_port(b) && norm(a) == norm(b)
}

/// Le righe di `rotctld` che parlano di apertura, errori o porta.
const OPEN_WORDS: &[&str] = &["open", "error", "failed", "serial", "access", "denied", "busy", "port", "com", "non trovata", "not found", "exist", "io error"];
/// Righe che mostrano che l'apertura della porta e' fallita, anche se Hamlib non dice perche'.
const OPEN_FAILED_WORDS: &[&str] = &["serial_open", "io error", "unable to open", "open failed", "cannot open", "could not open"];

/// Le righe di `rotctld` per il messaggio: prima quelle che parlano di apertura, errori e porta, poi le altre (ordine originale), su una riga sola.
fn rotctld_text(lines: &[String]) -> String {
    let clean: Vec<&str> = lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
    let important = |l: &&str| {
        let low = l.to_lowercase();
        OPEN_WORDS.iter().any(|w| low.contains(w))
    };
    let mut ordered: Vec<&str> = clean.iter().copied().filter(important).collect();
    ordered.extend(clean.iter().copied().filter(|l| !important(l)));
    let joined = ordered.join(" | ");
    if joined.chars().count() > RAW_ERROR_MAX { format!("{}…", joined.chars().take(RAW_ERROR_MAX).collect::<String>()) } else { joined }
}

/// Il messaggio per l'utente quando `rotctld` si ferma subito. Se l'uscita dice che la porta seriale non si apre (occupata, accesso negato,
/// inesistente) la frase chiara va per prima e il testo di Hamlib resta dopo, tra parentesi. `same_as_radio`: la porta e' anche quella della radio.
/// `holder` dice (solo se serve) quale programma noto tiene la porta.
fn rotctld_stopped_message(port: &str, status: &str, lines: &[String], same_as_radio: bool, holder: impl FnOnce() -> crate::busy_port::Holder) -> String {
    let raw = format!("rotctld si e' fermato ({status}): {}", rotctld_text(lines));
    if !is_serial_port(port) {
        return raw;
    }
    let all = lines.join(" ");
    let low = all.to_lowercase();
    let denied = crate::busy_port::is_access_denied(&all) || crate::cat_config::is_port_busy_text(&all);
    let failed = denied || crate::cat_config::is_port_missing_text(&all) || OPEN_FAILED_WORDS.iter().any(|w| low.contains(w));
    if !failed {
        return raw;
    }
    let label = crate::busy_port::port_label(port);
    // chi tiene la porta si cerca solo se serve: con un accesso negato e una porta che non e' quella della radio
    let known_holder = match (denied && !same_as_radio).then(holder) {
        Some(crate::busy_port::Holder::Program(name)) => Some(name),
        _ => None,
    };
    let sentence = if same_as_radio {
        format!("La porta del rotore e' la stessa della radio ({label}): una porta seriale la puo' aprire un programma solo. Scegli per il rotore la porta del suo controller e riprova.")
    } else if let Some(name) = known_holder {
        format!("La porta {label} e' occupata da {name}: chiudi {name} e riprova.")
    } else {
        format!("La porta {label} e' occupata da un altro programma o non esiste: chiudi gli altri programmi che comandano il rotore (OscarWatch, PSTRotator, il programma di servizio dell'ERC-M…), controlla il numero della porta in Gestione dispositivi e riprova.")
    };
    format!("{sentence} ({raw})")
}

/// Un errore di lettura che vuol dire demone perso (connessione chiusa, scrittura fallita): si cade subito, senza tolleranza.
/// I timeout di lettura e i `RPRT` negativi invece sono intoppi del controller e si tollerano fino a [`MAX_READ_ERRORS`].
fn link_lost(e: &RigError) -> bool {
    e.0.starts_with("rotctld ha chiuso la connessione") || e.0.starts_with("rotctld: scrittura:")
}

/// Come si raggiunge `rotctld`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RotConnection {
    /// Aurora lancia `rotctld` con modello, porta seriale e velocita'.
    #[default]
    Launch,
    /// Aurora si collega a un `rotctld` gia' acceso (anche su un altro computer).
    Remote,
    /// Aurora manda i comandi in UDP a PSTRotator (indirizzo in `host`, porta in `pst_port`).
    Pst,
}

/// La configurazione del rotore (file `rotore.json` nella cartella dei dati).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RotatorConfig {
    /// Rotore acceso: Aurora si collega e resta collegata (anche al prossimo avvio).
    pub enabled: bool,
    pub connection: RotConnection,
    /// Numero del modello di Hamlib (`rotctld -l`); 1 = «dummy», senza rotore, per le prove.
    pub model: u32,
    /// Il nome del modello, solo da mostrare.
    pub model_name: String,
    /// Porta seriale (`COM5`, `/dev/ttyUSB0`); vuota per i modelli che non la usano.
    pub port: String,
    /// Velocita' della seriale; 0 = quella di base del modello.
    pub baud: u32,
    /// Indirizzo del `rotctld` gia' acceso.
    pub host: String,
    /// Porta TCP del `rotctld` gia' acceso.
    pub tcp_port: u16,
    /// Porta UDP di PSTRotator (di base 12000).
    pub pst_port: u16,
    /// Il campo di rotazione del rotore in gradi: di base 0..360; alcuni rotori vanno oltre (0..450, -180..180, ...). Con piu' di 360 gradi
    /// la stessa direzione si raggiunge da due angoli e Aurora sceglie il piu' vicino, senza passare dal fine corsa.
    pub min_az: i32,
    pub max_az: i32,
}

impl Default for RotatorConfig {
    fn default() -> RotatorConfig {
        RotatorConfig { enabled: false, connection: RotConnection::Launch, model: 0, model_name: String::new(), port: String::new(), baud: 0, host: "127.0.0.1".into(), tcp_port: DEFAULT_ROTCTLD_PORT, pst_port: DEFAULT_PST_PORT, min_az: 0, max_az: 360 }
    }
}

/// Un errore del rotore: codice breve per l'API e testo per l'utente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RotError {
    pub code: &'static str,
    pub message: String,
}

impl RotError {
    fn new(code: &'static str, message: impl Into<String>) -> RotError {
        RotError { code, message: message.into() }
    }
}

impl std::fmt::Display for RotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl RotatorConfig {
    /// Controlla i valori prima di salvarli. Il modello serve solo se Aurora deve lanciare `rotctld` e il rotore e' acceso.
    pub fn validate(&self) -> Result<(), RotError> {
        if self.model_name.chars().count() > 120 {
            return Err(RotError::new("bad_model", "nome del modello troppo lungo"));
        }
        if !(-360..=360).contains(&self.min_az) || !(90..=720).contains(&self.max_az) || self.max_az - self.min_az < 90 || self.max_az - self.min_az > 720 {
            return Err(RotError::new("bad_range", "campo di rotazione non valido (almeno 90 gradi, al massimo 720)"));
        }
        match self.connection {
            RotConnection::Launch => {
                if self.enabled && self.model == 0 {
                    return Err(RotError::new("bad_model", "scegli il modello del rotore"));
                }
                if !self.port.trim().is_empty() {
                    check_token(self.port.trim(), "porta").map_err(|e| RotError::new("bad_port", e.0))?;
                }
                if self.baud != 0 && !(300..=1_000_000).contains(&self.baud) {
                    return Err(RotError::new("bad_baud", "velocita' della seriale non valida"));
                }
            }
            RotConnection::Remote | RotConnection::Pst => {
                let host = self.host.trim();
                let ok = !host.is_empty() && host.len() <= 253 && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));
                if !ok {
                    return Err(RotError::new("bad_host", "indirizzo del rotore non valido"));
                }
                if self.connection == RotConnection::Pst {
                    if self.pst_port == 0 {
                        return Err(RotError::new("bad_pst_port", "porta di PSTRotator non valida"));
                    }
                } else if self.tcp_port == 0 {
                    return Err(RotError::new("bad_tcp_port", "porta del rotctld non valida"));
                }
            }
        }
        Ok(())
    }
}

/// Gli argomenti di `rotctld` per questa configurazione, in ascolto su `tcp_port` solo in locale.
pub fn rotctld_args(config: &RotatorConfig, tcp_port: u16) -> Result<Vec<String>, RigError> {
    let mut args = vec!["-m".to_string(), config.model.to_string(), "-T".to_string(), "127.0.0.1".to_string(), "-t".to_string(), tcp_port.to_string()];
    let port = config.port.trim();
    if !port.is_empty() {
        check_token(port, "porta")?;
        args.extend(["-r".to_string(), port.to_string()]);
    }
    if config.baud != 0 {
        args.extend(["-s".to_string(), config.baud.to_string()]);
    }
    Ok(args)
}

/// L'azimut riportato in 0..360 gradi.
pub fn normalize_azimuth(az: f64) -> f64 {
    let a = az.rem_euclid(360.0);
    if a >= 360.0 { 0.0 } else { a }
}

/// Il campo di rotazione si estende oltre un giro intero.
pub fn overlaps(min_az: i32, max_az: i32) -> bool {
    max_az - min_az > 360
}

/// L'azimut riportato dentro un campo di al piu' 360 gradi che parte da `min_az` (per -180..180 il 270 diventa -90).
pub fn wrap_into(az: f64, min_az: i32) -> f64 {
    f64::from(min_az) + (az - f64::from(min_az)).rem_euclid(360.0)
}

/// L'angolo da mandare al rotore per puntare l'azimut `az`, dato dove si trova adesso (`current`) e il suo campo.
/// Fino a 360 gradi di campo e' il solo angolo equivalente nel campo; oltre, un angolo scritto fuori da 0..360 e dentro il campo (per esempio 395)
/// vale cosi' com'e', mentre uno tra 0 e 360 va all'equivalente piu' vicino a dove si e', cosi' non si gira di un giro per niente.
pub fn fit_azimuth(az: f64, current: Option<f64>, min_az: i32, max_az: i32) -> f64 {
    let (lo, hi) = (f64::from(min_az), f64::from(max_az));
    if !overlaps(min_az, max_az) {
        return if min_az == 0 { normalize_azimuth(az) } else { wrap_into(az, min_az) };
    }
    if !(0.0..360.0).contains(&az) && az >= lo && az <= hi {
        return az;
    }
    let base = normalize_azimuth(az);
    let mut best: Option<f64> = None;
    let mut k = -2.0;
    while k <= 2.0 {
        let c = base + 360.0 * k;
        if c >= lo && c <= hi {
            let better = match (best, current) {
                (None, _) => true,
                (Some(b), Some(cur)) => (c - cur).abs() < (b - cur).abs(),
                (Some(_), None) => false,
            };
            if better {
                best = Some(c);
            }
        }
        k += 1.0;
    }
    best.unwrap_or(base)
}

/// La distanza angolare piu' corta tra due azimut (0..=180).
pub fn angular_distance(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// Una connessione a un `rotctld` che ascolta.
pub struct RotctldClient {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    /// Una lettura e' scaduta: la risposta in ritardo puo' arrivare dopo e va scartata prima del comando successivo, altrimenti le righe
    /// vecchie di `p` verrebbero lette come risposta a `P` (e il comando di posizione fallirebbe senza motivo).
    stale: bool,
}

impl RotctldClient {
    /// Si collega a `addr`, riprovando fino a `wait`; ogni risposta si aspetta al massimo `io_timeout`.
    pub fn connect(addr: SocketAddr, wait: Duration, io_timeout: Duration) -> Result<RotctldClient, RigError> {
        let deadline = Instant::now() + wait;
        loop {
            match TcpStream::connect_timeout(&addr, Duration::from_millis(800)) {
                Ok(stream) => {
                    stream.set_read_timeout(Some(io_timeout)).map_err(|e| RigError(e.to_string()))?;
                    stream.set_write_timeout(Some(io_timeout)).map_err(|e| RigError(e.to_string()))?;
                    let _ = stream.set_nodelay(true);
                    let writer = stream.try_clone().map_err(|e| RigError(e.to_string()))?;
                    return Ok(RotctldClient { reader: BufReader::new(stream), writer, stale: false });
                }
                Err(e) if Instant::now() >= deadline => return Err(RigError(format!("rotctld non risponde su {addr}: {e}"))),
                Err(_) => std::thread::sleep(Duration::from_millis(150)),
            }
        }
    }

    /// Manda un comando e legge `lines` righe di risposta (0 per i comandi che rispondono solo `RPRT`); annotato nella traccia del rotore
    /// del pacchetto di assistenza (comando, risposta, tempo impiegato).
    fn ask(&mut self, command: &str, lines: usize) -> Result<Vec<String>, RigError> {
        let started = Instant::now();
        let result = self.ask_inner(command, lines);
        match &result {
            Ok(out) if out.is_empty() => crate::trace::rot_command(command, "RPRT 0", started.elapsed().as_millis(), true),
            Ok(out) => crate::trace::rot_command(command, &out.join(" | "), started.elapsed().as_millis(), true),
            Err(e) => crate::trace::rot_command(command, &e.0, started.elapsed().as_millis(), false),
        }
        result
    }

    fn ask_inner(&mut self, command: &str, lines: usize) -> Result<Vec<String>, RigError> {
        if self.stale {
            self.drain();
        }
        self.writer.write_all(format!("{command}\n").as_bytes()).map_err(|e| RigError(format!("rotctld: scrittura: {e}")))?;
        let mut out = Vec::new();
        loop {
            let mut line = String::new();
            let n = self.reader.read_line(&mut line).map_err(|e| {
                // scaduta o interrotta: quello che arriva dopo appartiene a questo comando, non al prossimo
                self.stale = true;
                RigError(format!("rotctld: lettura: {e}"))
            })?;
            if n == 0 {
                return Err(RigError("rotctld ha chiuso la connessione".into()));
            }
            let line = line.trim().to_string();
            match parse_rprt(&line) {
                Some(Ok(())) if out.is_empty() => return if lines == 0 { Ok(out) } else { Err(RigError(format!("rotctld: risposta vuota a «{command}»"))) },
                Some(Err(code)) => return Err(RigError(format!("{command}: {} ({code})", hamlib_error(code)))),
                _ => {}
            }
            if lines == 0 {
                // `P` e `S` rispondono solo `RPRT`: una riga diversa e' la posizione di una `p` scaduta arrivata dopo lo scarto (controller
                // lento). La si salta e si aspetta il `RPRT` vero, invece di dare per perso il collegamento.
                continue;
            }
            out.push(line);
            if out.len() >= lines {
                return Ok(out);
            }
        }
    }

    /// Butta via le righe arrivate in ritardo dopo una lettura scaduta, senza aspettare: socket per un attimo non bloccante, si legge
    /// finche' non c'e' piu' niente. Se il demone ha chiuso la connessione lo dira' il comando successivo.
    fn drain(&mut self) {
        self.stale = false;
        if self.reader.get_ref().set_nonblocking(true).is_err() {
            return;
        }
        let mut junk = String::new();
        loop {
            junk.clear();
            match self.reader.read_line(&mut junk) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
        let _ = self.reader.get_ref().set_nonblocking(false);
    }

    /// Azimut ed elevazione attuali (`p`).
    pub fn position(&mut self) -> Result<(f64, f64), RigError> {
        let lines = self.ask("p", 2)?;
        let num = |s: &str| s.trim().replace(',', ".").parse::<f64>().map_err(|_| RigError(format!("rotctld: posizione non leggibile: {s}")));
        Ok((num(&lines[0])?, num(&lines[1])?))
    }

    /// Manda l'antenna a `az` (e `el`) gradi (`P`).
    pub fn set_position(&mut self, az: f64, el: f64) -> Result<(), RigError> {
        self.ask(&format!("P {az:.1} {el:.1}"), 0).map(|_| ())
    }

    /// Ferma il rotore (`S`).
    pub fn stop(&mut self) -> Result<(), RigError> {
        self.ask("S", 0).map(|_| ())
    }

    /// Chiude la sessione lasciando acceso il demone.
    pub fn quit(&mut self) {
        let _ = self.writer.write_all(b"q\n");
    }
}

/// Il messaggio UDP di PSTRotator per l'azimut. Gradi interi, come negli esempi del protocollo di PSTRotator.
pub fn pst_azimuth_message(az: f64) -> String {
    format!("<PST><AZIMUTH>{}</AZIMUTH></PST>", az.round() as i64)
}

/// Il messaggio UDP di PSTRotator per l'elevazione.
pub fn pst_elevation_message(el: f64) -> String {
    format!("<PST><ELEVATION>{}</ELEVATION></PST>", el.round() as i64)
}

/// Il messaggio UDP di PSTRotator per fermare il rotore.
pub const PST_STOP_MESSAGE: &str = "<PST><STOP>1</STOP></PST>";

/// Il collegamento a PSTRotator: datagrammi UDP verso `host:porta` (di base `127.0.0.1:12000`), nessuna risposta aspettata.
///
/// PSTRotator risponderebbe alle domande `<PST>AZ?</PST>` e `<PST>EL?</PST>` sulla porta successiva (`AZ:123`, `EL:45`), ma la cosa non e' stata
/// verificata con il programma vero: per questo qui c'e' solo l'invio e la posizione del rotore resta sconosciuta (l'interfaccia non la mostra).
pub struct PstClient {
    socket: UdpSocket,
}

impl PstClient {
    pub fn connect(host: &str, port: u16) -> Result<PstClient, RigError> {
        let addr = (host.trim(), port)
            .to_socket_addrs()
            .map_err(|e| RigError(format!("indirizzo {host}:{port} non trovato: {e}")))?
            .next()
            .ok_or_else(|| RigError(format!("indirizzo {host}:{port} non trovato")))?;
        let local = if addr.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
        let socket = UdpSocket::bind(local).map_err(|e| RigError(format!("PSTRotator: socket UDP: {e}")))?;
        socket.connect(addr).map_err(|e| RigError(format!("PSTRotator: {addr}: {e}")))?;
        socket.set_write_timeout(Some(Duration::from_secs(2))).map_err(|e| RigError(e.to_string()))?;
        Ok(PstClient { socket })
    }

    fn send(&self, message: &str) -> Result<(), RigError> {
        self.socket.send(message.as_bytes()).map(|_| ()).map_err(|e| RigError(format!("PSTRotator: invio: {e}")))
    }

    /// Manda azimut ed elevazione (due datagrammi).
    pub fn set_position(&self, az: f64, el: f64) -> Result<(), RigError> {
        self.send(&pst_azimuth_message(az))?;
        self.send(&pst_elevation_message(el))
    }

    pub fn stop(&self) -> Result<(), RigError> {
        self.send(PST_STOP_MESSAGE)
    }
}

/// Un `rotctld` lanciato da Aurora: si ferma quando l'oggetto cade (cosi' la porta seriale si libera).
struct RotctldProcess {
    child: Child,
    stderr_tail: Arc<Mutex<Vec<String>>>,
}

impl RotctldProcess {
    fn start(exe: &Path, config: &RotatorConfig, same_as_radio: bool) -> Result<(RotctldProcess, RotctldClient), RigError> {
        // un `rotctld` di Aurora rimasto da una chiusura anomala terrebbe la porta seriale: si chiude prima di lanciarne uno nuovo (#237)
        crate::busy_port::close_orphan_rotctld();
        let probe = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| RigError(format!("nessuna porta libera: {e}")))?;
        let tcp_port = probe.local_addr().map_err(|e| RigError(e.to_string()))?.port();
        drop(probe);
        let args = rotctld_args(config, tcp_port)?;
        let mut command = Command::new(exe);
        command.args(&args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
        crate::hamlib::clean_loader_env(&mut command);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // niente finestra nera quando Aurora gira come programma a finestre
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.spawn().map_err(|e| RigError(format!("rotctld non avviato: {e}")))?;
        let stderr_tail = Arc::new(Mutex::new(Vec::<String>::new()));
        if let Some(stderr) = child.stderr.take() {
            let tail = Arc::clone(&stderr_tail);
            std::thread::spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    if let Ok(mut lines) = tail.lock() {
                        lines.push(line);
                        if lines.len() > STDERR_TAIL_LINES {
                            lines.remove(0);
                        }
                    }
                }
            });
        }
        let mut process = RotctldProcess { child, stderr_tail };
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, tcp_port));
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            match RotctldClient::connect(addr, Duration::from_millis(250), IO_TIMEOUT) {
                Ok(client) => return Ok((process, client)),
                Err(e) => {
                    // il demone esce da solo se il rotore non si apre (modello o porta sbagliati, porta occupata)
                    if let Ok(Some(status)) = process.child.try_wait() {
                        std::thread::sleep(Duration::from_millis(150));
                        let lines = process.stderr_tail.lock().map(|l| l.clone()).unwrap_or_default();
                        return Err(RigError(rotctld_stopped_message(&config.port, &status.to_string(), &lines, same_as_radio, crate::busy_port::diagnose_rotor)));
                    }
                    if Instant::now() >= deadline {
                        return Err(e);
                    }
                }
            }
        }
    }
}

impl Drop for RotctldProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Dove si trova `rotctld`: la variabile `AURORA_ROTCTLD` (file o cartella), poi la cartella di `rigctld` (Hamlib incluso in Aurora).
pub fn locate_rotctld() -> Option<PathBuf> {
    if let Some(path) = std::env::var("AURORA_ROTCTLD").ok().filter(|v| !v.trim().is_empty()).map(PathBuf::from) {
        if path.is_file() {
            return Some(path);
        }
        if let Some(found) = rotctld_in_dir(&path) {
            return Some(found);
        }
    }
    let rigctld = crate::hamlib::locate_rigctld()?;
    rotctld_in_dir(rigctld.parent()?)
}

/// `rotctld` (o `rotctld.exe`) in una cartella.
pub fn rotctld_in_dir(dir: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
            name.starts_with("rotctld") && (name == "rotctld" || name.ends_with(".exe")) && p.is_file()
        })
        .collect();
    found.sort_by_key(|p| p.file_name().map_or(usize::MAX, |n| n.len()));
    found.into_iter().next()
}

/// L'elenco dei modelli di rotore che conosce Hamlib (`rotctld -l`, stesse colonne di `rigctl -l`).
pub fn list_rotator_models(rotctld: &Path) -> Result<Vec<RigModel>, RigError> {
    let mut command = Command::new(rotctld);
    command.arg("-l").stdin(Stdio::null()).stderr(Stdio::null());
    crate::hamlib::clean_loader_env(&mut command);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let out = command.output().map_err(|e| RigError(format!("rotctld non avviato: {e}")))?;
    let models = parse_model_list(&String::from_utf8_lossy(&out.stdout));
    if models.is_empty() {
        return Err(RigError("rotctld non ha dato nessun modello".into()));
    }
    Ok(models)
}

/// Lo stato del rotore.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RotState {
    #[default]
    Off,
    Connecting,
    Connected,
    Error,
}

/// Quello che l'interfaccia mostra: posizione, bersaglio, movimento ed eventuale errore.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct RotatorStatus {
    pub state: RotState,
    pub connected: bool,
    /// Azimut letto (gradi, 0 = nord).
    pub az: Option<f64>,
    /// Elevazione letta (0 per i rotori solo azimut).
    pub el: Option<f64>,
    /// Dove si e' mandata l'antenna; nullo dopo «Ferma».
    pub target: Option<f64>,
    pub moving: bool,
    /// L'ultimo errore, per l'utente.
    pub error: Option<String>,
    /// Avviso (non un errore): l'elevazione comandata non si muove, il controller non la segue.
    pub el_warning: Option<String>,
    /// Collegato, ma la posizione non si e' mai potuta leggere (fallisce gia' la prima lettura dopo il collegamento): l'interfaccia mostra
    /// cosa controllare (modello, porta, velocita', cavo, controller acceso). Torna falso alla prima lettura buona o cambiando le impostazioni.
    pub no_position: bool,
    /// `rotctld` trovato sul disco (serve solo per lanciarlo).
    pub rotctld_found: bool,
}

/// Configurazione e stato insieme (risposta di `GET /rotator`).
#[derive(Debug, Clone, Serialize)]
pub struct RotatorSnapshot {
    pub status: RotatorStatus,
    pub config: RotatorConfig,
}

enum Cmd {
    Reconfigure,
    Goto(f64, f64),
    Stop,
    /// Aurora si chiude: il thread esce e il suo `rotctld` si ferma (#237).
    Shutdown,
}

struct Shared {
    config: Mutex<RotatorConfig>,
    status: Mutex<RotatorStatus>,
    /// Le porte della radio, se Aurora le sa dire (vedi [`RotatorService::set_radio_ports`]).
    radio_ports: Mutex<Option<RadioPorts>>,
}

impl Shared {
    fn config(&self) -> RotatorConfig {
        self.config.lock().map(|c| c.clone()).unwrap_or_default()
    }

    fn update(&self, f: impl FnOnce(&mut RotatorStatus)) {
        if let Ok(mut s) = self.status.lock() {
            f(&mut s);
        }
    }
}

/// Il servizio del rotore: configurazione salvata, un thread che tiene il collegamento e legge la posizione, comandi senza attese.
pub struct RotatorService {
    path: PathBuf,
    shared: Arc<Shared>,
    tx: Mutex<mpsc::Sender<Cmd>>,
    models: Mutex<Option<Vec<RigModel>>>,
    worker: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl RotatorService {
    /// Legge `path` (un file guasto si mette da parte come `.json.bad` e si riparte da zero) e avvia il thread del rotore.
    pub fn open(path: &Path) -> RotatorService {
        Self::open_with(path, Timing::REAL)
    }

    fn open_with(path: &Path, timing: Timing) -> RotatorService {
        let config = read_config(path);
        Self::start(path.to_path_buf(), config, timing)
    }

    fn start(path: PathBuf, config: RotatorConfig, timing: Timing) -> RotatorService {
        let shared = Arc::new(Shared { config: Mutex::new(config), status: Mutex::new(RotatorStatus::default()), radio_ports: Mutex::new(None) });
        let (tx, rx) = mpsc::channel();
        let worker = Arc::clone(&shared);
        let handle = match std::thread::Builder::new().name("rotore".into()).spawn(move || run(&worker, &rx, timing)) {
            Ok(h) => Some(h),
            Err(e) => {
                tracing::warn!("thread del rotore non avviato: {e}");
                None
            }
        };
        RotatorService { path, shared, tx: Mutex::new(tx), models: Mutex::new(None), worker: Mutex::new(handle) }
    }

    /// Alla chiusura di Aurora: ferma il thread del rotore e, con lui, il `rotctld` lanciato da Aurora (altrimenti resterebbe attivo con la
    /// porta COM presa, #237). Aspetta al massimo 4 secondi.
    pub fn shutdown(&self) {
        self.send(Cmd::Shutdown);
        let handle = self.worker.lock().ok().and_then(|mut w| w.take());
        if let Some(h) = handle {
            let deadline = Instant::now() + Duration::from_secs(4);
            while !h.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            if h.is_finished() {
                let _ = h.join();
            }
        }
    }

    fn send(&self, cmd: Cmd) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(cmd);
        }
    }

    pub fn config(&self) -> RotatorConfig {
        self.shared.config()
    }

    /// Da dove prendere le porte seriali della radio (CAT e PTT): se il rotore ne usa una uguale e `rotctld` non riesce ad aprirla,
    /// l'errore lo dice. Non impedisce niente: la porta e' libera se la radio non e' collegata.
    pub fn set_radio_ports(&self, ports: impl Fn() -> Vec<String> + Send + Sync + 'static) {
        if let Ok(mut slot) = self.shared.radio_ports.lock() {
            *slot = Some(Arc::new(ports));
        }
    }

    pub fn status(&self) -> RotatorStatus {
        let mut status = self.shared.status.lock().map(|s| s.clone()).unwrap_or_default();
        status.rotctld_found = locate_rotctld().is_some();
        status
    }

    pub fn snapshot(&self) -> RotatorSnapshot {
        RotatorSnapshot { status: self.status(), config: self.config() }
    }

    /// Salva la configurazione e la applica: il collegamento si rifa' con i valori nuovi.
    pub fn apply_config(&self, mut config: RotatorConfig) -> Result<(), RotError> {
        config.port = config.port.trim().to_string();
        config.host = config.host.trim().to_string();
        config.model_name = config.model_name.trim().to_string();
        config.validate()?;
        write_config(&self.path, &config).map_err(|e| RotError::new("write_failed", e))?;
        if let Ok(mut c) = self.shared.config.lock() {
            *c = config;
        }
        self.send(Cmd::Reconfigure);
        Ok(())
    }

    /// Manda l'antenna a `az` gradi (riportati in 0..360); l'elevazione resta quella letta. Non aspetta il rotore.
    pub fn goto(&self, az: f64, el: Option<f64>) -> Result<(), RotError> {
        if !az.is_finite() || !(-360.0..=720.0).contains(&az) {
            return Err(RotError::new("bad_azimuth", "azimut non valido"));
        }
        let el = match el {
            Some(e) if !e.is_finite() || !(0.0..=180.0).contains(&e) => return Err(RotError::new("bad_elevation", "elevazione non valida")),
            Some(e) => e,
            None => self.shared.status.lock().ok().and_then(|s| s.el).unwrap_or(0.0),
        };
        self.require_connected()?;
        let (min_az, max_az) = self.shared.config.lock().map(|c| (c.min_az, c.max_az)).unwrap_or((0, 360));
        let current = self.shared.status.lock().ok().and_then(|s| s.az);
        let az = fit_azimuth(az, current, min_az, max_az);
        self.shared.update(|s| {
            s.target = Some(az);
            s.moving = true;
        });
        self.send(Cmd::Goto(az, el));
        Ok(())
    }

    /// Ferma il rotore.
    pub fn stop(&self) -> Result<(), RotError> {
        self.require_connected()?;
        self.shared.update(|s| s.target = None);
        self.send(Cmd::Stop);
        Ok(())
    }

    fn require_connected(&self) -> Result<(), RotError> {
        let connected = self.shared.status.lock().map(|s| s.connected).unwrap_or(false);
        if connected { Ok(()) } else { Err(RotError::new("not_connected", "rotore non collegato")) }
    }

    /// I modelli di rotore di Hamlib (letti una volta e poi ricordati).
    pub fn models(&self) -> Result<Vec<RigModel>, RotError> {
        if let Some(models) = self.models.lock().ok().and_then(|m| m.clone()) {
            return Ok(models);
        }
        let exe = locate_rotctld().ok_or_else(|| RotError::new("rotctld_missing", "rotctld non trovato accanto a rigctld"))?;
        let models = list_rotator_models(&exe).map_err(|e| RotError::new("models_failed", e.0))?;
        if let Ok(mut m) = self.models.lock() {
            *m = Some(models.clone());
        }
        Ok(models)
    }
}

/// Con chi si parla: `rotctld` (TCP) o PSTRotator (UDP).
enum LinkClient {
    Rotctld(RotctldClient),
    Pst(PstClient),
}

impl LinkClient {
    fn set_position(&mut self, az: f64, el: f64) -> Result<(), RigError> {
        match self {
            LinkClient::Rotctld(c) => c.set_position(az, el),
            LinkClient::Pst(c) => c.set_position(az, el),
        }
    }

    fn stop(&mut self) -> Result<(), RigError> {
        match self {
            LinkClient::Rotctld(c) => c.stop(),
            LinkClient::Pst(c) => c.stop(),
        }
    }

    /// La posizione letta; `None` con PSTRotator (la lettura non e' implementata).
    fn position(&mut self) -> Result<Option<(f64, f64)>, RigError> {
        match self {
            LinkClient::Rotctld(c) => c.position().map(Some),
            LinkClient::Pst(_) => Ok(None),
        }
    }

    fn quit(&mut self) {
        if let LinkClient::Rotctld(c) = self {
            c.quit();
        }
    }
}

/// Il collegamento vivo: il client e, se l'ha lanciato Aurora, il processo.
struct Link {
    client: LinkClient,
    process: Option<RotctldProcess>,
}

impl Link {
    /// Il `rotctld` lanciato da Aurora e' uscito (porta seriale persa, demone caduto): non ha senso tollerare altri errori.
    fn daemon_exited(&mut self) -> bool {
        self.process.as_mut().is_some_and(|p| matches!(p.child.try_wait(), Ok(Some(_))))
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.client.quit();
    }
}

fn connect(config: &RotatorConfig, timing: Timing, radio_ports: Option<&RadioPorts>) -> Result<Link, RigError> {
    match config.connection {
        RotConnection::Remote => {
            let addr = (config.host.trim(), config.tcp_port)
                .to_socket_addrs()
                .map_err(|e| RigError(format!("indirizzo {}:{} non trovato: {e}", config.host, config.tcp_port)))?
                .next()
                .ok_or_else(|| RigError(format!("indirizzo {}:{} non trovato", config.host, config.tcp_port)))?;
            let client = RotctldClient::connect(addr, Duration::from_secs(2), timing.io_timeout)?;
            Ok(Link { client: LinkClient::Rotctld(client), process: None })
        }
        RotConnection::Pst => Ok(Link { client: LinkClient::Pst(PstClient::connect(&config.host, config.pst_port)?), process: None }),
        RotConnection::Launch => {
            let exe = locate_rotctld().ok_or_else(|| RigError("rotctld non trovato accanto a rigctld (cartella di Hamlib)".into()))?;
            crate::trace::rot_note(&format!("avvio di rotctld: modello {}, porta {}, velocita' {}", config.model, config.port.trim(), config.baud), true);
            let same_as_radio = radio_ports.is_some_and(|ports| ports().iter().any(|p| same_serial_port(p, &config.port)));
            if same_as_radio {
                crate::trace::rot_note("la porta del rotore e' la stessa della radio", false);
            }
            let (process, client) = RotctldProcess::start(&exe, config, same_as_radio).inspect_err(|e| crate::trace::rot_error(&format!("rotctld non collegato: {e}")))?;
            if is_serial_port(&config.port) && !timing.serial_settle.is_zero() {
                crate::trace::rot_note(&format!("porta seriale: attesa di {} ms prima della prima lettura", timing.serial_settle.as_millis()), false);
                std::thread::sleep(timing.serial_settle);
            }
            Ok(Link { client: LinkClient::Rotctld(client), process: Some(process) })
        }
    }
}

/// Il thread del rotore: collega, rilegge la posizione ogni secondo, esegue i comandi, ricollega dopo un errore. Finisce quando il servizio cade.
fn run(shared: &Shared, rx: &mpsc::Receiver<Cmd>, timing: Timing) {
    let mut link: Option<Link> = None;
    let mut next_try = Instant::now();
    let mut last_poll = Instant::now() - timing.poll;
    // letture di posizione sbagliate di fila (vedi MAX_READ_ERRORS) e il passo di lettura che ne deriva
    let mut read_errors: u32 = 0;
    let mut el_check: Option<ElCheck> = None;
    // una posizione buona letta su questo collegamento (senza, il primo errore di lettura accende `no_position`)
    let mut got_position = false;
    let mut poll = timing.poll;
    // aperture non riuscite di fila con lo stesso errore: dopo qualcuna si riprova piu' di rado
    let mut retry = RetryTracker::default();
    loop {
        let config = shared.config();
        if !config.enabled {
            link = None;
            shared.update(|s| *s = RotatorStatus::default());
            match rx.recv() {
                Ok(_) => continue,
                Err(_) => return,
            }
        }
        if link.is_none() && Instant::now() >= next_try {
            shared.update(|s| {
                s.state = RotState::Connecting;
                s.connected = false;
            });
            let radio_ports = shared.radio_ports.lock().ok().and_then(|p| p.clone());
            match connect(&config, timing, radio_ports.as_ref()) {
                Ok(l) => {
                    tracing::info!("rotore collegato");
                    retry.reset();
                    link = Some(l);
                    shared.update(|s| {
                        s.state = RotState::Connected;
                        s.connected = true;
                        s.error = None;
                    });
                    read_errors = 0;
                    got_position = false;
                    poll = timing.poll;
                    last_poll = Instant::now() - poll;
                }
                Err(e) => {
                    tracing::debug!("rotore non collegato: {e}");
                    let wait = retry.failed(&e.0, timing);
                    if wait > timing.retry {
                        tracing::debug!("rotore: apertura non riuscita {} volte di fila, si riprova ogni {} s", timing.slow_after, wait.as_secs());
                    }
                    next_try = Instant::now() + wait;
                    shared.update(|s| {
                        s.state = RotState::Error;
                        s.connected = false;
                        s.moving = false;
                        s.error = Some(e.0);
                    });
                }
            }
        }
        let wait = if link.is_some() { poll.saturating_sub(last_poll.elapsed()).max(Duration::from_millis(20)) } else { next_try.saturating_duration_since(Instant::now()).clamp(Duration::from_millis(20), timing.poll) };
        let outcome = match rx.recv_timeout(wait) {
            Ok(Cmd::Reconfigure) => {
                link = None;
                retry.reset();
                el_check = None;
                shared.update(|s| {
                    s.el_warning = None;
                    s.no_position = false;
                });
                next_try = Instant::now();
                shared.update(|s| s.target = None);
                continue;
            }
            Ok(Cmd::Goto(az, el)) => {
                // un'elevazione comandata: da qui si guarda se la letta si muove (con l'inseguimento di un satellite i comandi si ripetono: il controllo gia' avviato non riparte)
                if el >= EL_MIN_CHECK_DEG {
                    match (&mut el_check, shared.status.lock().ok().and_then(|s| s.el)) {
                        (Some(check), _) => check.target = el,
                        (None, Some(start)) => el_check = Some(ElCheck { target: el, start, since: Instant::now() }),
                        (None, None) => {}
                    }
                }
                link.as_mut().map(|l| l.client.set_position(az, el))
            }
            Ok(Cmd::Stop) => link.as_mut().map(|l| l.client.stop()),
            Ok(Cmd::Shutdown) => return,
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if let Some(Err(e)) = outcome {
            // un comando rifiutato (RPRT) non vuol dire collegamento perso: lo si dice e si va avanti
            shared.update(|s| s.error = Some(e.0.clone()));
            if crate::hamlib::error_code(&e).is_none() {
                drop_link(shared, &mut link, &mut next_try, e, timing);
                continue;
            }
        }
        if let Some(l) = link.as_mut()
            && last_poll.elapsed() >= poll.saturating_sub(timing.poll / 10)
        {
            last_poll = Instant::now();
            let read = l.client.position();
            // l'errore mostrato veniva da letture sbagliate (e non da un comando rifiutato, che deve restare visibile)
            let recovered = read.is_ok() && read_errors > 0;
            if read.is_ok() {
                read_errors = 0;
                poll = timing.poll;
            }
            match read {
                Ok(None) => {
                    // PSTRotator: la posizione non si legge, il rotore risulta collegato e fermo
                    shared.update(|s| {
                        s.state = RotState::Connected;
                        s.connected = true;
                        s.moving = false;
                    });
                }
                Ok(Some((az, el))) => {
                    got_position = true;
                    // oltre i 360 gradi di campo si tiene l'angolo vero (395 e' diverso da 35); altrimenti lo si riporta nel campo
                    let (min_az, max_az) = shared.config.lock().map(|c| (c.min_az, c.max_az)).unwrap_or((0, 360));
                    let wide = overlaps(min_az, max_az);
                    let az = if wide { az } else if min_az == 0 { normalize_azimuth(az) } else { wrap_into(az, min_az) };
                    let dist = |a: f64, b: f64| if wide { (a - b).abs() } else { angular_distance(a, b) };
                    shared.update(|s| {
                        let turned = s.az.is_some_and(|prev| dist(prev, az) > 0.5);
                        let far = s.target.is_some_and(|t| dist(az, t) > ARRIVED_DEG);
                        s.moving = turned || far;
                        s.az = Some(az);
                        s.el = Some(el);
                        s.no_position = false;
                        match el_check.map(|c| el_verdict(&c, el, Instant::now())) {
                            Some(ElVerdict::Follows) => {
                                s.el_warning = None;
                                el_check = None;
                            }
                            Some(ElVerdict::Ignored) => {
                                s.el_warning = Some(EL_IGNORED_TEXT.to_string());
                                el_check = None;
                            }
                            _ => {}
                        }
                        s.state = RotState::Connected;
                        s.connected = true;
                        // prima lettura buona dopo un intoppo: il suo errore non si mostra piu'
                        if recovered {
                            s.error = None;
                        }
                    });
                }
                Err(e) => {
                    read_errors += 1;
                    if !got_position {
                        if read_errors == 1 {
                            crate::trace::rot_note("la posizione non si legge dopo il collegamento", false);
                        }
                        shared.update(|s| s.no_position = true);
                    }
                    if link_lost(&e) || l.daemon_exited() || read_errors >= MAX_READ_ERRORS {
                        drop_link(shared, &mut link, &mut next_try, e, timing);
                    } else {
                        // intoppo del controller (timeout o RPRT): si resta collegati, si mostra l'errore e si riprova piu' piano
                        tracing::debug!("rotore: lettura non riuscita ({read_errors} di fila): {e}");
                        poll = timing.poll_after(read_errors);
                        shared.update(|s| s.error = Some(e.0));
                    }
                }
            }
        }
    }
}

fn drop_link(shared: &Shared, link: &mut Option<Link>, next_try: &mut Instant, e: RigError, timing: Timing) {
    tracing::debug!("rotore scollegato: {e}");
    *link = None;
    *next_try = Instant::now() + timing.reconnect;
    shared.update(|s| {
        s.state = RotState::Error;
        s.connected = false;
        s.moving = false;
        s.error = Some(e.0);
    });
}

fn read_config(path: &Path) -> RotatorConfig {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<RotatorConfig>(&text).unwrap_or_else(|e| {
            tracing::warn!("{}: file del rotore non leggibile ({e}), si riparte dai valori di base", path.display());
            let _ = std::fs::rename(path, path.with_extension("json.bad"));
            RotatorConfig::default()
        }),
        Err(_) => RotatorConfig::default(),
    }
}

fn write_config(path: &Path, config: &RotatorConfig) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};

    /// Come risponde il finto `rotctld` a `p`.
    const P_OK: u8 = 0;
    /// `RPRT -8` a una `p` si' e una no.
    const P_RPRT_SOMETIMES: u8 = 1;
    /// Nessuna risposta (timeout) a una `p` si' e una no.
    const P_SILENT_SOMETIMES: u8 = 2;
    /// `RPRT -8` a ogni `p`.
    const P_RPRT_ALWAYS: u8 = 3;
    /// Chiude la connessione alla `p`.
    const P_CLOSE: u8 = 4;

    /// Tempi corti per le prove: passo 100 ms, risposta entro 200 ms, rallentamento fino a 300 ms.
    const FAST: Timing = Timing { poll: Duration::from_millis(100), max_poll: Duration::from_millis(300), io_timeout: Duration::from_millis(200), reconnect: Duration::from_millis(300), retry: RETRY, retry_slow: RETRY_SLOW, slow_after: SLOW_AFTER, serial_settle: Duration::ZERO };

    /// Un finto `rotctld`: risponde a `p`, `P` e `S` come quello vero e muove l'antenna di colpo sul bersaglio.
    struct FakeRotctld {
        addr: SocketAddr,
        pos: Arc<Mutex<(f64, f64)>>,
        log: Arc<Mutex<Vec<String>>>,
        refuse: Arc<AtomicBool>,
        /// Uno dei `P_*`: come rispondere a `p`.
        p_mode: Arc<AtomicU8>,
        /// Quante connessioni ha ricevuto (una nuova = il servizio ha rifatto il collegamento).
        connections: Arc<AtomicUsize>,
    }

    impl FakeRotctld {
        fn start(az: f64) -> FakeRotctld {
            let listener = TcpListener::bind("127.0.0.1:0").expect("porta locale");
            let addr = listener.local_addr().expect("indirizzo");
            let pos = Arc::new(Mutex::new((az, 0.0)));
            let log = Arc::new(Mutex::new(Vec::new()));
            let refuse = Arc::new(AtomicBool::new(false));
            let p_mode = Arc::new(AtomicU8::new(P_OK));
            let connections = Arc::new(AtomicUsize::new(0));
            let (p, l, r, m, c) = (Arc::clone(&pos), Arc::clone(&log), Arc::clone(&refuse), Arc::clone(&p_mode), Arc::clone(&connections));
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else { continue };
                    c.fetch_add(1, Ordering::SeqCst);
                    let (p, l, r, m) = (Arc::clone(&p), Arc::clone(&l), Arc::clone(&r), Arc::clone(&m));
                    std::thread::spawn(move || serve(stream, &p, &l, &r, &m));
                }
            });
            FakeRotctld { addr, pos, log, refuse, p_mode, connections }
        }
    }

    fn serve(stream: TcpStream, pos: &Mutex<(f64, f64)>, log: &Mutex<Vec<String>>, refuse: &AtomicBool, p_mode: &AtomicU8) {
        let mut writer = stream.try_clone().expect("copia");
        let mut p_count = 0u32;
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            let line = line.trim().to_string();
            log.lock().expect("log").push(line.clone());
            let mut parts = line.split_whitespace();
            let reply = match parts.next() {
                Some("p") => {
                    p_count += 1;
                    let odd = p_count % 2 == 1;
                    match p_mode.load(Ordering::SeqCst) {
                        P_RPRT_SOMETIMES if odd => {
                            let _ = writer.write_all(b"RPRT -8\n");
                            continue;
                        }
                        P_SILENT_SOMETIMES if odd => continue,
                        P_RPRT_ALWAYS => {
                            let _ = writer.write_all(b"RPRT -8\n");
                            continue;
                        }
                        P_CLOSE => return,
                        _ => {}
                    }
                    let (az, el) = *pos.lock().expect("pos");
                    format!("{az:.6}\n{el:.6}\n")
                }
                Some("P") if refuse.load(Ordering::SeqCst) => "RPRT -9\n".into(),
                Some("P") => {
                    let az: f64 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                    let el: f64 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                    *pos.lock().expect("pos") = (az, el);
                    "RPRT 0\n".into()
                }
                Some("S") => "RPRT 0\n".into(),
                Some("q") => return,
                _ => "RPRT -4\n".into(),
            };
            if writer.write_all(reply.as_bytes()).is_err() {
                return;
            }
        }
    }

    fn wait_for(service: &RotatorService, what: impl Fn(&RotatorStatus) -> bool) -> RotatorStatus {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let s = service.status();
            if what(&s) || Instant::now() > deadline {
                return s;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Un servizio con i tempi corti, collegato al finto `rotctld`, gia' con la prima posizione letta.
    fn fast_service(fake: &FakeRotctld, name: &str) -> RotatorService {
        let service = RotatorService::open_with(&temp_file(name), FAST);
        let config = RotatorConfig { enabled: true, connection: RotConnection::Remote, host: "127.0.0.1".into(), tcp_port: fake.addr.port(), ..RotatorConfig::default() };
        service.apply_config(config).expect("salvata");
        let s = wait_for(&service, |s| s.connected && s.az.is_some());
        assert!(s.connected, "{s:?}");
        service
    }

    /// Guarda lo stato per `span` e dice se e' mai uscito da Collegato.
    fn stays_connected(service: &RotatorService, span: Duration) -> bool {
        let deadline = Instant::now() + span;
        while Instant::now() < deadline {
            let s = service.status();
            if !s.connected || s.state != RotState::Connected {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        true
    }

    #[test]
    fn isolated_rprt_errors_do_not_drop_the_link() {
        let fake = FakeRotctld::start(10.0);
        let service = fast_service(&fake, "rprt-isolati");
        fake.p_mode.store(P_RPRT_SOMETIMES, Ordering::SeqCst);
        let s = wait_for(&service, |s| s.error.is_some());
        assert!(s.error.as_deref().is_some_and(|e| e.contains("(-8)")), "l'errore si vede: {s:?}");
        assert!(stays_connected(&service, Duration::from_millis(1500)), "mai in Errore");
        // il comando di posizione arriva anche tra un errore e l'altro (azimut ed elevazione)
        service.goto(200.0, Some(30.0)).expect("vai");
        let s = wait_for(&service, |s| s.az == Some(200.0) && s.el == Some(30.0));
        assert_eq!((s.az, s.el, s.connected), (Some(200.0), Some(30.0), true));
        assert!(fake.log.lock().expect("log").contains(&"P 200.0 30.0".to_string()));
        assert_eq!(fake.connections.load(Ordering::SeqCst), 1, "nessun nuovo collegamento");
    }

    #[test]
    fn isolated_timeouts_do_not_drop_the_link_and_goto_still_works() {
        let fake = FakeRotctld::start(10.0);
        let service = fast_service(&fake, "timeout-isolati");
        fake.p_mode.store(P_SILENT_SOMETIMES, Ordering::SeqCst);
        let s = wait_for(&service, |s| s.error.is_some());
        assert!(s.error.as_deref().is_some_and(|e| e.contains("lettura")), "{s:?}");
        assert!(stays_connected(&service, Duration::from_millis(1500)), "mai in Errore");
        service.goto(90.0, Some(10.0)).expect("vai");
        let s = wait_for(&service, |s| s.az == Some(90.0) && !s.moving);
        assert_eq!((s.az, s.el), (Some(90.0), Some(10.0)));
        assert!(service.status().connected);
        assert_eq!(fake.connections.load(Ordering::SeqCst), 1, "nessun nuovo collegamento");
    }

    #[test]
    fn many_errors_in_a_row_drop_the_link() {
        let fake = FakeRotctld::start(10.0);
        let service = fast_service(&fake, "rprt-di-fila");
        fake.p_mode.store(P_RPRT_ALWAYS, Ordering::SeqCst);
        let started = Instant::now();
        let s = wait_for(&service, |s| s.state == RotState::Error);
        assert_eq!((s.state, s.connected), (RotState::Error, false));
        // 5 letture con il passo che cresce (100, 200, 300, 300 ms): non prima di quasi un secondo
        assert!(started.elapsed() >= Duration::from_millis(800), "caduto troppo presto: {:?}", started.elapsed());
        let s = wait_for(&service, |_| fake.connections.load(Ordering::SeqCst) >= 2);
        assert!(fake.connections.load(Ordering::SeqCst) >= 2, "si ricollega: {s:?}");
    }

    #[test]
    fn a_closed_connection_drops_the_link_at_once() {
        let fake = FakeRotctld::start(10.0);
        let service = fast_service(&fake, "chiuso");
        fake.p_mode.store(P_CLOSE, Ordering::SeqCst);
        let started = Instant::now();
        let s = wait_for(&service, |s| s.state == RotState::Error);
        assert_eq!(s.state, RotState::Error);
        assert!(started.elapsed() < Duration::from_millis(600), "subito, senza tolleranza: {:?}", started.elapsed());
        assert!(s.error.as_deref().is_some_and(|e| e.contains("chiuso")), "{s:?}");
    }

    #[test]
    fn from_errors_back_to_ok_without_flapping() {
        let fake = FakeRotctld::start(10.0);
        let service = fast_service(&fake, "ritorno");
        fake.p_mode.store(P_RPRT_ALWAYS, Ordering::SeqCst);
        let s = wait_for(&service, |s| s.error.is_some());
        assert!(s.connected && s.error.is_some(), "{s:?}");
        fake.p_mode.store(P_OK, Ordering::SeqCst);
        let s = wait_for(&service, |s| s.error.is_none());
        assert_eq!((s.state, s.error.as_deref()), (RotState::Connected, None));
        assert!(stays_connected(&service, Duration::from_millis(500)));
        assert_eq!(fake.connections.load(Ordering::SeqCst), 1, "nessun nuovo collegamento");
    }

    #[test]
    fn the_poll_slows_down_with_errors() {
        assert_eq!(Timing::REAL.poll_after(0), Duration::from_secs(1));
        assert_eq!(Timing::REAL.poll_after(1), Duration::from_secs(2));
        assert_eq!(Timing::REAL.poll_after(2), Duration::from_secs(3));
        assert_eq!(Timing::REAL.poll_after(9), Duration::from_secs(3));
        assert!(link_lost(&RigError("rotctld ha chiuso la connessione".into())));
        assert!(link_lost(&RigError("rotctld: scrittura: pipe".into())));
        assert!(!link_lost(&RigError("rotctld: lettura: timed out".into())));
        assert!(!link_lost(&RigError("p: errore (-8)".into())));
    }

    fn temp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aurora-rotore-{}-{name}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir.join("rotore.json")
    }

    #[test]
    fn azimuths_wrap_around() {
        assert_eq!(normalize_azimuth(370.0), 10.0);
        assert_eq!(normalize_azimuth(-2.0), 358.0);
        assert_eq!(normalize_azimuth(360.0), 0.0);
        assert_eq!(angular_distance(359.0, 1.0), 2.0);
        assert_eq!(angular_distance(10.0, 190.0), 180.0);
    }

    #[test]
    fn launch_arguments_carry_model_port_and_speed() {
        let config = RotatorConfig { model: 603, port: "COM5".into(), baud: 9600, ..RotatorConfig::default() };
        let args = rotctld_args(&config, 4600).expect("argomenti");
        assert_eq!(args, ["-m", "603", "-T", "127.0.0.1", "-t", "4600", "-r", "COM5", "-s", "9600"]);
        let bad = RotatorConfig { port: "COM5 & x".into(), ..config };
        assert!(rotctld_args(&bad, 4600).is_err());
    }

    #[test]
    fn config_is_validated() {
        assert!(RotatorConfig::default().validate().is_ok(), "spento senza modello va bene");
        let on = RotatorConfig { enabled: true, ..RotatorConfig::default() };
        assert_eq!(on.validate().map_err(|e| e.code), Err("bad_model"));
        let remote = RotatorConfig { enabled: true, connection: RotConnection::Remote, host: "".into(), ..RotatorConfig::default() };
        assert_eq!(remote.validate().map_err(|e| e.code), Err("bad_host"));
        let remote = RotatorConfig { enabled: true, connection: RotConnection::Remote, tcp_port: 0, ..RotatorConfig::default() };
        assert_eq!(remote.validate().map_err(|e| e.code), Err("bad_tcp_port"));
    }

    #[test]
    fn pst_messages_and_config() {
        assert_eq!(pst_azimuth_message(123.0), "<PST><AZIMUTH>123</AZIMUTH></PST>");
        assert_eq!(pst_elevation_message(45.0), "<PST><ELEVATION>45</ELEVATION></PST>");
        assert_eq!(PST_STOP_MESSAGE, "<PST><STOP>1</STOP></PST>");
        let pst = RotatorConfig { enabled: true, connection: RotConnection::Pst, ..RotatorConfig::default() };
        assert!(pst.validate().is_ok(), "senza modello: non serve");
        assert_eq!((pst.host.as_str(), pst.pst_port), ("127.0.0.1", 12000));
        assert_eq!(RotatorConfig { pst_port: 0, ..pst.clone() }.validate().map_err(|e| e.code), Err("bad_pst_port"));
        assert_eq!(RotatorConfig { host: "".into(), ..pst }.validate().map_err(|e| e.code), Err("bad_host"));
        // un rotore.json vecchio, senza la porta di PSTRotator, si legge con il valore di base
        let old: RotatorConfig = serde_json::from_str(r#"{"connection": "remote", "tcp_port": 4600}"#).expect("vecchio file");
        assert_eq!((old.connection, old.pst_port), (RotConnection::Remote, 12000));
        let pst: RotatorConfig = serde_json::from_str(r#"{"connection": "pst"}"#).expect("pst");
        assert_eq!(pst.connection, RotConnection::Pst);
    }

    #[test]
    fn the_pst_client_sends_udp_datagrams() {
        let receiver = UdpSocket::bind("127.0.0.1:0").expect("socket");
        receiver.set_read_timeout(Some(Duration::from_secs(2))).expect("timeout");
        let port = receiver.local_addr().expect("indirizzo").port();
        let client = PstClient::connect("127.0.0.1", port).expect("collegato");
        let mut buf = [0u8; 256];
        let mut next = || {
            let n = receiver.recv(&mut buf).expect("datagramma");
            String::from_utf8_lossy(&buf[..n]).into_owned()
        };
        client.set_position(123.4, 45.0).expect("vai");
        assert_eq!(next(), "<PST><AZIMUTH>123</AZIMUTH></PST>");
        assert_eq!(next(), "<PST><ELEVATION>45</ELEVATION></PST>");
        client.stop().expect("ferma");
        assert_eq!(next(), "<PST><STOP>1</STOP></PST>");
    }

    #[test]
    fn an_elevation_that_never_moves_is_reported_after_a_while() {
        let t0 = Instant::now();
        let check = ElCheck { target: 40.0, start: 0.0, since: t0 };
        assert_eq!(el_verdict(&check, 0.0, t0 + Duration::from_secs(10)), ElVerdict::Waiting);
        assert_eq!(el_verdict(&check, 0.2, t0 + EL_WAIT), ElVerdict::Ignored);
        // l'elevazione si muove, anche piano: il controller la segue
        assert_eq!(el_verdict(&check, 5.0, t0 + EL_WAIT), ElVerdict::Follows);
        // arrivata
        assert_eq!(el_verdict(&check, 39.0, t0 + Duration::from_secs(5)), ElVerdict::Follows);
    }

    #[test]
    fn the_service_turns_a_pst_rotator_with_unknown_position() {
        let receiver = UdpSocket::bind("127.0.0.1:0").expect("socket");
        receiver.set_read_timeout(Some(Duration::from_secs(2))).expect("timeout");
        let port = receiver.local_addr().expect("indirizzo").port();
        let service = RotatorService::open(&temp_file("pst"));
        let config = RotatorConfig { enabled: true, connection: RotConnection::Pst, host: "127.0.0.1".into(), pst_port: port, ..RotatorConfig::default() };
        service.apply_config(config).expect("salvata");
        let s = wait_for(&service, |s| s.connected);
        assert_eq!((s.state, s.az), (RotState::Connected, None));
        service.goto(200.0, Some(30.0)).expect("vai");
        let mut buf = [0u8; 256];
        let n = receiver.recv(&mut buf).expect("azimut");
        assert_eq!(String::from_utf8_lossy(&buf[..n]), "<PST><AZIMUTH>200</AZIMUTH></PST>");
        let n = receiver.recv(&mut buf).expect("elevazione");
        assert_eq!(String::from_utf8_lossy(&buf[..n]), "<PST><ELEVATION>30</ELEVATION></PST>");
        let s = wait_for(&service, |s| !s.moving);
        assert!(!s.moving && s.az.is_none());
        service.stop().expect("ferma");
        let n = receiver.recv(&mut buf).expect("stop");
        assert_eq!(String::from_utf8_lossy(&buf[..n]), "<PST><STOP>1</STOP></PST>");
    }

    #[test]
    fn a_position_never_read_after_connecting_is_flagged_and_cleared_by_a_good_read() {
        let fake = FakeRotctld::start(10.0);
        fake.p_mode.store(P_RPRT_ALWAYS, Ordering::SeqCst);
        let service = RotatorService::open_with(&temp_file("mai-letta"), FAST);
        let config = RotatorConfig { enabled: true, connection: RotConnection::Remote, host: "127.0.0.1".into(), tcp_port: fake.addr.port(), ..RotatorConfig::default() };
        service.apply_config(config).expect("salvata");
        let s = wait_for(&service, |s| s.no_position);
        assert!(s.no_position && s.az.is_none(), "{s:?}");
        fake.p_mode.store(P_OK, Ordering::SeqCst);
        let s = wait_for(&service, |s| s.az.is_some() && !s.no_position);
        assert!(!s.no_position && s.az.is_some(), "{s:?}");
    }

    #[test]
    fn a_read_error_after_a_good_position_is_not_flagged_as_never_read() {
        let fake = FakeRotctld::start(10.0);
        let service = fast_service(&fake, "letta-poi-errore");
        fake.p_mode.store(P_RPRT_ALWAYS, Ordering::SeqCst);
        let s = wait_for(&service, |s| s.error.is_some());
        assert!(s.error.is_some() && !s.no_position, "{s:?}");
    }

    #[test]
    fn serial_ports_are_told_apart_from_network_addresses() {
        assert!(is_serial_port("COM4"));
        assert!(is_serial_port(" com12 "));
        assert!(is_serial_port(r"\\.\COM15"));
        assert!(is_serial_port("/dev/ttyUSB0"));
        assert!(!is_serial_port(""));
        assert!(!is_serial_port("COM"));
        assert!(!is_serial_port("192.168.1.20:4533"));
        assert!(!is_serial_port("localhost"));
        assert_eq!(Timing::REAL.serial_settle, SERIAL_SETTLE);
        assert!(SERIAL_SETTLE >= Duration::from_millis(1500) && SERIAL_SETTLE <= Duration::from_millis(2500));
        assert!(FAST.serial_settle.is_zero(), "le prove restano veloci");
    }

    #[test]
    fn the_rotator_commands_end_up_in_their_own_trace() {
        let fake = FakeRotctld::start(77.0);
        let mut client = RotctldClient::connect(fake.addr, Duration::from_secs(1), Duration::from_secs(1)).expect("collegato");
        assert_eq!(client.position().expect("posizione").0, 77.0);
        let out = crate::trace::rot_dump();
        assert!(out.starts_with("Comandi mandati al rotore (rotctld)"), "{out}");
        assert!(out.lines().any(|l| l.contains("  p  ->  77")), "{out}");
    }

    #[test]
    fn the_client_reads_moves_and_stops() {
        let fake = FakeRotctld::start(123.0);
        let mut client = RotctldClient::connect(fake.addr, Duration::from_secs(1), Duration::from_secs(1)).expect("collegato");
        assert_eq!(client.position().expect("posizione"), (123.0, 0.0));
        client.set_position(270.0, 0.0).expect("vai");
        assert_eq!(client.position().expect("posizione").0, 270.0);
        client.stop().expect("ferma");
        fake.refuse.store(true, Ordering::SeqCst);
        let err = client.set_position(10.0, 0.0).expect_err("rifiutato");
        assert!(err.0.contains("(-9)"), "{err}");
        assert!(fake.log.lock().expect("log").contains(&"P 270.0 0.0".to_string()));
    }

    #[test]
    fn the_service_connects_to_a_remote_rotctld_and_turns_the_antenna() {
        let fake = FakeRotctld::start(45.0);
        let path = temp_file("remoto");
        let service = RotatorService::open(&path);
        assert_eq!(service.goto(90.0, None).map_err(|e| e.code), Err("not_connected"));
        let config = RotatorConfig { enabled: true, connection: RotConnection::Remote, host: "127.0.0.1".into(), tcp_port: fake.addr.port(), ..RotatorConfig::default() };
        service.apply_config(config.clone()).expect("salvata");
        let s = wait_for(&service, |s| s.connected && s.az == Some(45.0));
        assert_eq!((s.state, s.az), (RotState::Connected, Some(45.0)));
        service.goto(-10.0, None).expect("vai");
        let s = wait_for(&service, |s| s.az == Some(350.0) && !s.moving);
        assert_eq!((s.az, s.target, s.moving), (Some(350.0), Some(350.0), false));
        assert_eq!(fake.pos.lock().expect("pos").0, 350.0);
        service.stop().expect("ferma");
        assert_eq!(service.status().target, None);
        assert_eq!(service.goto(f64::NAN, None).map_err(|e| e.code), Err("bad_azimuth"));
        // la configurazione resta per il prossimo avvio
        assert_eq!(RotatorService::open(&path).config(), config);
    }

    #[test]
    fn an_unreachable_rotctld_is_an_error_not_a_hang() {
        let port = TcpListener::bind("127.0.0.1:0").expect("porta").local_addr().expect("indirizzo").port();
        let service = RotatorService::open(&temp_file("assente"));
        let config = RotatorConfig { enabled: true, connection: RotConnection::Remote, host: "127.0.0.1".into(), tcp_port: port, ..RotatorConfig::default() };
        service.apply_config(config).expect("salvata");
        let s = wait_for(&service, |s| s.state == RotState::Error);
        assert_eq!(s.state, RotState::Error);
        assert!(s.error.is_some());
        service.apply_config(RotatorConfig::default()).expect("spento");
        let s = wait_for(&service, |s| s.state == RotState::Off);
        assert_eq!(s.state, RotState::Off);
    }

    #[test]
    fn a_broken_file_starts_from_defaults() {
        let path = temp_file("guasto");
        std::fs::write(&path, "{ non json").expect("scritto");
        assert_eq!(read_config(&path), RotatorConfig::default());
        assert!(path.with_extension("json.bad").exists());
    }

    #[test]
    fn the_model_list_of_rotctld_is_read() {
        let text = " Rot #  Mfg                    Model                   Version         Status      Macro\n     1  Hamlib                 Dummy                   20221128.0      Stable      ROT_MODEL_DUMMY\n   603  Yaesu                  GS-232B                 20220109.0      Stable      ROT_MODEL_GS232B\n";
        let models = parse_model_list(text);
        assert_eq!(models.len(), 2);
        assert_eq!(models[1].id, 603);
        assert_eq!(models[1].model, "GS-232B");
    }

    #[test]
    fn un_rotore_normale_resta_in_0_360() {
        assert_eq!(fit_azimuth(370.0, Some(10.0), 0, 360), 10.0);
        assert_eq!(fit_azimuth(-10.0, None, 0, 360), 350.0);
        assert_eq!(fit_azimuth(360.0, None, 0, 360), 0.0);
        // -180..180: il 270 diventa -90
        assert_eq!(fit_azimuth(270.0, Some(0.0), -180, 180), -90.0);
        assert_eq!(fit_azimuth(90.0, Some(0.0), -180, 180), 90.0);
    }

    #[test]
    fn un_rotore_da_450_gradi_sceglie_l_angolo_piu_vicino() {
        // da 340 verso il nord si prosegue a 360+20 = 380 invece di tornare indietro di quasi un giro
        assert_eq!(fit_azimuth(20.0, Some(340.0), 0, 450), 380.0);
        // da 20 verso 340 si torna indietro a 340
        assert_eq!(fit_azimuth(340.0, Some(20.0), 0, 450), 340.0);
        // fuori campo l'angolo oltre 450 non esiste: 100 resta 100
        assert_eq!(fit_azimuth(100.0, Some(300.0), 0, 450), 100.0);
        // un angolo scritto a mano dentro il campo vale cosi' com'e'
        assert_eq!(fit_azimuth(395.0, Some(10.0), 0, 450), 395.0);
        // senza posizione nota si prende il primo giro
        assert_eq!(fit_azimuth(20.0, None, 0, 450), 20.0);
    }

    #[test]
    fn il_campo_di_rotazione_si_controlla() {
        assert!(RotatorConfig { min_az: 0, max_az: 450, ..RotatorConfig::default() }.validate().is_ok());
        assert!(RotatorConfig { min_az: -180, max_az: 180, ..RotatorConfig::default() }.validate().is_ok());
        assert!(RotatorConfig { min_az: 0, max_az: 50, ..RotatorConfig::default() }.validate().is_err());
        assert!(RotatorConfig { min_az: 100, max_az: 90, ..RotatorConfig::default() }.validate().is_err());
        assert!(RotatorConfig { min_az: -360, max_az: 721, ..RotatorConfig::default() }.validate().is_err());
    }

    /// Le righe vere di `rotctld` 4.7.2 con una porta che non esiste (le prime sono la registrazione dei modelli).
    fn real_stderr(error_line: &str) -> Vec<String> {
        let mut v: Vec<String> = ["rot_init called", "initrots4_gs232a called"].iter().map(|s| s.to_string()).collect();
        v.extend((601..=614).map(|n| format!("rot_register ({n})")));
        v.extend(["gs232a_rot_init called", "rot_open called"].iter().map(|s| s.to_string()));
        v.push(error_line.to_string());
        v.extend(["IO error", " "].iter().map(|s| s.to_string()));
        v
    }

    #[test]
    fn a_missing_or_busy_port_gets_a_plain_sentence_and_keeps_the_raw_text_in_brackets() {
        use crate::busy_port::Holder;
        let lines = real_stderr("serial_open: serial port COM4 does not exist");
        let m = rotctld_stopped_message("COM4", "exit code: 2", &lines, false, || Holder::Unknown);
        assert!(m.starts_with("La porta COM4 e' occupata da un altro programma o non esiste: chiudi gli altri programmi che comandano il rotore (OscarWatch, PSTRotator, il programma di servizio dell'ERC-M…), controlla il numero della porta in Gestione dispositivi e riprova. (rotctld si e' fermato (exit code: 2): "), "{m}");
        assert!(m.ends_with(')'));
        // il testo di Hamlib: la riga della causa va prima del rumore di registrazione
        let raw = m.split("(rotctld si e' fermato (exit code: 2): ").nth(1).unwrap_or("");
        assert!(raw.starts_with("rot_open called | serial_open: serial port COM4 does not exist | IO error"), "{raw}");
        assert!(is_serial_port("COM4") && crate::busy_port::is_busy_diagnosis(&m), "il messaggio resta una diagnosi di porta");
        // con la porta occupata e un programma noto che la tiene il nome si dice
        let denied = real_stderr("serial_open: Unable to open COM4 - Access denied");
        let m = rotctld_stopped_message("COM4", "exit code: 2", &denied, false, || Holder::Program("OscarWatch"));
        if cfg!(windows) || crate::cat_config::is_port_busy_text("Access denied") {
            assert!(m.starts_with("La porta COM4 e' occupata da OscarWatch: chiudi OscarWatch e riprova. (rotctld si e' fermato"), "{m}");
        }
        // porta occupata e nessun programma noto: frase generica; porta della radio: avviso proprio
        let m = rotctld_stopped_message(r"\\.\COM12","exit code: 2", &denied, false, || Holder::Unknown);
        assert!(m.starts_with("La porta COM12 e' occupata da un altro programma o non esiste:"), "{m}");
        let m = rotctld_stopped_message("COM4", "exit code: 2", &denied, true, || Holder::Unknown);
        assert!(m.starts_with("La porta del rotore e' la stessa della radio (COM4):"), "{m}");
    }

    #[test]
    fn other_stops_keep_the_old_text_and_the_holder_is_looked_up_only_when_needed() {
        use crate::busy_port::Holder;
        // il modello non parte per un altro motivo: nessuna frase sulla porta
        let lines = vec!["rot_init called".to_string(), "rot_open: unsupported model".to_string()];
        let m = rotctld_stopped_message("COM4", "exit code: 1", &lines, false, || Holder::Unknown);
        assert!(m.starts_with("rotctld si e' fermato (exit code: 1): "), "{m}");
        // porta di rete o vuota: mai la frase della seriale
        let m = rotctld_stopped_message("", "exit code: 2", &real_stderr("serial_open: serial port COM4 does not exist"), false, || Holder::Unknown);
        assert!(m.starts_with("rotctld si e' fermato"), "{m}");
        // la ricerca del programma parte solo per un accesso negato
        let missing = real_stderr("serial_open: serial port COM4 does not exist");
        let _ = rotctld_stopped_message("COM4", "exit code: 2", &missing, false, || panic!("non serve cercare chi tiene una porta che non esiste"));
    }

    #[test]
    fn the_whole_rotctld_output_is_kept_in_one_line_up_to_the_limit() {
        let many: Vec<String> = (0..60).map(|n| format!("riga {n} di rumore")).collect();
        let text = rotctld_text(&many);
        assert!(text.chars().count() <= RAW_ERROR_MAX + 1);
        let few = rotctld_text(&real_stderr("serial_open: serial port COM4 does not exist"));
        assert!(!few.contains('…') && few.contains("rot_register (614)") && !few.ends_with(" | "), "{few}");
        assert_eq!(STDERR_TAIL_LINES, 20);
    }

    #[test]
    fn after_five_equal_open_failures_the_retry_slows_down_and_a_success_or_new_settings_reset_it() {
        let t = Timing::REAL;
        assert_eq!(t.retry, RETRY);
        assert!(t.reconnect < t.retry, "dopo una caduta si riprova prima che dopo un'apertura non riuscita");
        let mut r = RetryTracker::default();
        for _ in 0..4 {
            assert_eq!(r.failed("errore A", t), RETRY);
        }
        assert_eq!(r.failed("errore A", t), RETRY_SLOW, "il quinto di fila");
        assert_eq!(r.failed("errore A", t), RETRY_SLOW);
        // un errore diverso riparte da capo
        assert_eq!(r.failed("errore B", t), RETRY);
        for _ in 0..3 {
            r.failed("errore B", t);
        }
        assert_eq!(r.failed("errore B", t), RETRY_SLOW);
        r.reset();
        assert_eq!(r.failed("errore B", t), RETRY, "dopo una riuscita o nuove impostazioni");
    }

    #[test]
    fn same_serial_port_ignores_case_and_the_windows_prefix() {
        assert!(same_serial_port("COM4", "com4"));
        assert!(same_serial_port(r"\\.\COM4", "COM4"));
        assert!(same_serial_port(" /dev/ttyUSB0", "/dev/ttyUSB0") || !is_serial_port(" /dev/ttyUSB0"));
        assert!(!same_serial_port("COM4", "COM5"));
        assert!(!same_serial_port("COM4", ""), "una porta vuota non e' una porta");
        assert!(!same_serial_port("127.0.0.1:4533", "127.0.0.1:4533"), "gli indirizzi di rete non sono seriali");
    }
}
