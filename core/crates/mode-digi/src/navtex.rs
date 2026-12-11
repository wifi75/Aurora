//! NAVTEX in sola ricezione: avvisi ai naviganti in SITOR-B (Amtor FEC, 100 baud, 170 Hz) su 518 kHz (internazionale, in inglese),
//! 490 kHz (lingua del paese) e 4209,5 kHz (zona tropicale).
//!
//! Il ricevitore e' quello di [`crate::amtor`], usato com'e' (stesse tabelle, stessa polarita': in LSB mark e space si scambiano); qui
//! sopra c'e' solo il riconoscimento dei messaggi, come nel modo NAVTEX di fldigi 4.2.13 (`src/navtex/navtex.cxx`, GPL 3):
//! `ZCZC B1B2nn` ... testo ... `NNNN`, dove B1 e' la stazione (A-Z), B2 il tipo di messaggio (A-Z) e nn il numero (01-99, 00 = urgente).
//! Un messaggio interrotto (un nuovo `ZCZC`, il segnale perso a lungo, troppo testo) esce lo stesso, segnato come incompleto.

use crate::amtor::AmtorLink;

/// Il testo massimo di un messaggio: oltre, si chiude come incompleto.
const MAX_BODY: usize = 8000;
/// Secondi senza caratteri nuovi (a 12 kHz) dopo i quali un messaggio aperto si chiude come incompleto.
const LOST_S: usize = 30;

/// Un messaggio NAVTEX ricevuto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavtexMessage {
    /// B1: la stazione trasmittente (A-Z).
    pub station: char,
    /// B2: il tipo di messaggio (A avvisi di navigazione, B meteo, D soccorso...).
    pub subject: char,
    /// nn: il numero (0 = urgente, sempre mostrato).
    pub number: u8,
    pub text: String,
    /// `NNNN` ricevuto.
    pub complete: bool,
}

impl NavtexMessage {
    /// L'intestazione `B1B2nn` (per esempio `EA12`).
    pub fn header(&self) -> String {
        format!("{}{}{:02}", self.station, self.subject, self.number)
    }

    /// Un messaggio che un ricevitore NAVTEX non puo' scartare: avvisi di navigazione (A), meteo (B), soccorso (D) e i numeri 00.
    pub fn mandatory(&self) -> bool {
        matches!(self.subject, 'A' | 'B' | 'D') || self.number == 0
    }
}

enum State {
    Idle,
    Header(String),
    Body { station: char, subject: char, number: u8, text: String },
}

/// Riconosce i messaggi nel testo ricevuto, carattere per carattere.
pub struct NavtexParser {
    state: State,
    /// Gli ultimi caratteri fuori dai messaggi, per trovare `ZCZC`.
    window: String,
}

impl Default for NavtexParser {
    fn default() -> Self {
        Self::new()
    }
}

impl NavtexParser {
    pub fn new() -> Self {
        NavtexParser { state: State::Idle, window: String::new() }
    }

    /// Un messaggio e' aperto (dopo `ZCZC B1B2nn`, prima di `NNNN`).
    pub fn in_message(&self) -> bool {
        matches!(self.state, State::Body { .. })
    }

    /// Il testo nuovo; restituisce i messaggi chiusi.
    pub fn feed(&mut self, text: &str) -> Vec<NavtexMessage> {
        let mut out = Vec::new();
        for c in text.chars() {
            self.push(c, &mut out);
        }
        out
    }

