//! JTTY (WSJT-X 3.3.0, GPL 3) nel servizio dei modi testuali: tastiera a tastiera in 4-GFSK a 31,25 baud, trame da 1,888 s. Codice, toni,
//! onda e ricezione stanno nel crate `jt` (modulo `jtty`, vedi `docs/analisi-jtty.md`); qui il ricevitore a flusso e il trasmettitore a
//! flusso, entrambi a 12 kHz.
//!
//! La frequenza e' quella del tono piu' basso (come in WSJT-X). Il segnale e' sempre in banda laterale superiore: la radio in LSB non e'
//! prevista e il parametro `lsb` non conta.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, TrySendError, sync_channel};
use std::time::{Duration, Instant};

use jt::jtty::pack::{Profile, pack_text};
use jt::jtty::rx::{FrameHit, Options, decode_frames};
use jt::jtty::source::Kind;
use jt::jtty::wave::{FRAME_SAMPLES, NSPS, gfsk_wave};
use serde::Serialize;

/// Tolleranza di frequenza di base (Hz) attorno a quella scelta (come «F Tol» di WSJT-X).
pub const DEFAULT_TOL_HZ: f32 = 50.0;
/// L'AFC non sposta il ricevitore: cerca da solo entro la tolleranza.
pub const AFC_LIMIT_HZ: f32 = 0.0;
/// Si prova a decodificare ogni mezza trama.
const HOP: usize = FRAME_SAMPLES / 2;
/// Quanto audio si tiene: tre trame.
const KEEP: usize = 3 * FRAME_SAMPLES;
/// Margine prima del punto gia' esaminato (campioni).
const BACK: usize = 4_000;

/// Una riga di ricezione recente (un messaggio che cresce trama per trama), per le etichette sulla cascata.
#[derive(Clone, Debug, Serialize)]
pub struct JttyLine {
    /// Il testo ricevuto finora.
    pub text: String,
    /// La frequenza del tono piu' basso (Hz).
    pub freq_hz: f32,
    /// Il bit di fine messaggio e' arrivato.
    pub complete: bool,
    /// Secondi dall'ultima trama.
    pub age_s: f32,
}

/// Quanto a lungo si ricorda una riga (s).
const LINE_HOLD_S: f32 = 60.0;

