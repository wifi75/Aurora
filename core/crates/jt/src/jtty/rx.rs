//! Ricezione di JTTY: da un'audio a 12 kHz alle trame decodificate (`jtty_decode.f90` di WSJT-X 3.3.0, GPL 3, nella forma piu' semplice).
//!
//! Percorso: segnale analitico a 6 kHz; ricerca del sincronismo (13 simboli di `fec::SYNC`) a passi di 2 ms, correlando l'onda dei
//! 13 simboli e prendendo il picco nello spettro del prodotto (FFT da 8192, 0,73 Hz per punto); si accetta quando piu' di 6 toni di
//! sincronismo su 13 escono giusti e il rapporto segnale/rumore del sincronismo supera `smin`; si correlano i 46 simboli di dati con i
//! quattro toni; decodifica tail-biting a lista ([`super::fec::wava_decode`]) con controllo del bit riservato, del CRC e della grammatica.
//!
//! La «scala» di WSJT-X (blocchi coerenti da 2 e 4 simboli, mezzo simbolo), la sottrazione dei segnali gia' decodificati e la fusione delle
//! trame adiacenti non ci sono ancora: vedi `docs/analisi-jtty.md`.

use super::fec::{self, FRAME_SYMBOLS, SYNC, SYNC_SYMBOLS, TOTAL_K};
use super::source::{Atom, render_atom, unpack_atom};
use rustfft::{Fft, FftPlanner};
use rustfft::num_complex::Complex32;
use std::cell::RefCell;
use std::f64::consts::PI;
use std::sync::{Arc, OnceLock};

/// Campioni per simbolo a 6 kHz.
const NSS: usize = 192;
/// Dimensione della FFT di ricerca del sincronismo.
const NFFT: usize = 8192;
/// Passo di ricerca in campioni a 6 kHz (2 ms).
const STEP: usize = 12;
const FS6: f64 = 6000.0;
const BAUD: f64 = FS6 / NSS as f64;
/// Durata di una trama (s).
const FRAME_SECONDS: f32 = (FRAME_SYMBOLS * NSS) as f32 / FS6 as f32;

/// Opzioni della ricezione.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Banda di ricerca (Hz).
    pub f_min: f32,
    pub f_max: f32,
    /// Rapporto minimo (dB) del sincronismo per tentare la decodifica (WSJT-X: 4,6).
    pub smin: f32,
    /// Quanti candidati al massimo si provano.
    pub max_candidates: usize,
    /// Si cercano solo trame che cominciano da questo campione (a 12 kHz) in poi: per chi ascolta di continuo e ha gia' visto il resto.
    pub search_start: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options { f_min: 200.0, f_max: 3000.0, smin: 4.6, max_candidates: 200, search_start: 0 }
    }
}

/// Una trama decodificata.
#[derive(Clone, Debug)]
pub struct FrameHit {
    /// Inizio della trama (il primo simbolo di sincronismo) dall'inizio dell'audio, in secondi.
    pub time_s: f32,
    /// Frequenza del tono piu' basso (tono 0), Hz.
    pub freq_hz: f32,
    /// Rapporto segnale/rumore del sincronismo (dB).
    pub snr_db: f32,
    /// Toni di sincronismo giusti su 13.
    pub nsync: usize,
    /// I 34 bit.
    pub frame: u64,
    pub eom: bool,
    pub atom: Atom,
    /// La resa dell'atomo.
    pub text: String,
}

thread_local! {
    /// Il pianificatore delle FFT di `analytic_6k` (le dimensioni cambiano, i piani si riusano).
    static PLANNER: RefCell<FftPlanner<f32>> = RefCell::new(FftPlanner::new());
}

/// La FFT di ricerca del sincronismo, pianificata una volta sola.
fn search_fft() -> Arc<dyn Fft<f32>> {
    static FFT: OnceLock<Arc<dyn Fft<f32>>> = OnceLock::new();
    FFT.get_or_init(|| FftPlanner::<f32>::new().plan_fft_forward(NFFT)).clone()
}

