//! La CW con una linea DTR o RTS di una porta seriale (#250). Aurora sa i tempi della CW (punto, linea, pausa) e preme il tasto della radio
//! alzando e abbassando la linea; la radio fa il resto (con «USB Keying (CW)» sulla linea scelta, per esempio IC-7300 MkII). La
//! sessione, l'eco e Esc sono quelli del CW via TCI (`tcicw.rs`): questa porta finta riceve il testo a pezzi e lo suona.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

use rig_control::cwline::{CwLineConfig, KeyLink};

use super::{DigiTxPort, lock};
use crate::cw::{signs_of, unit_seconds};

/// Ogni quanto si guarda se e' arrivato uno stop durante un'attesa.
const SLICE: Duration = Duration::from_millis(5);

enum Cmd {
    /// Il testo, la velocita' e la generazione in cui e' stato mandato: dopo uno stop i testi vecchi si saltano.
    Text(String, u32, u64),
    Stop,
}

/// La «porta di trasmissione» della CW a linea: `cw_text` mette il testo in coda, un thread preme e rilascia il tasto con i tempi giusti.
pub(super) struct LineKeyPort {
    cmds: Mutex<Sender<Cmd>>,
    generation: Arc<AtomicU64>,
    error: Arc<Mutex<Option<String>>>,
}

/// Apre la porta con le impostazioni e avvia il thread del tasto.
pub(super) fn open(cfg: &CwLineConfig) -> Result<Arc<dyn DigiTxPort>, String> {
    let link = rig_control::cwline::open(cfg)?;
    Ok(Arc::new(LineKeyPort::with_link(link)))
}

impl LineKeyPort {
    pub(super) fn with_link(link: Box<dyn KeyLink>) -> Self {
        let (tx, rx) = mpsc::channel();
        let generation = Arc::new(AtomicU64::new(0));
        let error = Arc::new(Mutex::new(None));
        let (g, e) = (Arc::clone(&generation), Arc::clone(&error));
        let spawned = std::thread::Builder::new().name("aurora-line-cw".into()).spawn(move || worker(link, &rx, &g, &e));
        if let Err(err) = spawned {
            *lock(&error) = Some(format!("thread del tasto non avviato: {err}"));
        }
        LineKeyPort { cmds: Mutex::new(tx), generation, error }
    }
}

impl DigiTxPort for LineKeyPort {
    fn start(&self, _wave: Vec<f32>) -> Result<(), String> {
        Err("la CW a linea manda solo testo".into())
    }

    fn halt(&self) {
        self.cw_text_stop();
    }

    fn is_busy(&self) -> bool {
        false
    }

    fn cw_text(&self, text: &str, wpm: u32) -> Result<(), String> {
        if let Some(e) = lock(&self.error).clone() {
            return Err(e);
        }
        let g = self.generation.load(Ordering::SeqCst);
        lock(&self.cmds).send(Cmd::Text(text.to_string(), wpm, g)).map_err(|_| "il tasto della CW si e' fermato".to_string())
    }

    fn cw_text_stop(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        let _ = lock(&self.cmds).send(Cmd::Stop);
    }
}

fn worker(mut link: Box<dyn KeyLink>, rx: &Receiver<Cmd>, generation: &AtomicU64, error: &Mutex<Option<String>>) {
    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::Stop => {
                let _ = link.set(false);
            }
            Cmd::Text(text, wpm, g) => {
                if g != generation.load(Ordering::SeqCst) {
                    continue;
                }
                if let Err(e) = play(link.as_mut(), &text, wpm, g, generation) {
                    tracing::warn!("CW a linea: {e}");
                    *lock(error) = Some(e);
                    break;
                }
            }
        }
    }
    // il tasto non resta mai premuto
    let _ = link.set(false);
}

/// Aspetta `d`, ma esce subito (falso) se nel frattempo c'e' stato uno stop.
fn wait(d: Duration, g: u64, generation: &AtomicU64) -> bool {
    let end = Instant::now() + d;
    loop {
        if g != generation.load(Ordering::SeqCst) {
            return false;
        }
        let now = Instant::now();
        if now >= end {
            return true;
        }
        std::thread::sleep((end - now).min(SLICE));
    }
}

/// Suona il testo: punto = 1 unita', linea = 3, 1 di pausa fra gli elementi, 3 fra le lettere, 7 fra le parole.
fn play(link: &mut dyn KeyLink, text: &str, wpm: u32, g: u64, generation: &AtomicU64) -> Result<(), String> {
    let unit = Duration::from_secs_f64(unit_seconds(wpm as f32));
    let bytes: Vec<u8> = text.chars().map(|c| if (c as u32) < 256 { c as u32 as u8 } else { b'?' }).collect();
    for sign in signs_of(&bytes) {
        let Some(pattern) = sign else {
            // fra le parole: 3 dopo la lettera + 4
            if !wait(unit * 4, g, generation) {
                return Ok(());
            }
            continue;
        };
        for element in pattern.bytes() {
            link.set(true)?;
            let on = if element == b'-' { 3 } else { 1 };
            let kept = wait(unit * on, g, generation);
            link.set(false)?;
            if !kept || !wait(unit, g, generation) {
                return Ok(());
            }
        }
        // fra le lettere: 1 (gia' fatta) + 2
        if !wait(unit * 2, g, generation) {
            return Ok(());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use rig_control::cwline::fake::FakeLine;

    use super::*;

    /// Le durate (ms) in cui il tasto e' stato premuto, dai cambi registrati.
    fn presses(line: &FakeLine) -> Vec<f64> {
        let ch = lock(&line.changes).clone();
        let mut out = Vec::new();
        let mut down_at: Option<Instant> = None;
        for (down, at) in ch {
            match (down, down_at) {
                (true, None) => down_at = Some(at),
                (false, Some(t)) => {
                    out.push(at.duration_since(t).as_secs_f64() * 1000.0);
                    down_at = None;
                }
                _ => {}
            }
        }
        out
    }

    fn wait_until(f: impl Fn() -> bool) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(5) {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn una_lettera_suona_punti_e_linee_con_i_tempi_giusti() {
        let line = FakeLine::default();
        let port = LineKeyPort::with_link(Box::new(line.clone()));
        // 30 wpm: unita' di 40 ms. «A» = punto + linea, «N» = linea + punto
        port.cw_text("AN", 30).expect("testo");
        assert!(wait_until(|| presses(&line).len() >= 4));
        let p = presses(&line);
        let unit = 40.0;
        for (got, want) in p.iter().zip([1.0, 3.0, 3.0, 1.0]) {
            assert!((got - want * unit).abs() < 25.0, "durate {p:?}");
        }
    }

    #[test]
    fn lo_stop_rilascia_il_tasto_e_salta_il_testo_in_coda() {
        let line = FakeLine::default();
        let port = LineKeyPort::with_link(Box::new(line.clone()));
        port.cw_text("OOOOOOOOOO", 10).expect("testo");
        std::thread::sleep(Duration::from_millis(150));
        port.cw_text_stop();
        port.cw_text("E", 60).expect("testo");
        assert!(wait_until(|| lock(&line.changes).last().is_some_and(|(down, _)| !down)));
        std::thread::sleep(Duration::from_millis(300));
        let ch = lock(&line.changes).clone();
        assert!(ch.last().is_some_and(|(down, _)| !down), "il tasto e' rimasto premuto");
        // dopo lo stop suona solo la «E» (un punto): al massimo qualche cambio in piu' del primo tratto
        assert!(ch.len() < 20, "troppi cambi: {}", ch.len());
    }
}
