//! Guadagno automatico fatto da Aurora (#191): al posto dell'AGC del chip del sintonizzatore, che con una buona antenna porta il
//! convertitore a 8 bit a saturare, si misura l'IQ che arriva davvero e si sceglie un gradino della tabella dei guadagni manuali.
//!
//! Regole:
//! - scende subito (uno o due gradini) se una parte dei campioni tocca il fondo scala;
//! - sale di un gradino alla volta, solo dopo una finestra lunga senza nessun campione al limite e con il picco che, alzato del
//!   gradino dopo, resta sotto il fondo scala con un margine: cosi' a livello costante non si oscilla mai;
//! - dopo ogni cambio si ignorano i campioni per un momento (i trasferimenti USB gia' in corsa hanno ancora il guadagno di prima);
//! - dopo una discesa per saturazione si aspetta di piu' prima di risalire (i segnali a raffica come l'FT8 ogni 15 s);
//! - l'indice resta sempre dentro la tabella.
//!
//! Il tempo si conta in campioni, non con l'orologio: le prove sono esatte e non dipendono dalla velocita' del PC.

use num_complex::Complex32;

use crate::worker::CLIP_AT;

/// Sopra questa parte di campioni al limite in un blocco si scende di un gradino.
const CLIP_DOWN: f32 = 1e-3;
/// Sopra questa parte si scende di due gradini.
const CLIP_HEAVY: f32 = 2e-2;
/// Secondi ignorati dopo ogni cambio di guadagno.
const SETTLE_S: f64 = 0.5;
/// Durata della finestra di misura prima di poter salire (secondi): piu' di un periodo dell'FT8.
const RAISE_WINDOW_S: f64 = 20.0;
/// Dopo una discesa per saturazione non si sale per questi secondi.
const RAISE_COOLDOWN_S: f64 = 60.0;
/// Margine (dB) che il picco deve lasciare sotto il fondo scala dopo il gradino in piu'.
const HEADROOM_DB: f32 = 3.0;
/// Si sale solo se la potenza media e' sotto questo valore (dBFS).
const RMS_CEIL_DB: f32 = -15.0;
/// Il guadagno di partenza (dB): a meta' tabella, prudente.
const START_DB: f32 = 28.0;

/// Il regolatore: tabella dei guadagni (crescente) e stato della misura.
#[derive(Clone, Debug)]
pub struct SoftAgc {
    steps: Vec<f32>,
    idx: usize,
    settle_left: u64,
    cooldown_left: u64,
    win_n: u64,
    win_peak: f32,
    win_clipped: u64,
    win_power: f64,
}

impl SoftAgc {
    /// Un regolatore sulla tabella `steps` (dB, ordinata e non vuota), partendo dal gradino piu' vicino a 28 dB senza superarlo.
    /// `None` se la tabella e' vuota.
    pub fn new(steps: &[f32]) -> Option<SoftAgc> {
        let mut steps: Vec<f32> = steps.iter().copied().filter(|g| g.is_finite()).collect();
        steps.sort_by(f32::total_cmp);
        steps.dedup();
        if steps.is_empty() {
            return None;
        }
        let idx = steps.iter().rposition(|&g| g <= START_DB).unwrap_or(0);
        Some(SoftAgc { steps, idx, settle_left: 0, cooldown_left: 0, win_n: 0, win_peak: 0.0, win_clipped: 0, win_power: 0.0 })
    }

    /// Il gradino attuale.
    pub fn index(&self) -> usize {
        self.idx
    }

    /// Il guadagno attuale (dB).
    pub fn gain_db(&self) -> f32 {
        self.steps[self.idx]
    }

    /// Da chiamare subito dopo aver impostato il guadagno alla chiavetta: i primi campioni si ignorano.
    pub fn settle(&mut self, sample_rate: u32) {
        self.settle_left = seconds(SETTLE_S, sample_rate);
        self.reset_window();
    }

    fn reset_window(&mut self) {
        self.win_n = 0;
        self.win_peak = 0.0;
        self.win_clipped = 0;
        self.win_power = 0.0;
    }