/// Il segnale analitico a 6 kHz (banda 0..3 kHz) di un'audio reale a 12 kHz.
fn analytic_6k(samples: &[f32]) -> Vec<Complex32> {
    let n = samples.len().next_power_of_two().max(16);
    let m = n / 2;
    let (fwd, inv) = PLANNER.with(|p| {
        let mut p = p.borrow_mut();
        (p.plan_fft_forward(n), p.plan_fft_inverse(m))
    });
    let mut buf = vec![Complex32::new(0.0, 0.0); n];
    for (b, &s) in buf.iter_mut().zip(samples) {
        b.re = s;
    }
    fwd.process(&mut buf);
    let mut c = vec![Complex32::new(0.0, 0.0); m];
    c[..=n / 4].copy_from_slice(&buf[..=n / 4]);
    c[0] *= 0.5;
    inv.process(&mut c);
    let scale = 2.0 / n as f32;
    for v in &mut c {
        *v *= scale;
    }
    c.truncate(samples.len() / 2);
    c
}

/// I riferimenti: l'onda dei 13 simboli di sincronismo e i quattro toni di un simbolo.
fn references() -> (Vec<Complex32>, Vec<Vec<Complex32>>) {
    let mut csync = Vec::with_capacity(SYNC_SYMBOLS * NSS);
    let mut phi = 0.0f64;
    for &tone in &SYNC {
        let dphi = 2.0 * PI * BAUD * f64::from(tone) / FS6;
        for _ in 0..NSS {
            csync.push(Complex32::new(phi.cos() as f32, phi.sin() as f32));
            phi += dphi;
        }
    }
    let ctones = (0..4)
        .map(|i| {
            let dphi = 2.0 * PI * BAUD * f64::from(i) / FS6;
            (0..NSS)
                .map(|j| {
                    let p = dphi * j as f64;
                    Complex32::new(p.cos() as f32, p.sin() as f32)
                })
                .collect()
        })
        .collect();
    (csync, ctones)
}

struct Candidate {
    i0: usize,
    freq: f32,
    score: f32,
}

/// Cerca i candidati: per ogni posizione il picco (fino a tre) dello spettro del prodotto col sincronismo.
fn search(c0: &[Complex32], csync: &[Complex32], opts: &Options) -> Vec<Candidate> {
    let df = FS6 as f32 / NFFT as f32;
    let ja = ((opts.f_min / df) as usize).max(3);
    let jb = ((opts.f_max / df) as usize).min(NFFT / 2 - 3);
    let fft = search_fft();
    let need = SYNC_SYMBOLS * NSS;
    let mut out = Vec::new();
    if ja > jb || c0.len() < FRAME_SYMBOLS * NSS {
        return out;
    }
    let last = c0.len() - FRAME_SYMBOLS * NSS;
    let mut buf = vec![Complex32::new(0.0, 0.0); NFFT];
    let mut s = vec![0f32; NFFT / 2 + 1];
    let mut sm = vec![0f32; NFFT / 2 + 1];
    let guard = (40.0 / df) as usize;
    let mut i0 = (opts.search_start / 2).min(last + 1);
    i0 -= i0 % STEP;
    while i0 <= last {
        for k in 0..need {
            buf[k] = csync[k].conj() * c0[i0 + k];
        }
        for b in buf[need..].iter_mut() {
            *b = Complex32::new(0.0, 0.0);
        }
        fft.process(&mut buf);
        for j in (ja - 2)..=(jb + 2) {
            s[j] = buf[j].norm_sqr();
        }
        let mut mean = 0f32;
        for j in ja..=jb {
            sm[j] = s[j - 2] + 2.0 * s[j - 1] + 3.0 * s[j] + 2.0 * s[j + 1] + s[j + 2];
            mean += sm[j];
        }
        mean /= (jb - ja + 1) as f32;
        if mean > 0.0 {
            for _ in 0..3 {
                let (mut jbest, mut vbest) = (0usize, 0f32);
                for (j, &v) in sm.iter().enumerate().take(jb + 1).skip(ja) {
                    if v > vbest {
                        vbest = v;
                        jbest = j;
                    }
                }
                if jbest == 0 || vbest < 8.0 * mean {
                    break;
                }
                out.push(Candidate { i0, freq: jbest as f32 * df, score: vbest / mean });
                for v in &mut sm[jbest.saturating_sub(guard).max(ja)..=(jbest + guard).min(jb)] {
                    *v = 0.0;
                }
            }
        }
        i0 += STEP;
    }
    out
}