/// L'ora UTC come HHMMSS.
fn utc_hms() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) % 86_400;
    format!("{:02}{:02}{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

/// Un lavoro per il thread di decodifica: l'audio da esaminare e le opzioni.
struct Job {
    buf: Vec<f32>,
    base: usize,
    opts: Options,
}

/// Il risultato di un lavoro: le trame trovate (in ordine di tempo) e la base dell'audio esaminato.
struct Done {
    hits: Vec<FrameHit>,
    base: usize,
}

/// Il thread che decodifica: la decodifica (migliaia di FFT) non deve fermare il thread di ricezione e la cascata.
struct Worker {
    jobs: SyncSender<Job>,
    done: Receiver<Done>,
    busy: bool,
}

impl Worker {
    fn spawn() -> Option<Worker> {
        let (jobs, job_rx) = sync_channel::<Job>(1);
        let (done_tx, done) = sync_channel::<Done>(2);
        std::thread::Builder::new()
            .name("jtty-decode".into())
            .spawn(move || {
                while let Ok(job) = job_rx.recv() {
                    let mut hits = decode_frames(&job.buf, &job.opts);
                    hits.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));
                    if done_tx.send(Done { hits, base: job.base }).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Worker { jobs, done, busy: false })
    }
}

/// Il ricevitore a flusso: ogni mezza trama decodifica l'audio nuovo e restituisce il testo delle trame trovate.
pub struct JttyLink {
    centre_hz: f32,
    tol_hz: f32,
    buf: Vec<f32>,
    /// Posizione assoluta (campioni dall'inizio) del primo campione di `buf`.
    base: usize,
    total: usize,
    last_run: usize,
    seen: VecDeque<(i64, f32)>,
    /// L'ultima trama mostrata: posizione assoluta, frequenza e se il messaggio e' rimasto aperto.
    last: Option<(i64, f32, bool)>,
    last_snr: f32,
    last_hit: usize,
    level: f32,
    lines: VecDeque<(JttyLine, usize)>,
    /// Il thread di decodifica (`None`: si decodifica nel thread di chi chiama, come nelle prove).
    worker: Option<Worker>,
    last_warn: Option<Instant>,
}

impl JttyLink {
    /// Il ricevitore che decodifica nel thread di chi chiama (deterministico: per le prove).
    pub fn new(centre_hz: f32) -> Self {
        JttyLink {
            worker: None,
            last_warn: None,
            centre_hz,
            tol_hz: DEFAULT_TOL_HZ,
            buf: Vec::new(),
            base: 0,
            total: 0,
            last_run: 0,
            seen: VecDeque::new(),
            last: None,
            last_snr: -30.0,
            last_hit: 0,
            level: -90.0,
            lines: VecDeque::new(),
        }
    }

    /// Il ricevitore con un thread di decodifica a parte: `process` non aspetta la decodifica, il testo arriva con qualche istante di ritardo.
    pub fn spawn(centre_hz: f32) -> Self {
        let mut l = JttyLink::new(centre_hz);
        l.worker = Worker::spawn();
        l
    }

    /// Il testo nuovo: ogni trama decodificata (atomo strutturato e uno spazio, oppure i cinque caratteri del testo libero); il bit di
    /// fine messaggio e un cambio di stazione chiudono la riga.
    pub fn process(&mut self, audio: &[f32]) -> String {
        let mut out = String::new();
        if let Some(w) = &mut self.worker {
            let mut ready = Vec::new();
            loop {
                match w.done.try_recv() {
                    Ok(d) => {
                        w.busy = false;
                        ready.push(d);
                    }
                    Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
                }
            }
            for d in ready {
                self.absorb(d.hits, d.base, &mut out);
            }
        }
        if audio.is_empty() {
            return out;
        }
        let rms = (audio.iter().map(|v| v * v).sum::<f32>() / audio.len() as f32).sqrt();
        self.level = (20.0 * rms.max(1e-5).log10()).max(-90.0);
        self.buf.extend_from_slice(audio);
        self.total += audio.len();
        if self.buf.len() > KEEP {
            let cut = self.buf.len() - KEEP;
            self.buf.drain(..cut);
            self.base += cut;
        }
        if self.total - self.last_run < HOP || self.buf.len() < FRAME_SAMPLES {
            return out;
        }
        if self.worker.as_ref().is_some_and(|w| w.busy) {
            // la decodifica precedente non e' finita: si riprova al prossimo blocco; se resta indietro oltre il margine l'audio vecchio va perso
            if self.total - self.last_run > KEEP - 2 * FRAME_SAMPLES && self.last_warn.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
                tracing::warn!("JTTY: la decodifica non tiene il passo con l'audio (PC lento?), trame perse");
                self.last_warn = Some(Instant::now());
            }
            return out;
        }
        let from_abs = self.last_run.saturating_sub(FRAME_SAMPLES + BACK);
        self.last_run = self.total;
        let opts = Options {
            f_min: (self.centre_hz - self.tol_hz).max(100.0),
            f_max: self.centre_hz + self.tol_hz,
            search_start: from_abs.saturating_sub(self.base),
            ..Options::default()
        };
        if let Some(w) = &mut self.worker {
            match w.jobs.try_send(Job { buf: self.buf.clone(), base: self.base, opts }) {
                Ok(()) => w.busy = true,
                Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => {}
            }
            return out;
        }
        let mut hits = decode_frames(&self.buf, &opts);
        hits.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));
        let base = self.base;
        self.absorb(hits, base, &mut out);
        out
    }

    /// Per le prove: aspetta la fine della decodifica in corso e ne raccoglie il testo.
    #[cfg(test)]
    fn wait(&mut self) -> String {
        let mut out = String::new();
        if let Some(w) = &mut self.worker
            && w.busy
            && let Ok(d) = w.done.recv_timeout(Duration::from_secs(300))
        {
            w.busy = false;
            self.absorb(d.hits, d.base, &mut out);
        }
        out
    }

    /// Le trame trovate da una decodifica dell'audio che cominciava a `base`: quelle gia' viste si saltano, le altre vanno nelle righe.
    fn absorb(&mut self, hits: Vec<FrameHit>, base: usize, out: &mut String) {
        for h in hits {
            let abs = base as i64 + (h.time_s * 12_000.0).round() as i64;
            if self.seen.iter().any(|&(s, f)| (s - abs).abs() < NSPS as i64 * 3 && (f - h.freq_hz).abs() < 10.0) {
                continue;
            }
            self.seen.push_back((abs, h.freq_hz));
            while self.seen.len() > 64 {
                self.seen.pop_front();
            }
            self.show(&h, abs, out);
        }
    }

    fn show(&mut self, h: &FrameHit, abs: i64, out: &mut String) {
        let mut piece = h.text.clone();
        if h.atom.kind != Kind::Text5 {
            piece.push(' ');
        }
        let continues = self.last.is_some_and(|(pos, freq, open)| {
            open && (abs - pos - FRAME_SAMPLES as i64).abs() <= (FRAME_SAMPLES / 2) as i64 && (freq - h.freq_hz).abs() <= 20.0
        });
        if !continues {
            if self.last.is_some_and(|(_, _, open)| open) {
                while out.ends_with(' ') {
                    out.pop();
                }
                out.push('\n');
            }
            out.push_str(&utc_hms());
            out.push(' ');
            self.lines.push_back((JttyLine { text: String::new(), freq_hz: h.freq_hz, complete: false, age_s: 0.0 }, self.total));
            while self.lines.len() > 24 {
                self.lines.pop_front();
            }
        }
        if let Some((line, at)) = self.lines.back_mut() {
            line.text.push_str(&piece);
            line.freq_hz = h.freq_hz;
            line.complete = h.eom;
            *at = self.total;
        }
        out.push_str(&piece);
        if h.eom {
            while out.ends_with(' ') {
                out.pop();
            }
            out.push('\n');
        }
        self.last = Some((abs, h.freq_hz, !h.eom));
        self.last_snr = h.snr_db;
        self.last_hit = self.total;
    }

    /// Le righe degli ultimi 60 s, dalla piu' vecchia.
    pub fn lines(&self) -> Vec<JttyLine> {
        self.lines
            .iter()
            .map(|(l, at)| JttyLine { age_s: (self.total - at) as f32 / 12_000.0, ..l.clone() })
            .filter(|l| l.age_s <= LINE_HOLD_S)
            .collect()
    }

    pub fn frequency(&self) -> f32 {
        self.centre_hz
    }

    /// Il rapporto del sincronismo dell'ultima trama (dB, 2500 Hz); -30 se non ne e' arrivata una da dieci secondi.
    pub fn snr_db(&self) -> f32 {
        if self.total - self.last_hit > 10 * 12_000 { -30.0 } else { self.last_snr }
    }

    pub fn signal(&self) -> (f32, bool) {
        (self.level, self.total > self.last_hit && self.total - self.last_hit < 10 * 12_000 && self.last_hit > 0)
    }

    pub fn steer(&mut self, hz: f32) {
        self.centre_hz = hz;
    }
}

