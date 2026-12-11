//! Cascata leggera per i PC con pochi processori (#186): l'audio si porta vicino ai 12 kHz di JTDX prima della trasformata, cosi' a 48 kHz la FFT
//! scende da 65536 a 16384 punti con gli stessi canali da 0,732 Hz e le stesse righe in uscita. Si accende da sola (PC lento, o coda della
//! cascata che si riempie) e sui PC normali resta spenta: la cascata e' quella di sempre.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::analyzer::F_MAX_HZ;

/// Il fattore di decimazione intero per questa frequenza: quanti campioni d'ingresso per uno in uscita, con l'uscita a non meno di 12 kHz
/// (Nyquist a 6 kHz, sopra i 5 kHz mostrati). 1 = nessun vantaggio (ingressi sotto i 24 kHz).
pub(crate) fn decimation_factor(rate: u32) -> usize {
    (rate / 12_000).max(1) as usize
}

/// Coefficienti del passa-basso prima della decimazione: seno cardinale con finestra di Blackman (attenuazione di circa 58 dB fuori banda),
/// banda passante fino a 5000 Hz, banda attenuata da `rate/d - 5000` Hz in su (quello che si ripiega cade sopra i 5000 Hz, fuori dalla cascata).
/// Guadagno 1 in continua: toni e rumore dentro la banda restano allo stesso livello.
pub(crate) fn lowpass_taps(rate: u32, d: usize) -> Vec<f32> {
    let rate = f64::from(rate);
    let out = rate / d as f64;
    let pass = f64::from(F_MAX_HZ);
    let stop = (out - pass).max(pass + 500.0);
    let cutoff = (pass + stop) / 2.0 / rate;
    // Blackman: transizione di circa 5,5 / N della frequenza di campionamento (6 per avere margine)
    let mut len = (6.0 * rate / (stop - pass)).ceil() as usize;
    if len.is_multiple_of(2) {
        len += 1;
    }
    let mid = (len - 1) as f64 / 2.0;
    let raw: Vec<f64> = (0..len)
        .map(|k| {
            let x = k as f64 - mid;
            let sinc = if x == 0.0 { 2.0 * cutoff } else { (2.0 * std::f64::consts::PI * cutoff * x).sin() / (std::f64::consts::PI * x) };
            let t = 2.0 * std::f64::consts::PI * k as f64 / (len - 1) as f64;
            sinc * (0.42 - 0.5 * t.cos() + 0.08 * (2.0 * t).cos())
        })
        .collect();
    let sum: f64 = raw.iter().sum();
    raw.into_iter().map(|c| (c / sum) as f32).collect()
}

/// Un campione filtrato: i coefficienti sui `taps.len()` campioni che finiscono in `end` (escluso) della finestra; prima dell'inizio contano zero.
pub(crate) fn filtered(samples: &VecDeque<f32>, end: usize, taps: &[f32]) -> f32 {
    let len = taps.len();
    let start = end.saturating_sub(len);
    // i coefficienti sono simmetrici: l'ordine non conta, ma si allineano all'ultimo campione
    let taps = &taps[len - (end - start)..];
    // sulle due fette della coda circolare: il prodotto scalare su fette si vettorizza, l'iteratore della coda no
    let (a, b) = samples.as_slices();
    if end <= a.len() {
        dot(&a[start..end], taps)
    } else if start >= a.len() {
        dot(&b[start - a.len()..end - a.len()], taps)
    } else {
        let first = &a[start..];
        dot(first, &taps[..first.len()]) + dot(&b[..end - a.len()], &taps[first.len()..])
    }
}

fn dot(x: &[f32], y: &[f32]) -> f32 {
    // otto somme parziali: il compilatore le tiene in un registro vettoriale
    let mut acc = [0.0f32; 8];
    let (xc, yc) = (x.chunks_exact(8), y.chunks_exact(8));
    let (xr, yr) = (xc.remainder(), yc.remainder());
    for (p, q) in xc.zip(yc) {
        for k in 0..8 {
            acc[k] += p[k] * q[k];
        }
    }
    acc.iter().sum::<f32>() + xr.iter().zip(yr).map(|(p, q)| p * q).sum::<f32>()
}

/// Quando accendere la cascata leggera e quando saltare il calcolo di qualche riga, dalla lunghezza della coda dei blocchi e dal «PC lento».
/// Con isteresi: la cascata leggera accesa dalla coda piena resta accesa fino alla fine della cattura (non oscilla); quella accesa dal PC lento
/// si spegne solo dopo un minuto di PC normale e coda vuota.
pub(crate) struct LightPolicy {
    capacity: usize,
    light: bool,
    latched: bool,
    skip: bool,
    calm_since: Option<Instant>,
}

/// Quanto deve restare tranquillo il PC prima di tornare alla cascata piena.
const CALM_BEFORE_FULL: Duration = Duration::from_secs(60);