/// Porta `len` campioni da `i0` con il picco a `freq` a frequenza zero.
fn shifted(c0: &[Complex32], i0: usize, freq: f32, len: usize) -> Vec<Complex32> {
    let w = -2.0 * PI * f64::from(freq) / FS6;
    let rot = Complex32::new(w.cos() as f32, w.sin() as f32);
    let mut p = Complex32::new(1.0, 0.0);
    let mut out = Vec::with_capacity(len);
    for (k, v) in c0[i0..i0 + len].iter().enumerate() {
        out.push(*v * p);
        p *= rot;
        if k % 256 == 255 {
            p /= p.norm();
        }
    }
    out
}

fn corr(c1: &[Complex32], ctones: &[Vec<Complex32>], start: usize, tone: usize) -> Complex32 {
    let mut z = Complex32::new(0.0, 0.0);
    for (a, b) in c1[start..start + NSS].iter().zip(&ctones[tone]) {
        z += *a * b.conj();
    }
    z
}

/// Il sincronismo di una trama che comincia a `i0` con il tono 0 a `freq`: rapporto (dB) e toni giusti su 13.
fn sync_measure(c0: &[Complex32], ctones: &[Vec<Complex32>], i0: usize, freq: f32) -> (f32, usize) {
    let c1 = shifted(c0, i0, freq, SYNC_SYMBOLS * NSS);
    let (mut pt, mut pa) = (0f32, 0f32);
    let mut nsync = 0;
    for (j, &want) in SYNC.iter().enumerate() {
        let mut pow = [0f32; 4];
        for (tone, p) in pow.iter_mut().enumerate() {
            *p = corr(&c1, ctones, j * NSS, tone).norm_sqr();
        }
        let best = (0..4).max_by(|&a, &b| pow[a].total_cmp(&pow[b])).unwrap_or(0);
        if best == usize::from(want) {
            nsync += 1;
        }
        pt += pow[usize::from(want)];
        pa += pow.iter().sum::<f32>();
    }
    let pn = (pa - pt) / 3.0;
    let snr = if pn > 0.0 && pt > 0.0 { 10.0 * (pt / pn).log10() } else { -99.0 };
    (snr, nsync)
}

/// Decodifica i 46 simboli di dati della trama che comincia a `i0` con il tono 0 a `freq`.
fn decode_data(c0: &[Complex32], ctones: &[Vec<Complex32>], i0: usize, freq: f32) -> Option<u64> {
    let len = FRAME_SYMBOLS * NSS;
    if i0 + len > c0.len() {
        return None;
    }
    let c1 = shifted(c0, i0, freq, len);
    let mut energies = [[0f32; 4]; TOTAL_K];
    for (t, e) in energies.iter_mut().enumerate() {
        for (tone, v) in e.iter_mut().enumerate() {
            *v = corr(&c1, ctones, (SYNC_SYMBOLS + t) * NSS, tone).norm_sqr();
        }
    }
    let frame = fec::wava_decode(&energies, 4, 2, true)?;
    // una parola a 32 bit tutta zero non e' una trama
    (frame >> 2 != 0).then_some(frame)
}

/// Prova a decodificare la trama vicina a `i0` (campioni a 6 kHz) con il tono 0 vicino a `freq`: affina tempo e frequenza sul
/// sincronismo (griglia di +-3 ms e +-1,5 Hz), poi tenta la decodifica nei tre punti migliori. Restituisce la trama, il rapporto del
/// sincronismo e i toni di sincronismo giusti, e dove l'ha trovata.
fn try_decode(c0: &[Complex32], ctones: &[Vec<Complex32>], i0: usize, freq: f32, opts: &Options, dmax: (i32, i32)) -> Option<(u64, f32, usize, usize, f32)> {
    let len = FRAME_SYMBOLS * NSS;
    let mut grid: Vec<(f32, usize, usize, f32)> = Vec::new();
    for di in -dmax.0..=dmax.0 {
        let i = i0 as i32 + di * 6;
        if i < 0 || i as usize + len > c0.len() {
            continue;
        }
        for dj in -dmax.1..=dmax.1 {
            let f = freq + dj as f32 * 0.5;
            let (snr, nsync) = sync_measure(c0, ctones, i as usize, f);
            if nsync > 6 && snr > opts.smin {
                grid.push((snr, nsync, i as usize, f));
            }
        }
    }
    grid.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut tried: Vec<(usize, f32)> = Vec::new();
    for &(snr, nsync, i, f) in grid.iter() {
        if tried.iter().any(|&(ti, tf)| ti.abs_diff(i) < 7 && (tf - f).abs() < 0.8) {
            continue;
        }
        if tried.len() >= 3 {
            break;
        }
        tried.push((i, f));
        if let Some(frame) = decode_data(c0, ctones, i, f) {
            return Some((frame, snr, nsync, i, f));
        }
    }
    None
}