/// Il trasmettitore a flusso: il testo si accumula e si impacchetta a pezzi (a parole intere) o alla fine; l'onda e' una sola, a fase
/// continua da una trama all'altra, con la rampa solo all'inizio e alla fine della trasmissione.
pub struct JttyTx {
    freq_hz: f32,
    amp: f32,
    pending: String,
    /// Tutti i toni della trasmissione in corso.
    tones: Vec<u8>,
    /// Campioni gia' consegnati.
    emitted: usize,
}

/// Lunghezza oltre la quale il testo si manda anche senza averlo finito (un messaggio sta in 80 caratteri).
const CHUNK: usize = 60;
/// Lunghezza massima di un pezzo (e di una parola): oltre si taglia anche in mezzo a una parola.
const MAX_PIECE: usize = 70;

impl JttyTx {
    pub fn new(freq_hz: f32, amp: f32) -> Self {
        JttyTx { freq_hz, amp, pending: String::new(), tones: Vec::new(), emitted: 0 }
    }

    pub fn preamble(&mut self) -> Vec<f32> {
        Vec::new()
    }

    /// Un carattere (le minuscole diventano maiuscole, a capo e tabulazioni spazi).
    pub fn char(&mut self, c: u8) -> Vec<f32> {
        let ch = match c {
            b'\n' | b'\r' | b'\t' => ' ',
            c if c.is_ascii() && !c.is_ascii_control() => char::from(c.to_ascii_uppercase()),
            _ => return Vec::new(),
        };
        if ch == ' ' && (self.pending.is_empty() || self.pending.ends_with(' ')) {
            return Vec::new();
        }
        self.pending.push(ch);
        if self.pending.len() >= CHUNK
            && let Some(cut) = self.pending.rfind(' ')
        {
            let head: String = self.pending[..cut].to_string();
            self.pending = self.pending[cut + 1..].to_string();
            return self.commit(&head, false);
        }
        // una parola senza spazi che non finisce mai: si taglia a MAX_PIECE caratteri (il testo e' tutto ASCII)
        if self.pending.len() >= MAX_PIECE {
            let head: String = self.pending[..MAX_PIECE].to_string();
            self.pending = self.pending[MAX_PIECE..].to_string();
            return self.commit(&head, false);
        }
        Vec::new()
    }