/// Cosa e' cambiato in questo passo (per il registro, una riga a cambio).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PolicyChange {
    pub light: Option<bool>,
    pub skip: Option<bool>,
}

impl LightPolicy {
    pub(crate) fn new(capacity: usize) -> Self {
        LightPolicy { capacity: capacity.max(2), light: false, latched: false, skip: false, calm_since: None }
    }

    #[cfg(test)]
    pub(crate) fn light(&self) -> bool {
        self.light
    }

    #[cfg(test)]
    pub(crate) fn skip(&self) -> bool {
        self.skip
    }

    /// `queued`: blocchi in coda; `slow_pc`: la modalita' «PC lento» e' accesa adesso.
    pub(crate) fn update(&mut self, queued: usize, slow_pc: bool, now: Instant) -> PolicyChange {
        let (was_light, was_skip) = (self.light, self.skip);
        let half = self.capacity / 2;
        // righe saltate: sopra meta' coda si accende, sotto un ottavo si spegne
        if queued > half {
            self.skip = true;
        } else if queued < self.capacity / 8 {
            self.skip = false;
        }
        if queued > half {
            self.latched = true;
        }
        if slow_pc || self.latched {
            self.light = true;
            self.calm_since = None;
        } else if self.light && queued < self.capacity / 16 {
            let since = *self.calm_since.get_or_insert(now);
            if now.duration_since(since) >= CALM_BEFORE_FULL {
                self.light = false;
                self.calm_since = None;
            }
        } else {
            self.calm_since = None;
        }
        PolicyChange { light: (self.light != was_light).then_some(self.light), skip: (self.skip != was_skip).then_some(self.skip) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factors_keep_the_output_at_twelve_khz_or_more() {
        assert_eq!(decimation_factor(48_000), 4);
        assert_eq!(decimation_factor(44_100), 3);
        assert_eq!(decimation_factor(32_000), 2);
        assert_eq!(decimation_factor(24_000), 2);
        assert_eq!(decimation_factor(12_000), 1);
        assert_eq!(decimation_factor(8_000), 1);
        assert_eq!(decimation_factor(96_000), 8);
    }

    #[test]
    fn the_lowpass_passes_the_band_and_stops_what_would_fold_back() {
        let rate = 48_000u32;
        let taps = lowpass_taps(rate, 4);
        let gain = |f: f64| {
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (k, c) in taps.iter().enumerate() {
                let p = 2.0 * std::f64::consts::PI * f * k as f64 / f64::from(rate);
                re += f64::from(*c) * p.cos();
                im -= f64::from(*c) * p.sin();
            }
            20.0 * (re * re + im * im).sqrt().log10()
        };
        for f in [0.0, 200.0, 1500.0, 3000.0, 4500.0] {
            assert!(gain(f).abs() < 0.1, "{f} Hz: {:.3} dB", gain(f));
        }
        assert!(gain(5000.0) > -1.0, "5000 Hz: {:.3} dB", gain(5000.0));
        for f in [7000.0, 9000.0, 15_000.0, 23_000.0] {
            assert!(gain(f) < -50.0, "{f} Hz: {:.1} dB", gain(f));
        }
    }

    #[test]
    fn a_normal_pc_with_an_empty_queue_stays_full() {
        let mut p = LightPolicy::new(4096);
        let t0 = Instant::now();
        for i in 0..1000u64 {
            let c = p.update(i as usize % 50, false, t0 + Duration::from_millis(10 * i));
            assert_eq!(c, PolicyChange { light: None, skip: None });
        }
        assert!(!p.light() && !p.skip());
    }

    #[test]
    fn a_slow_pc_turns_light_on_and_off_with_hysteresis() {
        let mut p = LightPolicy::new(4096);
        let t0 = Instant::now();
        assert_eq!(p.update(0, true, t0).light, Some(true));
        assert_eq!(p.update(0, true, t0).light, None, "una riga sola per cambio");
        // il PC torna normale: la cascata piena torna solo dopo un minuto tranquillo
        assert_eq!(p.update(0, false, t0 + Duration::from_secs(1)).light, None);
        assert!(p.light());
        assert_eq!(p.update(0, false, t0 + Duration::from_secs(30)).light, None);
        assert_eq!(p.update(0, false, t0 + Duration::from_secs(62)).light, Some(false));
    }

    #[test]
    fn a_filling_queue_skips_rows_and_latches_light() {
        let mut p = LightPolicy::new(4096);
        let t0 = Instant::now();
        let c = p.update(3000, false, t0);
        assert_eq!(c, PolicyChange { light: Some(true), skip: Some(true) });
        // fra un ottavo e meta' coda resta com'e'
        assert_eq!(p.update(1000, false, t0).skip, None);
        assert_eq!(p.update(100, false, t0).skip, Some(false));
        // la cascata leggera accesa dalla coda resta accesa
        assert_eq!(p.update(0, false, t0 + Duration::from_secs(600)).light, None);
        assert!(p.light());
    }
}