/// Decodifica tutte le trame di un'audio a 12 kHz (campioni reali, picco qualunque).
pub fn decode_frames(samples: &[f32], opts: &Options) -> Vec<FrameHit> {
    let c0 = analytic_6k(samples);
    let (csync, ctones) = references();
    let mut cands = search(&c0, &csync, opts);
    cands.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut hits: Vec<FrameHit> = Vec::new();
    let mut tried: Vec<(usize, f32)> = Vec::new();
    for cand in cands.into_iter().take(opts.max_candidates * 20) {
        if tried.len() >= opts.max_candidates {
            break;
        }
        if tried.iter().any(|&(i, f)| i.abs_diff(cand.i0) < 3 * NSS && (f - cand.freq).abs() < 20.0) {
            continue;
        }
        tried.push((cand.i0, cand.freq));
        if let Some((frame, snr, nsync, i, f)) = try_decode(&c0, &ctones, cand.i0, cand.freq, opts, (3, 3))
            && let Some((atom, eom)) = unpack_atom(frame)
            && let Some(text) = render_atom(&atom)
        {
            hits.push(FrameHit { time_s: i as f32 / FS6 as f32, freq_hz: f, snr_db: snr, nsync, frame, eom, atom, text });
        }
    }
    // Le trame di un messaggio si susseguono senza pause alla stessa frequenza: dove ne manca una tra due decodificate, o prima o dopo,
    // si riprova nel punto previsto con una griglia piu' larga.
    let mut queue: Vec<usize> = (0..hits.len()).collect();
    while let Some(k) = queue.pop() {
        let (t, f) = (hits[k].time_s, hits[k].freq_hz);
        for dir in [-1.0f32, 1.0] {
            let pred = ((t + dir * FRAME_SECONDS) * FS6 as f32).round();
            if pred < 0.0 {
                continue;
            }
            let pred = pred as usize;
            if hits.iter().any(|h| (h.time_s * FS6 as f32 - pred as f32).abs() < (3 * NSS) as f32 && (h.freq_hz - f).abs() < 30.0) {
                continue;
            }
            if let Some((frame, snr, nsync, i, f2)) = try_decode(&c0, &ctones, pred, f, opts, (4, 6))
                && let Some((atom, eom)) = unpack_atom(frame)
                && let Some(text) = render_atom(&atom)
            {
                hits.push(FrameHit { time_s: i as f32 / FS6 as f32, freq_hz: f2, snr_db: snr, nsync, frame, eom, atom, text });
                queue.push(hits.len() - 1);
            }
        }
    }
    hits.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));
    hits
}

/// Un messaggio ricomposto dalle sue trame.
#[derive(Clone, Debug)]
pub struct Message {
    /// Inizio della prima trama (s) e frequenza (Hz) della prima trama.
    pub time_s: f32,
    pub freq_hz: f32,
    /// Il migliore rapporto del sincronismo tra le trame (dB).
    pub snr_db: f32,
    /// Il testo come si mostra (spazi dentro TEXT5 al posto di `~`, senza spazi in coda).
    pub text: String,
    /// Il bit di fine messaggio e' arrivato e tutte le trame sono valide.
    pub complete: bool,
    pub frames: Vec<FrameHit>,
}

