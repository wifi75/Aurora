//! Livello del segnale SSTV per lo squelch, sulla stessa scala dello squelch del WEFAX (0..100).
//!
//! Rapporto tra la potenza nella banda SSTV (VIS, sincronismo e video: da 1050 a 2350 Hz) e quella delle due fasce di rumore ai lati
//! (la piu' forte delle due: se il filtro SSB della radio taglia la fascia alta, la bassa tiene il conto del rumore). 0 dB (solo rumore)
//! vale 0, 20 dB valgono 100. Non dipende dal volume dell'audio, a differenza del livello in dB del fondo scala.

use std::f64::consts::TAU;

use crate::demod::RATE;

/// Campioni per misura (circa 85 ms a 12 kHz).
pub const METER_BLOCK: usize = 1024;
const BAND: (f64, f64) = (1050.0, 2350.0);
const LOW: (f64, f64) = (400.0, 850.0);
const HIGH: (f64, f64) = (2550.0, 2850.0);
/// Decibel che portano il livello a 100.
const FULL_SCALE_DB: f64 = 20.0;

pub struct SignalMeter {
    window: Vec<f64>,
    buf: Vec<f64>,
    band: Vec<usize>,
    low: Vec<usize>,
    high: Vec<usize>,
    level: f32,
}

impl Default for SignalMeter {
    fn default() -> Self {
        SignalMeter::new()
    }
}

impl SignalMeter {
    pub fn new() -> SignalMeter {
        let window = (0..METER_BLOCK).map(|i| 0.5 - 0.5 * (TAU * i as f64 / METER_BLOCK as f64).cos()).collect();
        let bins = |(from, to): (f64, f64)| -> Vec<usize> {
            let k = |hz: f64| (hz * METER_BLOCK as f64 / f64::from(RATE)).clamp(1.0, (METER_BLOCK / 2 - 1) as f64);
            (k(from).ceil() as usize..=k(to).floor() as usize).collect()
        };
        SignalMeter { window, buf: Vec::with_capacity(METER_BLOCK), band: bins(BAND), low: bins(LOW), high: bins(HIGH), level: 0.0 }
    }

    /// Ultimo livello misurato (0..100).
    pub fn level(&self) -> f32 {
        self.level
    }

    /// Campioni a 12 kHz; il livello si aggiorna ogni [`METER_BLOCK`] campioni.
    pub fn push(&mut self, samples: &[f32]) {
        for &x in samples {
            self.buf.push(if x.is_finite() { f64::from(x) } else { 0.0 });
            if self.buf.len() == METER_BLOCK {
                let level = self.measure();
                self.buf.clear();
                // un po' di media contro i guizzi del rumore
                self.level = 0.6 * self.level + 0.4 * level;
            }
        }
    }

    fn measure(&self) -> f32 {
        let energy: f64 = self.buf.iter().map(|v| v * v).sum();
        if energy < 1e-9 {
            return 0.0;
        }
        let mean = |ks: &[usize]| if ks.is_empty() { 0.0 } else { ks.iter().map(|&k| self.power(k)).sum::<f64>() / ks.len() as f64 };
        let band = mean(&self.band);
        let noise = mean(&self.low).max(mean(&self.high)).max(1e-12);
        let db = 10.0 * (band / noise).max(1e-6).log10();
        (db * 100.0 / FULL_SCALE_DB).clamp(0.0, 100.0) as f32
    }

    /// Potenza del canale `k` del blocco (Goertzel con finestra di Hann).
    fn power(&self, k: usize) -> f64 {
        let coeff = 2.0 * (TAU * k as f64 / METER_BLOCK as f64).cos();
        let (mut s1, mut s2) = (0.0, 0.0);
        for (x, w) in self.buf.iter().zip(&self.window) {
            let s0 = x * w + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        s1 * s1 + s2 * s2 - coeff * s1 * s2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f64, n: usize) -> Vec<f32> {
        (0..n).map(|i| (0.3 * (TAU * hz * i as f64 / f64::from(RATE)).sin()) as f32).collect()
    }

    #[test]
    fn un_tono_sstv_alza_il_livello_il_silenzio_e_i_toni_fuori_banda_no() {
        let mut m = SignalMeter::new();
        m.push(&tone(1200.0, METER_BLOCK * 10));
        assert!(m.level() > 90.0, "livello {}", m.level());
        let mut m = SignalMeter::new();
        m.push(&vec![0.0; METER_BLOCK * 3]);
        assert_eq!(m.level(), 0.0);
        let mut m = SignalMeter::new();
        m.push(&tone(600.0, METER_BLOCK * 10));
        assert!(m.level() < 5.0, "livello {}", m.level());
    }
}
