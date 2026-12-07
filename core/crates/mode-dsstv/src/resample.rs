//! Ricampionamento razionale a flusso (polifase, sinc con finestra di Kaiser), per portare a
//! 48 kHz l'audio registrato a un'altra frequenza (per esempio 44,1 kHz: rapporto 160/147).
//!
//! Scritto per Aurora.

/// Semilarghezza del filtro, in campioni d'ingresso (alla frequenza piu' bassa).
const HALF_TAPS: usize = 24;
/// Parametro della finestra di Kaiser (attenuazione circa 90 dB).
const KAISER_BETA: f64 = 9.0;

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    for k in 1..50 {
        term *= q / (k as f64 * k as f64);
        sum += term;
        if term < sum * 1e-16 {
            break;
        }
    }
    sum
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Ricampionatore da `rate_in` a `rate_out` Hz, a blocchi di qualunque misura.
#[derive(Debug, Clone)]
pub struct Resampler {
    up: usize,
    down: usize,
    /// `phases[p][k]`: coefficiente del campione `n0 - HALF_TAPS + 1 + k` per la fase `p`.
    phases: Vec<Vec<f32>>,
    /// Ingresso non ancora consumato; `hist[0]` e' il campione assoluto `hist_base`.
    hist: Vec<f32>,
    hist_base: usize,
    /// Prossima uscita (in unita' della griglia `up`).
    next: usize,
}

impl Resampler {
    /// `None` se una delle frequenze e' zero.
    pub fn new(rate_in: usize, rate_out: usize) -> Option<Self> {
        if rate_in == 0 || rate_out == 0 {
            return None;
        }
        let g = gcd(rate_in, rate_out);
        let (up, down) = (rate_out / g, rate_in / g);
        // taglio alla meta' della frequenza piu' bassa, con un margine del 5 %
        let cutoff = 0.95 * (1.0f64).min(up as f64 / down as f64);
        let span = 2 * HALF_TAPS;
        let i0b = bessel_i0(KAISER_BETA);
        let mut phases = Vec::with_capacity(up);
        for p in 0..up {
            let frac = p as f64 / up as f64;
            let mut row = Vec::with_capacity(span);
            for k in 0..span {
                // distanza (in campioni d'ingresso) fra l'uscita e il campione
                let t = k as f64 - (HALF_TAPS as f64 - 1.0) - frac;
                let x = std::f64::consts::PI * cutoff * t;
                let sinc = if x.abs() < 1e-12 { 1.0 } else { x.sin() / x };
                let r = t / (HALF_TAPS as f64);
                let w = if r.abs() >= 1.0 {
                    0.0
                } else {
                    bessel_i0(KAISER_BETA * (1.0 - r * r).sqrt()) / i0b
                };
                row.push((cutoff * sinc * w) as f32);
            }
            phases.push(row);
        }
        Some(Self {
            up,
            down,
            phases,
            hist: Vec::new(),
            hist_base: 0,
            next: 0,
        })
    }

    /// Nuovo ingresso; restituisce le uscite diventate calcolabili.
    pub fn push(&mut self, input: &[f32]) -> Vec<f32> {
        self.hist.extend_from_slice(input);
        let end = self.hist_base + self.hist.len();
        let mut out = Vec::with_capacity(input.len() * self.up / self.down + 1);
        loop {
            let n0 = self.next / self.up;
            let p = self.next % self.up;
            // servono i campioni da n0 - HALF_TAPS + 1 a n0 + HALF_TAPS
            if n0 + HALF_TAPS >= end {
                break;
            }
            let row = &self.phases[p];
            let first = n0 as isize - HALF_TAPS as isize + 1;
            let mut acc = 0.0f32;
            for (k, c) in row.iter().enumerate() {
                let idx = first + k as isize;
                if idx >= self.hist_base as isize {
                    acc += c * self.hist[idx as usize - self.hist_base];
                }
            }
            out.push(acc);
            self.next += self.down;
        }
        let keep_from = (self.next / self.up).saturating_sub(HALF_TAPS);
        if keep_from > self.hist_base {
            let n = (keep_from - self.hist_base).min(self.hist.len());
            self.hist.drain(..n);
            self.hist_base += n;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: f64, f: f64, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * std::f64::consts::PI * f * i as f64 / rate).sin() as f32)
            .collect()
    }

    #[test]
    fn tono_da_44100_a_48000_resta_uguale() {
        let input = tone(44_100.0, 1_234.5, 44_100);
        let mut r = Resampler::new(44_100, 48_000).unwrap();
        // blocchi di misura irregolare
        let mut out = Vec::new();
        let mut pos = 0;
        let mut step = 1;
        while pos < input.len() {
            let n = step.min(input.len() - pos);
            out.extend(r.push(&input[pos..pos + n]));
            pos += n;
            step = step * 7 % 3001 + 1;
        }
        assert!((out.len() as i64 - 48_000).abs() < 40, "{}", out.len());
        // confronto con il tono ideale a 48 kHz, lontano dai bordi: il filtro e' simmetrico e
        // l'uscita i cade esattamente sul tempo i/48000, senza ritardo
        let delay = 0.0;
        let mut err = 0.0f64;
        let mut pow = 0.0f64;
        for (i, v) in out.iter().enumerate().skip(2_000).take(40_000) {
            let t = i as f64 / 48_000.0 - delay;
            let ideal = (2.0 * std::f64::consts::PI * 1_234.5 * t).sin();
            err += (f64::from(*v) - ideal).powi(2);
            pow += ideal * ideal;
        }
        let snr = 10.0 * (pow / err).log10();
        assert!(snr > 60.0, "snr {snr:.1} dB");
    }

    #[test]
    fn rapporto_uno_non_cambia_il_numero_dei_campioni() {
        let mut r = Resampler::new(48_000, 48_000).unwrap();
        let out = r.push(&tone(48_000.0, 500.0, 10_000));
        assert!(out.len() >= 10_000 - HALF_TAPS - 1 && out.len() <= 10_000);
        assert!(Resampler::new(0, 48_000).is_none());
    }
}
