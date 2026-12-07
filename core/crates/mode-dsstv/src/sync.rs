//! Sincronismo del ricevitore sulla banda base complessa a 12 kHz: modo di robustezza e tempo
//! (correlazione dell'intervallo di guardia), deriva del campionamento, frequenza fine (fase
//! della correlazione) e intera (piloti di frequenza), inizio della trama (piloti di tempo).
//!
//! Scritto da capo per Aurora sulle idee note dei ricevitori OFDM (la guardia e' una copia della
//! coda del simbolo; i piloti di frequenza hanno fase fissa da un simbolo all'altro). Non deriva
//! dal codice di Dream ne' di PA0MBO.

use std::sync::Arc;

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

use crate::cellmap::{CellKind, CellMap};
use crate::params::{RobustnessMode, SAMPLE_RATE_RX, SpectrumOccupancy};

/// Errore di sintonia massimo cercato, in Hz.
pub const MAX_FREQ_OFFSET_HZ: f64 = 120.0;
/// Rapporto minimo della correlazione di guardia per dire che c'e' un segnale.
const MIN_GUARD_RATIO: f32 = 0.25;

/// Correlazione della guardia ripiegata sulla durata del simbolo.
struct GuardFold {
    /// Somma di x[n] conj(x[n+N]) sulla finestra di guardia che comincia in ogni posizione.
    corr: Vec<Complex32>,
    /// Energia media delle due finestre.
    energy: Vec<f32>,
}

impl GuardFold {
    fn ratio(&self, n: usize) -> f32 {
        self.corr[n].norm() / self.energy[n].max(1e-20)
    }

    /// Posizione (frazionaria, in [0, Ts)) del massimo, rapporto e correlazione.
    fn peak(&self) -> (f64, f32, Complex32) {
        let ts = self.corr.len();
        let mut best = 0usize;
        for n in 1..ts {
            if self.ratio(n) > self.ratio(best) {
                best = n;
            }
        }
        let y0 = self.ratio((best + ts - 1) % ts);
        let y1 = self.ratio(best);
        let y2 = self.ratio((best + 1) % ts);
        let den = y0 - 2.0 * y1 + y2;
        let frac = if den.abs() > 1e-12 {
            (0.5 * (y0 - y2) / den).clamp(-0.5, 0.5)
        } else {
            0.0
        };
        let pos = (best as f64 + f64::from(frac)).rem_euclid(ts as f64);
        (pos, y1, self.corr[best])
    }
}

/// Ripiega la correlazione della guardia di `nsym` simboli a partire da `from`.
fn guard_fold(
    bb: &[Complex32],
    mode: RobustnessMode,
    from: usize,
    nsym: usize,
) -> Option<GuardFold> {
    let n = mode.fft_size_rx();
    let g = mode.guard_size_rx();
    let ts = mode.symbol_size_rx();
    let end = from + nsym * ts + g + n;
    if nsym == 0 || end > bb.len() {
        return None;
    }
    // somme prefisse di prodotto ed energia
    let len = nsym * ts + g;
    let mut pc = vec![Complex32::new(0.0, 0.0); len + 1];
    let mut pe = vec![0.0f32; len + 1];
    for i in 0..len {
        let a = bb[from + i];
        let b = bb[from + i + n];
        pc[i + 1] = pc[i] + a * b.conj();
        pe[i + 1] = pe[i] + 0.5 * (a.norm_sqr() + b.norm_sqr());
    }
    let mut corr = vec![Complex32::new(0.0, 0.0); ts];
    let mut energy = vec![0.0f32; ts];
    for s in 0..nsym {
        for k in 0..ts {
            let i = s * ts + k;
            corr[k] += pc[i + g] - pc[i];
            energy[k] += pe[i + g] - pe[i];
        }
    }
    Some(GuardFold { corr, energy })
}

/// Picco della correlazione di guardia di `nsym` simboli da `from`: posizione in [0, Ts),
/// rapporto e correlazione complessa (la sua fase da' il residuo di frequenza).
pub(crate) fn guard_peak(
    bb: &[Complex32],
    mode: RobustnessMode,
    from: usize,
    nsym: usize,
) -> Option<(f64, f32, Complex32)> {
    guard_fold(bb, mode, from, nsym).map(|f| f.peak())
}

/// Modo di robustezza e tempo grezzo.
#[derive(Debug, Clone, Copy)]
pub struct ModeEstimate {
    pub mode: RobustnessMode,
    /// Inizio di una guardia, modulo la durata del simbolo (campioni a 12 kHz).
    pub guard_start: f64,
    pub ratio: f32,
}