    fn change(&mut self, idx: usize, sample_rate: u32) -> Option<usize> {
        if idx == self.idx {
            return None;
        }
        self.idx = idx;
        self.settle(sample_rate);
        Some(idx)
    }

    /// Misura un blocco IQ; ritorna il nuovo gradino se il guadagno va cambiato.
    pub fn feed(&mut self, block: &[Complex32], sample_rate: u32) -> Option<usize> {
        let n = block.len() as u64;
        if n == 0 {
            return None;
        }
        self.cooldown_left = self.cooldown_left.saturating_sub(n);
        if self.settle_left > 0 {
            self.settle_left = self.settle_left.saturating_sub(n);
            return None;
        }
        let (mut peak, mut clipped, mut power) = (0.0f32, 0u64, 0.0f64);
        for z in block {
            let p = z.re.abs().max(z.im.abs());
            peak = peak.max(p);
            if p >= CLIP_AT {
                clipped += 1;
            }
            power += f64::from(z.re * z.re + z.im * z.im);
        }
        let part = clipped as f32 / n as f32;
        if part >= CLIP_DOWN {
            if self.idx == 0 {
                self.reset_window();
                return None;
            }
            let down = if part >= CLIP_HEAVY { 2 } else { 1 };
            self.cooldown_left = seconds(RAISE_COOLDOWN_S, sample_rate);
            return self.change(self.idx.saturating_sub(down), sample_rate);
        }
        self.win_n += n;
        self.win_peak = self.win_peak.max(peak);
        self.win_clipped += clipped;
        self.win_power += power;
        if self.win_n < seconds(RAISE_WINDOW_S, sample_rate) {
            return None;
        }
        let peak_db = if self.win_peak > 1e-9 { 20.0 * self.win_peak.log10() } else { -120.0 };
        let mean = self.win_power / self.win_n as f64;
        let mean_db = if mean > 1e-12 { (10.0 * mean.log10()) as f32 } else { -120.0 };
        let clean = self.win_clipped == 0;
        self.reset_window();
        let next = self.idx + 1;
        if self.cooldown_left == 0
            && clean
            && next < self.steps.len()
            && peak_db + (self.steps[next] - self.steps[self.idx]) + HEADROOM_DB < 0.0
            && mean_db < RMS_CEIL_DB
        {
            return self.change(next, sample_rate);
        }
        None
    }
}