    /// In attesa: il testo rimasto parte con il bit di fine messaggio; poi silenzio (un decimo di secondo).
    pub fn idle(&mut self) -> Vec<f32> {
        let rest = std::mem::take(&mut self.pending);
        let mut out = self.commit(rest.trim(), true);
        if out.is_empty() {
            out = vec![0.0; 1_200];
        }
        out
    }

    pub fn postamble(&mut self) -> Vec<f32> {
        let rest = std::mem::take(&mut self.pending);
        self.commit(rest.trim(), true)
    }

    /// Impacchetta `text` (se `fin`, con la fine del messaggio e la chiusura della trasmissione) e consegna l'onda fino al punto che non
    /// dipende piu' dai toni a venire.
    fn commit(&mut self, text: &str, fin: bool) -> Vec<f32> {
        if !text.is_empty() {
            for part in split_text(text) {
                // Ogni pezzo e' un messaggio a se' (al piu' 80 caratteri, con il bit di fine messaggio): chi ascolta lo ricompone; l'onda
                // resta una sola, a fase continua.
                match pack_text(&part, Profile::Unknown, true) {
                    Some(p) => self.tones.extend(jt::jtty::fec::tones_of_frames(&p.frames)),
                    None => tracing::warn!("JTTY: pezzo di testo non impacchettabile, scartato ({} caratteri)", part.len()),
                }
            }
        }
        if self.tones.is_empty() {
            return Vec::new();
        }
        let wave = gfsk_wave(&self.tones, self.freq_hz);
        let upto = if fin { wave.len() } else { (self.tones.len() - 1) * NSPS };
        let mut out: Vec<f32> = wave[self.emitted.min(upto)..upto].to_vec();
        for v in &mut out {
            *v *= self.amp;
        }
        if fin {
            self.tones.clear();
            self.emitted = 0;
        } else {
            self.emitted = upto;
        }
        out
    }
}