/// Riconosce il modo dal rapporto della guardia su tutto il segnale.
pub fn detect_mode(bb: &[Complex32]) -> Option<ModeEstimate> {
    let mut best: Option<ModeEstimate> = None;
    for mode in RobustnessMode::ALL {
        let ts = mode.symbol_size_rx();
        let nsym = bb
            .len()
            .saturating_sub(mode.guard_size_rx() + mode.fft_size_rx())
            / ts;
        let Some(f) = guard_fold(bb, mode, 0, nsym) else {
            continue;
        };
        let (pos, ratio, _) = f.peak();
        if best.is_none_or(|b| ratio > b.ratio) {
            best = Some(ModeEstimate {
                mode,
                guard_start: pos,
                ratio,
            });
        }
    }
    best.filter(|b| b.ratio >= MIN_GUARD_RATIO)
}

/// Deriva del campionamento: campioni ricevuti in piu' per campione (0 = orologi uguali),
/// dalla pendenza della posizione della guardia trama per trama.
pub fn estimate_clock_drift(bb: &[Complex32], mode: RobustnessMode) -> f64 {
    let ts = mode.symbol_size_rx();
    let spf = mode.symbols_per_frame();
    let win = spf * ts;
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let mut prev: Option<f64> = None;
    let mut unwrap = 0.0f64;
    let mut from = 0usize;
    while let Some(f) = guard_fold(bb, mode, from, spf) {
        let (pos, ratio, _) = f.peak();
        if ratio >= MIN_GUARD_RATIO {
            let abs = from as f64 + pos;
            if let Some(p) = prev {
                // la posizione si muove poco da una trama all'altra: si toglie il salto di Ts
                let mut d = (abs + unwrap) - p - win as f64;
                while d > ts as f64 / 2.0 {
                    unwrap -= ts as f64;
                    d -= ts as f64;
                }
                while d < -(ts as f64) / 2.0 {
                    unwrap += ts as f64;
                    d += ts as f64;
                }
            }
            let a = abs + unwrap;
            pts.push((from as f64, a - from as f64));
            prev = Some(a);
        } else {
            prev = None;
        }
        from += win;
    }
    if pts.len() < 3 {
        return 0.0;
    }
    // retta dei minimi quadrati: scostamento in funzione della posizione
    let n = pts.len() as f64;
    let mx = pts.iter().map(|p| p.0).sum::<f64>() / n;
    let my = pts.iter().map(|p| p.1).sum::<f64>() / n;
    let sxy: f64 = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let sxx: f64 = pts.iter().map(|p| (p.0 - mx) * (p.0 - mx)).sum();
    if sxx > 0.0 { sxy / sxx } else { 0.0 }
}

/// Ricampiona con interpolazione cubica (Catmull-Rom): `y[m] = x(m * ratio)`.
pub fn resample(x: &[Complex32], ratio: f64) -> Vec<Complex32> {
    if x.len() < 4 || ratio <= 0.0 {
        return x.to_vec();
    }
    let n_out = ((x.len() - 3) as f64 / ratio) as usize;
    let at = |i: isize| x[i.clamp(0, x.len() as isize - 1) as usize];
    (0..n_out)
        .map(|m| {
            let t = m as f64 * ratio;
            let i = t.floor() as isize;
            let u = (t - t.floor()) as f32;
            let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
            let a = p1 * 2.0;
            let b = p2 - p0;
            let c = p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3;
            let d = -p0 + p1 * 3.0 - p2 * 3.0 + p3;
            (a + b * u + c * (u * u) + d * (u * u * u)) * 0.5
        })
        .collect()
}

/// Sposta in frequenza di `-hz` (corregge un errore di sintonia di `hz`).
pub fn mix(x: &mut [Complex32], hz: f64) {
    let w = -2.0 * std::f64::consts::PI * hz / f64::from(SAMPLE_RATE_RX);
    for (n, v) in x.iter_mut().enumerate() {
        let ph = (w * n as f64).rem_euclid(2.0 * std::f64::consts::PI);
        *v *= Complex32::from_polar(1.0, ph as f32);
    }
}

/// Errore di frequenza fine (entro mezza spaziatura delle portanti) dalla fase della
/// correlazione di guardia.
pub fn fine_frequency(bb: &[Complex32], mode: RobustnessMode) -> Option<f64> {
    let ts = mode.symbol_size_rx();
    let nsym = bb
        .len()
        .saturating_sub(mode.guard_size_rx() + mode.fft_size_rx())
        / ts;
    let f = guard_fold(bb, mode, 0, nsym)?;
    let (_, _, c) = f.peak();
    let n = mode.fft_size_rx() as f64;
    Some(-f64::from(c.arg()) * f64::from(SAMPLE_RATE_RX) / (2.0 * std::f64::consts::PI * n))
}