fn seconds(s: f64, sample_rate: u32) -> u64 {
    (s * f64::from(sample_rate.max(1))) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    // frequenza bassa: le prove simulano minuti di ricezione in poco tempo (le regole contano i secondi, non i blocchi)
    const RATE: u32 = 4_800;
    const BLOCK: usize = 480;

    /// La tabella dei gradini della chiavetta.
    fn table() -> Vec<f32> {
        crate::rtl::GAIN_STEPS_DB.to_vec()
    }

    /// Un blocco con un'onda di ampiezza `amp` (tagliata al fondo scala come il convertitore).
    fn tone(amp: f32) -> Vec<Complex32> {
        (0..BLOCK)
            .map(|k| {
                let z = Complex32::from_polar(amp, k as f32 * 0.37);
                Complex32::new(z.re.clamp(-1.0, 1.0), z.im.clamp(-1.0, 1.0))
            })
            .collect()
    }

    /// Simula la chiavetta: un segnale d'antenna che con il guadagno `g` dB arriva con ampiezza `base * 10^(g/20)`.
    fn run(agc: &mut SoftAgc, base: f32, seconds: f64) -> Vec<usize> {
        let blocks = (seconds * f64::from(RATE) / BLOCK as f64) as usize;
        let mut changes = Vec::new();
        for _ in 0..blocks {
            let amp = base * 10f32.powf(agc.gain_db() / 20.0);
            if let Some(i) = agc.feed(&tone(amp), RATE) {
                changes.push(i);
            }
        }
        changes
    }

    #[test]
    fn starts_in_the_middle_and_rejects_an_empty_table() {
        assert!(SoftAgc::new(&[]).is_none());
        let agc = SoftAgc::new(&table()).unwrap();
        assert!(agc.gain_db() <= START_DB && agc.gain_db() > START_DB - 3.0, "{}", agc.gain_db());
    }

    #[test]
    fn clipping_lowers_at_once() {
        let mut agc = SoftAgc::new(&table()).unwrap();
        let start = agc.index();
        assert_eq!(agc.feed(&tone(1.5), RATE), Some(start - 2), "molto saturo: due gradini");
        // dopo un cambio i blocchi ancora saturi (in viaggio sull'USB) non contano
        assert_eq!(agc.feed(&tone(1.5), RATE), None);
        let mut agc = SoftAgc::new(&table()).unwrap();
        let mut light = tone(0.5);
        for z in light.iter_mut().step_by(500) {
            *z = Complex32::new(1.0, 0.0);
        }
        assert_eq!(agc.feed(&light, RATE), Some(start - 1), "poco saturo: un gradino");
    }

    #[test]
    fn a_single_clip_burst_lowers_one_step_only() {
        let mut agc = SoftAgc::new(&table()).unwrap();
        let start = agc.index();
        let mut light = tone(0.3);
        for z in light.iter_mut().step_by(500) {
            *z = Complex32::new(1.0, 0.0);
        }
        let mut changes = Vec::new();
        // mezzo secondo di raffica (meno del tempo di assestamento), poi segnale pulito per 30 s: un gradino solo, e niente risalita
        for _ in 0..4 {
            changes.extend(agc.feed(&light, RATE));
        }
        changes.extend(run(&mut agc, 1e-6, 30.0));
        assert_eq!(changes, vec![start - 1]);
    }

    #[test]
    fn a_weak_signal_rises_slowly() {
        let mut agc = SoftAgc::new(&table()).unwrap();
        let start = agc.index();
        assert!(run(&mut agc, 1e-4, RAISE_WINDOW_S - 1.0).is_empty(), "prima della finestra non si sale");
        let changes = run(&mut agc, 1e-4, 1.0);
        assert_eq!(changes, vec![start + 1], "un gradino alla fine della finestra");
        // in 100 s al massimo cinque gradini
        let changes = run(&mut agc, 1e-4, 100.0);
        assert!(changes.len() <= 5 && !changes.is_empty(), "{changes:?}");
    }

    #[test]
    fn stays_inside_the_table() {
        let t = table();
        let mut agc = SoftAgc::new(&t).unwrap();
        // segnale nullo: sale fino in cima e si ferma
        run(&mut agc, 0.0, 2_000.0);
        assert_eq!(agc.index(), t.len() - 1);
        assert!(run(&mut agc, 0.0, 100.0).is_empty());
        // saturazione continua: scende fino in fondo e si ferma
        run(&mut agc, 10.0, 100.0);
        assert_eq!(agc.index(), 0);
        assert!(run(&mut agc, 10.0, 10.0).is_empty());
    }

    #[test]
    fn a_steady_level_settles_without_oscillating() {
        for base in [1e-3f32, 3e-3, 1e-2, 3e-2] {
            let mut agc = SoftAgc::new(&table()).unwrap();
            // si assesta in qualche minuto
            run(&mut agc, base, 1_200.0);
            let settled = agc.index();
            let changes = run(&mut agc, base, 600.0);
            assert!(changes.is_empty(), "base {base}: {changes:?}");
            assert_eq!(agc.index(), settled);
            // e alla fine il picco non tocca il fondo scala
            assert!(base * 10f32.powf(agc.gain_db() / 20.0) < CLIP_AT, "base {base}");
        }
    }

    #[test]
    fn hysteresis_after_clipping_waits_before_rising() {
        let mut agc = SoftAgc::new(&table()).unwrap();
        let start = agc.index();
        assert_eq!(agc.feed(&tone(1.5), RATE), Some(start - 2));
        // segnale debole subito dopo: per il tempo di attesa non si risale
        assert!(run(&mut agc, 1e-5, RAISE_COOLDOWN_S - 1.0).is_empty());
        assert!(!run(&mut agc, 1e-5, RAISE_WINDOW_S + 2.0).is_empty());
    }
}