    /// Chiude il messaggio aperto come incompleto (segnale perso).
    pub fn flush(&mut self) -> Option<NavtexMessage> {
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Body { station, subject, number, text } => Some(Self::message(station, subject, number, &text, false)),
            _ => None,
        }
    }

    fn message(station: char, subject: char, number: u8, text: &str, complete: bool) -> NavtexMessage {
        // le righe senza spazi in fondo, senza righe vuote all'inizio e alla fine
        let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
        let text = lines.join("\n").trim_matches(|c: char| c == '\n' || c == ' ').to_string();
        NavtexMessage { station, subject, number, text, complete }
    }

    fn push(&mut self, c: char, out: &mut Vec<NavtexMessage>) {
        match &mut self.state {
            State::Idle => {
                self.window.push(c);
                if self.window.len() > 8 {
                    self.window.remove(0);
                }
                if self.window.ends_with("ZCZC") {
                    self.window.clear();
                    self.state = State::Header(String::new());
                }
            }
            State::Header(h) => {
                if c.is_whitespace() {
                    if !h.is_empty() {
                        // intestazione corta: non e' un messaggio
                        self.state = State::Idle;
                    }
                    return;
                }
                h.push(c);
                if h.len() == 4 {
                    let b: Vec<char> = h.chars().collect();
                    let ok = b[0].is_ascii_uppercase() && b[1].is_ascii_uppercase() && b[2].is_ascii_digit() && b[3].is_ascii_digit();
                    self.state = if ok {
                        let number = (b[2] as u8 - b'0') * 10 + (b[3] as u8 - b'0');
                        State::Body { station: b[0], subject: b[1], number, text: String::new() }
                    } else {
                        State::Idle
                    };
                }
            }
            State::Body { station, subject, number, text } => {
                text.push(c);
                let (s, b, n) = (*station, *subject, *number);
                if text.ends_with("NNNN") {
                    let body = &text[..text.len() - 4];
                    out.push(Self::message(s, b, n, body, true));
                    self.state = State::Idle;
                } else if text.ends_with("ZCZC") {
                    let body = &text[..text.len() - 4];
                    out.push(Self::message(s, b, n, body, false));
                    self.state = State::Header(String::new());
                } else if text.len() >= MAX_BODY {
                    out.push(Self::message(s, b, n, text, false));
                    self.state = State::Idle;
                }
            }
        }
    }
}

/// Il ricevitore NAVTEX nel servizio (audio a 12 kHz): il ricevitore Amtor piu' il riconoscimento dei messaggi.
pub struct NavtexLink {
    rx: AmtorLink,
    parser: NavtexParser,
    messages: Vec<NavtexMessage>,
    /// Campioni passati senza caratteri nuovi con un messaggio aperto.
    lost: usize,
}

impl NavtexLink {
    pub fn new(centre_hz: f32, reverse: bool, afc: bool) -> Self {
        NavtexLink { rx: AmtorLink::new(centre_hz, reverse, afc), parser: NavtexParser::new(), messages: Vec::new(), lost: 0 }
    }

    /// Il testo ricevuto, come in Amtor; i messaggi chiusi si prendono con [`NavtexLink::take_messages`].
    pub fn process(&mut self, audio: &[f32]) -> String {
        let text = self.rx.process(audio);
        let mut done = self.parser.feed(&text);
        self.messages.append(&mut done);
        // messaggio aperto senza caratteri nuovi o con le coppie buone sparite (sotto -9 dB, la soglia di spegnimento dell'AFC di Amtor):
        // il ricevitore di Amtor puo' restare agganciato al rumore e scriverne qualche carattere
        if self.parser.in_message() && (text.is_empty() || self.rx.snr_db() < -9.0) {
            self.lost += audio.len();
            if self.lost >= LOST_S * 12_000 {
                self.messages.extend(self.parser.flush());
                self.lost = 0;
            }
        } else {
            self.lost = 0;
        }
        text
    }

    pub fn take_messages(&mut self) -> Vec<NavtexMessage> {
        std::mem::take(&mut self.messages)
    }

    pub fn frequency(&self) -> f32 {
        self.rx.frequency()
    }

    pub fn snr_db(&self) -> f32 {
        self.rx.snr_db()
    }

    pub fn signal(&self) -> (f32, bool) {
        self.rx.signal()
    }