/// Unisce le trame in messaggi: una trama continua un messaggio aperto se comincia una trama dopo l'ultima (tolleranza 0,1 s) e la
/// frequenza e' entro 20 Hz; il bit di fine messaggio chiude il messaggio. Le trame vanno in ordine di tempo.
pub fn assemble(hits: &[FrameHit]) -> Vec<Message> {
    let mut msgs: Vec<(Vec<FrameHit>, bool)> = Vec::new();
    for h in hits {
        let open = msgs.iter().position(|(frames, closed)| {
            !*closed
                && frames.last().is_some_and(|l| (h.time_s - l.time_s - FRAME_SECONDS).abs() < 0.1 && (h.freq_hz - l.freq_hz).abs() < 20.0)
        });
        match open {
            Some(k) => {
                msgs[k].0.push(h.clone());
                msgs[k].1 = h.eom;
            }
            None => msgs.push((vec![h.clone()], h.eom)),
        }
    }
    msgs.into_iter()
        .map(|(frames, closed)| {
            let bits: Vec<u64> = frames.iter().map(|f| f.frame).collect();
            let (raw, valid, last) = super::source::unpack_frames(&bits);
            Message {
                time_s: frames[0].time_s,
                freq_hz: frames[0].freq_hz,
                snr_db: frames.iter().map(|f| f.snr_db).fold(f32::MIN, f32::max),
                text: super::pack::display_message(&raw),
                complete: closed && valid && last,
                frames,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jtty::pack::{Profile, pack_text};
    use crate::jtty::wave::frames_wave;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 40) as f32) / (1u64 << 24) as f32
        }
        fn gauss(&mut self) -> f32 {
            let u1 = self.next().max(1e-12);
            let u2 = self.next();
            (-2.0 * u1.ln()).sqrt() * (2.0 * std::f32::consts::PI * u2).cos()
        }
    }

    /// Un segnale JTTY a `t0_s` e `f0` con rumore gaussiano; `snr_db` e' il rapporto in 2500 Hz.
    fn mix(buf: &mut [f32], text: &str, t0_s: f32, f0: f32, snr_db: f32) {
        let p = pack_text(text, Profile::Unknown, true).unwrap();
        let w = frames_wave(&p.frames, f0);
        let start = (t0_s * 12_000.0) as usize;
        // potenza del segnale = 1/2 (ampiezza 1); rumore in 2500 Hz: sigma^2 * 2500/6000
        let sigma2 = 0.5 / 10f32.powf(snr_db / 10.0) * 6000.0 / 2500.0;
        let _ = sigma2;
        for (i, v) in w.iter().enumerate() {
            if start + i < buf.len() {
                buf[start + i] += v;
            }
        }
    }

    fn noise(len: usize, snr_db: f32, seed: u64) -> Vec<f32> {
        let sigma = (0.5 / 10f32.powf(snr_db / 10.0) * 6000.0 / 2500.0).sqrt();
        let mut r = Rng(seed);
        (0..len).map(|_| sigma * r.gauss()).collect()
    }

    #[test]
    fn un_messaggio_a_piu_trame() {
        let mut buf = noise(12_000 * 16, -10.0, 1);
        mix(&mut buf, "CQ IU3ABC CQ", 1.37, 1503.4, -10.0);
        let hits = decode_frames(&buf, &Options::default());
        assert!(hits.iter().any(|h| h.text == "CQ IU3ABC CQ" && (h.freq_hz - 1503.4).abs() < 1.5 && (h.time_s - 1.37).abs() < 0.02), "{hits:?}");
    }

    #[test]
    fn due_frasi_di_fila_e_due_stazioni() {
        let mut buf = noise(12_000 * 20, -9.0, 7);
        mix(&mut buf, "WB9XYZ 599 123", 0.9, 1100.0, -9.0);
        mix(&mut buf, "HELLO", 2.6, 2100.0, -9.0);
        let hits = decode_frames(&buf, &Options::default());
        let testi: Vec<&str> = hits.iter().map(|h| h.text.as_str()).collect();
        assert!(testi.contains(&"WB9XYZ") && testi.contains(&"599 123") && testi.contains(&"HELLO"), "{testi:?}");
    }

    #[test]
    fn messaggio_ricomposto() {
        let mut buf = noise(12_000 * 20, -9.0, 21);
        mix(&mut buf, "WB9XYZ 599 123", 1.2, 1400.0, -9.0);
        mix(&mut buf, "CQ IU3ABC CQ", 2.0, 2200.0, -9.0);
        let hits = decode_frames(&buf, &Options::default());
        let msgs = assemble(&hits);
        let testi: Vec<(&str, bool)> = msgs.iter().map(|m| (m.text.as_str(), m.complete)).collect();
        assert!(testi.contains(&("WB9XYZ 599 123", true)) && testi.contains(&("CQ IU3ABC CQ", true)), "{testi:?}");
    }

    #[test]
    fn solo_rumore_non_decodifica() {
        let buf = noise(12_000 * 20, -10.0, 99);
        let hits = decode_frames(&buf, &Options::default());
        assert!(hits.is_empty(), "{hits:?}");
    }

    #[test]
    fn banda_vuota_non_va_in_panico() {
        let buf = noise(12_000 * 6, -10.0, 7);
        let opts = Options { f_min: 10.0, f_max: 20.0, ..Options::default() };
        assert!(decode_frames(&buf, &opts).is_empty());
    }
}