/// Spettro intero (tutte le uscite della FFT) dei simboli che cominciano in `starts`.
fn spectra(
    bb: &[Complex32],
    mode: RobustnessMode,
    starts: impl Iterator<Item = usize>,
) -> Vec<Vec<Complex32>> {
    let n = mode.fft_size_rx();
    let g = mode.guard_size_rx();
    let fft: Arc<dyn Fft<f32>> = FftPlanner::new().plan_fft_forward(n);
    starts
        .filter_map(|s| {
            let mut buf = bb.get(s + g..s + g + n)?.to_vec();
            fft.process(&mut buf);
            Some(buf)
        })
        .collect()
}

/// Errore intero di frequenza in portanti: lo spostamento che rende coerenti i piloti di
/// frequenza fra simboli distanti due (nel modo E i primi due cambiano segno a simboli alterni).
pub fn integer_frequency(
    bb: &[Complex32],
    mode: RobustnessMode,
    first_symbol: usize,
    nsym: usize,
) -> Option<i32> {
    let map = CellMap::new(mode, SpectrumOccupancy::So1);
    let n = mode.fft_size_rx() as i32;
    let ts = mode.symbol_size_rx();
    let cont: Vec<i32> = map
        .continual_pilots()
        .iter()
        .map(|&c| map.kmin + c as i32)
        .collect();
    let spec = spectra(bb, mode, (0..nsym).map(|j| first_symbol + j * ts));
    if spec.len() < 3 {
        return None;
    }
    let smax = (MAX_FREQ_OFFSET_HZ / mode.carrier_spacing_hz()).ceil() as i32;
    let mut best: Option<(i32, f32)> = None;
    for s in -smax..=smax {
        let mut acc = Complex32::new(0.0, 0.0);
        for j in 2..spec.len() {
            for &k in &cont {
                let b = (k + s).rem_euclid(n) as usize;
                acc += spec[j][b] * spec[j - 2][b].conj();
            }
        }
        // solo nella posizione giusta i prodotti hanno tutti la stessa fase e si sommano
        let score = acc.norm();
        if best.is_none_or(|b| score > b.1) {
            best = Some((s, score));
        }
    }
    best.map(|b| b.0)
}

/// Simbolo d'inizio trama fra i primi `spf` simboli che cominciano in `first_symbol`:
/// candidati in ordine di somiglianza con i piloti del simbolo 0 della trama.
pub fn frame_start_candidates(
    bb: &[Complex32],
    map: &CellMap,
    first_symbol: usize,
    frames: usize,
) -> Vec<usize> {
    let mode = map.mode;
    let spf = mode.symbols_per_frame();
    let ts = mode.symbol_size_rx();
    let n = mode.fft_size_rx() as i32;
    let pil: Vec<(i32, Complex32)> = (0..map.num_carriers())
        .filter(|&c| matches!(map.kind(0, c), CellKind::Pilot { .. }))
        .map(|c| (map.kmin + c as i32, map.pilot(0, c)))
        .collect();
    let spec = spectra(
        bb,
        mode,
        (0..spf * frames.max(1)).map(|j| first_symbol + j * ts),
    );
    let mut scores: Vec<(usize, f32)> = (0..spf)
        .map(|j0| {
            let mut total = 0.0f32;
            let mut f = 0usize;
            while let Some(x) = spec.get(j0 + f * spf) {
                let mut acc = Complex32::new(0.0, 0.0);
                let mut mag = 0.0f32;
                for w in pil.windows(2) {
                    let a = x[w[0].0.rem_euclid(n) as usize] * w[0].1.conj();
                    let b = x[w[1].0.rem_euclid(n) as usize] * w[1].1.conj();
                    let v = b * a.conj();
                    acc += v;
                    mag += v.norm();
                }
                total += acc.norm() / mag.max(1e-20);
                f += 1;
            }
            (j0, if f > 0 { total / f as f32 } else { 0.0 })
        })
        .collect();
    scores.sort_by(|a, b| b.1.total_cmp(&a.1));
    scores.into_iter().map(|s| s.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ricampionamento_unitario_non_cambia_nulla() {
        let x: Vec<Complex32> = (0..100)
            .map(|i| Complex32::new(i as f32, -(i as f32)))
            .collect();
        let y = resample(&x, 1.0);
        for (a, b) in x.iter().zip(y.iter()) {
            assert!((a - b).norm() < 1e-4);
        }
    }

    #[test]
    fn rumore_solo_nessun_modo() {
        let mut s = 12_345u32;
        let bb: Vec<Complex32> = (0..48_000)
            .map(|_| {
                let mut r = || {
                    s ^= s << 13;
                    s ^= s >> 17;
                    s ^= s << 5;
                    (s as f32 / u32::MAX as f32) - 0.5
                };
                Complex32::new(r(), r())
            })
            .collect();
        assert!(detect_mode(&bb).is_none());
    }
}