    pub fn steer(&mut self, hz: f32) {
        self.rx.steer(hz);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::amtor::AmtorTx;

    const RATE: f64 = 12_000.0;

    /// Il trasmettitore SITOR-B di Amtor a 1000 Hz (come un ricevitore NAVTEX in USB con la portante 1 kHz sotto).
    fn on_air(text: &str, reverse: bool) -> Vec<f32> {
        let mut a = vec![0.0_f32; 3000];
        a.extend(AmtorTx::new(RATE, 1000.0, 0.5, reverse).transmit(text.as_bytes()));
        a.extend(vec![0.0_f32; 6000]);
        a
    }

    fn receive(audio: &[f32], reverse: bool) -> Vec<NavtexMessage> {
        let mut l = NavtexLink::new(1000.0, reverse, false);
        let mut out = Vec::new();
        for b in audio.chunks(600) {
            l.process(b);
            out.extend(l.take_messages());
        }
        out
    }

    const MSG: &str = "ZCZC EA12\n101200 UTC DEC 26\nGALE WARNING. IU3ABC TEST.\nNNNN\n";

    #[test]
    fn intestazione_e_testo() {
        let mut p = NavtexParser::new();
        let m = p.feed("RUMORE ZCZC EA12\nRIGA 1  \nRIGA 2\n\nNNNN ALTRO");
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].station, m[0].subject, m[0].number), ('E', 'A', 12));
        assert_eq!(m[0].text, "RIGA 1\nRIGA 2");
        assert!(m[0].complete && m[0].mandatory());
        assert_eq!(m[0].header(), "EA12");
    }

    #[test]
    fn intestazioni_sbagliate_e_messaggi_interrotti() {
        let mut p = NavtexParser::new();
        assert!(p.feed("ZCZC E1 TESTO NNNN ZCZC 12AB NNNN").is_empty());
        let m = p.feed("ZCZC FE01 PRIMO ZCZC GK00 SECONDO NNNN");
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].header().as_str(), m[0].text.as_str(), m[0].complete, m[0].mandatory()), ("FE01", "PRIMO", false, false));
        assert_eq!((m[1].header().as_str(), m[1].text.as_str(), m[1].complete, m[1].mandatory()), ("GK00", "SECONDO", true, true));
        p.feed("ZCZC SD03 SOCCORSO A META'");
        let m = p.flush();
        assert!(m.as_ref().is_some_and(|m| !m.complete && m.text == "SOCCORSO A META'" && m.mandatory()), "{m:?}");
        assert!(p.flush().is_none());
    }

    /// Dall'onda del trasmettitore SITOR-B al messaggio, dritto e invertito (radio in LSB).
    #[test]
    fn dall_onda_al_messaggio() {
        for rev in [false, true] {
            let m = receive(&on_air(MSG, rev), rev);
            assert_eq!(m.len(), 1, "rev {rev}: {m:?}");
            assert_eq!((m[0].station, m[0].subject, m[0].number, m[0].complete), ('E', 'A', 12, true));
            assert_eq!(m[0].text, "101200 UTC DEC 26\nGALE WARNING. IU3ABC TEST.");
        }
    }

    #[test]
    fn due_messaggi_di_fila() {
        let text = format!("{MSG}ZCZC KE05\nFORECAST SEA AREA 1\nNNNN\n");
        let m = receive(&on_air(&text, false), false);
        let h: Vec<String> = m.iter().map(NavtexMessage::header).collect();
        assert_eq!(h, ["EA12", "KE05"]);
        assert_eq!(m[1].text, "FORECAST SEA AREA 1");
    }

    /// Il segnale sparisce a meta' e resta il rumore: dopo il tempo di attesa il messaggio esce incompleto.
    #[test]
    fn segnale_perso_a_meta() {
        let mut a = on_air("ZCZC OB07\nWIND NW 6\n", false);
        // rumore gaussiano (xorshift e Box-Muller), come nelle prove di Amtor
        let mut x = 0x9e37_79b9_7f4a_7c15_u64;
        let mut uniform = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            ((x >> 11) as f64 + 0.5) / (1u64 << 53) as f64
        };
        for _ in 0..12_000 * (LOST_S + 5) {
            let g = (-2.0 * uniform().ln()).sqrt() * (2.0 * std::f64::consts::PI * uniform()).cos();
            a.push((0.05 * g) as f32);
        }
        let m = receive(&a, false);
        assert_eq!(m.len(), 1, "{m:?}");
        // dopo la fine il rumore puo' lasciare qualche carattere in coda: conta l'inizio
        assert_eq!((m[0].header().as_str(), m[0].complete), ("OB07", false));
        assert!(m[0].text.starts_with("WIND NW 6"), "{:?}", m[0].text);
    }
}