/// Spezza un testo troppo lungo per un messaggio (80 caratteri) a parole intere.
fn split_text(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for w in text.split(' ').filter(|w| !w.is_empty()) {
        let mut w = w;
        // una parola piu' lunga di un pezzo si taglia a MAX_PIECE caratteri
        while w.len() > MAX_PIECE {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            let (head, tail) = w.split_at(w.floor_char_boundary(MAX_PIECE));
            out.push(head.to_string());
            w = tail;
        }
        if !cur.is_empty() && cur.len() + 1 + w.len() > MAX_PIECE {
            out.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Il trasmettitore del servizio a 12 kHz.
pub fn tx_12k(freq_hz: f32, amp: f32) -> JttyTx {
    JttyTx::new(freq_hz, amp)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(link: &mut JttyLink, audio: &[f32]) -> String {
        audio.chunks(4_096).map(|c| link.process(c)).collect()
    }

    #[test]
    fn parola_lunghissima_si_taglia() {
        let w = "A".repeat(200);
        let pezzi = split_text(&format!("CQ {w} 73"));
        assert!(pezzi.iter().all(|p| p.len() <= MAX_PIECE), "{pezzi:?}");
        assert_eq!(pezzi.concat().replace(' ', ""), format!("CQ{w}73"));
        let mut tx = JttyTx::new(1500.0, 0.5);
        let mut n = 0;
        for _ in 0..200 {
            n += tx.char(b'A').len();
        }
        n += tx.idle().len();
        assert!(n > 3 * 22_656, "{n}");
    }

    #[test]
    fn trasmette_e_riceve() {
        let mut tx = tx_12k(1500.0, 0.9);
        let mut audio = tx.preamble();
        for b in "CQ IU3ABC CQ".bytes() {
            audio.extend(tx.char(b));
        }
        audio.extend(tx.postamble());
        assert_eq!(audio.len(), FRAME_SAMPLES);
        let mut sil = vec![0.0f32; 12_000];
        sil.extend(audio);
        sil.extend(vec![0.0f32; 5 * 12_000]);
        let mut rx = JttyLink::new(1500.0);
        let text = feed(&mut rx, &sil);
        assert!(text.contains("CQ IU3ABC CQ"), "{text:?}");
        assert!(text.ends_with('\n'), "{text:?}");
        let lines = rx.lines();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].complete && lines[0].text.contains("CQ IU3ABC CQ") && (lines[0].freq_hz - 1500.0).abs() < 3.0, "{lines:?}");
        // la riga comincia con l'ora UTC (sei cifre)
        assert!(text.chars().take(6).all(|c| c.is_ascii_digit()), "{text:?}");
    }

    #[test]
    fn decodifica_in_thread_a_parte() {
        let mut tx = tx_12k(1500.0, 0.9);
        let mut audio = vec![0.0f32; 12_000];
        for b in "CQ IU3ABC CQ".bytes() {
            audio.extend(tx.char(b));
        }
        audio.extend(tx.postamble());
        audio.extend(vec![0.0f32; 5 * 12_000]);
        let mut rx = JttyLink::spawn(1500.0);
        // la decodifica gira a parte: l'audio si passa a tempo di decodifica, il testo arriva con i blocchi successivi
        let mut text = String::new();
        for c in audio.chunks(6_000) {
            text.push_str(&rx.process(c));
            text.push_str(&rx.wait());
        }
        assert!(text.contains("CQ IU3ABC CQ"), "{text:?}");
    }

    #[test]
    fn testo_lungo_a_pezzi() {
        let msg = "CQ IU3ABC CQ GLAD TO MEET YOU NAME TIZIANO QTH ROMA RIG IC7300 PWR 100W ANT DIPOLE UR RST 599 BTU";
        let mut tx = tx_12k(1200.0, 0.9);
        let mut audio = Vec::new();
        for b in msg.bytes() {
            audio.extend(tx.char(b));
        }
        audio.extend(tx.postamble());
        let mut buf = vec![0.0f32; 12_000];
        buf.extend(audio);
        buf.extend(vec![0.0f32; 5 * 12_000]);
        let mut rx = JttyLink::new(1200.0);
        let text = feed(&mut rx, &buf);
        let flat = text.replace('\n', " ");
        for w in ["IU3ABC", "TIZIANO", "ROMA", "DIPOLE", "BTU"] {
            assert!(flat.contains(w), "{w} in {text:?}");
        }
    }

    #[test]
    fn testo_lungo_si_ricompone_in_messaggi_completi() {
        let msg = "CQ IU3ABC CQ GLAD TO MEET YOU NAME TIZIANO QTH ROMA RIG IC7300 PWR 100W ANT DIPOLE UR RST 599 BTU AND THE WEATHER HERE IS SUNNY AND WARM 73";
        let mut tx = tx_12k(1200.0, 0.9);
        let mut audio = vec![0.0f32; 12_000];
        for b in msg.bytes() {
            audio.extend(tx.char(b));
        }
        audio.extend(tx.postamble());
        audio.extend(vec![0.0f32; 3 * 12_000]);
        let hits = jt::jtty::rx::decode_frames(&audio, &jt::jtty::rx::Options { f_min: 1100.0, f_max: 1300.0, ..Default::default() });
        let msgs = jt::jtty::rx::assemble(&hits);
        assert!(msgs.len() >= 2, "{} messaggi", msgs.len());
        assert!(msgs.iter().all(|m| m.complete && m.frames.len() <= 16 && m.text.len() <= 80), "{msgs:#?}");
        let all = msgs.iter().map(|m| m.text.as_str()).collect::<Vec<_>>().join(" ");
        for w in msg.split(' ') {
            assert!(all.contains(w), "{w} in {all:?}");
        }
    }

    #[test]
    fn silenzio_nessun_testo() {
        let mut rx = JttyLink::new(1500.0);
        assert_eq!(feed(&mut rx, &vec![0.0f32; 12_000 * 8]), "");
    }
}
