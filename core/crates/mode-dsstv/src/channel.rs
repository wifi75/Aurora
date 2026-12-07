//! Stima del canale a due dimensioni ed equalizzazione di una sequenza di simboli.
//!
//! Scritta da capo per Aurora (niente delle routine Numerical Recipes del ricevitore di QSSTV):
//! 1. fase comune di ogni simbolo dai piloti di frequenza (insegue l'errore di frequenza residuo);
//! 2. canale nelle celle pilota;
//! 3. interpolazione lineare nel tempo, portante per portante, fra piloti distanti al massimo
//!    il passo dei piloti sparsi: la griglia in frequenza si stringe al passo `x` della norma;
//! 4. per ogni simbolo, rampa di fase lineare (ritardo residuo) tolta, interpolazione lineare in
//!    frequenza, rampa rimessa.

use rustfft::num_complex::Complex32;

use crate::cellmap::{CellKind, CellMap};
use crate::ofdm::EqualizedSymbol;

/// Equalizza `raw[j]`, celle grezze del simbolo `first_sym + j` della supertrama (modulo il
/// numero di simboli). Restituisce un simbolo equalizzato per ogni simbolo d'ingresso.
pub fn equalize_block(
    map: &CellMap,
    raw: &[Vec<Complex32>],
    first_sym: usize,
) -> Vec<EqualizedSymbol> {
    let nc = map.num_carriers();
    let ns = raw.len();
    if ns == 0 || raw.iter().any(|r| r.len() != nc) {
        return Vec::new();
    }
    let sym = |j: usize| first_sym + j;

    // 1. fase comune dai piloti di frequenza, cumulata da un simbolo al successivo
    let cont = map.continual_pilots();
    let mut rot = vec![Complex32::new(1.0, 0.0); ns];
    let mut phase = 0.0f32;
    for j in 1..ns {
        let mut acc = Complex32::new(0.0, 0.0);
        for &c in &cont {
            let a = raw[j][c] * map.pilot(sym(j), c).conj();
            let b = raw[j - 1][c] * map.pilot(sym(j - 1), c).conj();
            acc += a * b.conj();
        }
        phase += acc.arg();
        rot[j] = Complex32::from_polar(1.0, -phase);
    }
    let data: Vec<Vec<Complex32>> = raw
        .iter()
        .zip(rot.iter())
        .map(|(r, &q)| r.iter().map(|x| x * q).collect())
        .collect();

    // 2-3. canale nei piloti e interpolazione nel tempo
    let tmax = map.scattered_time_step.max(1);
    let mut est: Vec<Vec<Option<Complex32>>> = vec![vec![None; nc]; ns];
    for c in 0..nc {
        let pil: Vec<(usize, Complex32)> = (0..ns)
            .filter(|&j| matches!(map.kind(sym(j), c), CellKind::Pilot { .. }))
            .map(|j| (j, data[j][c] / map.pilot(sym(j), c)))
            .collect();
        if pil.is_empty() {
            continue;
        }
        for (j, row) in est.iter_mut().enumerate() {
            let r = pil.partition_point(|p| p.0 <= j);
            let v = if r == 0 {
                let (j1, h1) = pil[0];
                (j1 - j <= tmax).then_some(h1)
            } else {
                let (j0, h0) = pil[r - 1];
                if j0 == j {
                    Some(h0)
                } else if let Some(&(j1, h1)) = pil.get(r) {
                    (j1 - j0 <= tmax).then(|| {
                        let t = (j - j0) as f32 / (j1 - j0) as f32;
                        h0 * (1.0 - t) + h1 * t
                    })
                } else {
                    (j - j0 <= tmax).then_some(h0)
                }
            };
            row[c] = v;
        }
    }

    // 4. interpolazione in frequenza con la rampa di fase tolta
    let step = map.scattered_freq_step.max(1);
    let mut out = Vec::with_capacity(ns);
    for (j, row) in est.iter().enumerate() {
        let pts: Vec<(usize, Complex32)> = row
            .iter()
            .enumerate()
            .filter_map(|(c, h)| h.map(|v| (c, v)))
            .collect();
        let mut slope_acc = Complex32::new(0.0, 0.0);
        for w in pts.windows(2) {
            if w[1].0 - w[0].0 == step {
                slope_acc += w[1].1 * w[0].1.conj();
            }
        }
        let slope = if slope_acc.norm_sqr() > 0.0 {
            slope_acc.arg() / step as f32
        } else {
            0.0
        };
        let flat: Vec<(usize, Complex32)> = pts
            .iter()
            .map(|&(c, h)| (c, h * Complex32::from_polar(1.0, -slope * c as f32)))
            .collect();
        let mut h = vec![Complex32::new(1.0, 0.0); nc];
        if let (Some(first), Some(last)) = (flat.first(), flat.last()) {
            for (c, hc) in h.iter_mut().enumerate() {
                let v = if c <= first.0 {
                    first.1
                } else if c >= last.0 {
                    last.1
                } else {
                    let r = flat.partition_point(|p| p.0 <= c);
                    let (c0, h0) = flat[r - 1];
                    let (c1, h1) = flat[r];
                    let t = (c - c0) as f32 / (c1 - c0) as f32;
                    h0 * (1.0 - t) + h1 * t
                };
                *hc = v * Complex32::from_polar(1.0, slope * c as f32);
            }
        }
        let mean_pow = h.iter().map(|x| x.norm_sqr()).sum::<f32>() / nc as f32;
        let cells = data[j]
            .iter()
            .zip(h.iter())
            .map(|(r, hc)| if hc.norm_sqr() > 0.0 { *r / *hc } else { *r })
            .collect();
        let weights = h
            .iter()
            .map(|x| x.norm_sqr() / mean_pow.max(1e-20))
            .collect();
        out.push(EqualizedSymbol { cells, weights });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{RobustnessMode, SpectrumOccupancy};

    /// Canale sintetico: eco (ritardo in frazioni della parte utile), ritardo di tempo e
    /// rotazione di fase che cresce da un simbolo all'altro.
    fn apply_channel(
        map: &CellMap,
        cells: &[Vec<Complex32>],
        echo: (f32, f32),
        delay: f32,
        dphi: f32,
    ) -> Vec<Vec<Complex32>> {
        let n = map.mode.fft_size_rx() as f32;
        cells
            .iter()
            .enumerate()
            .map(|(j, row)| {
                row.iter()
                    .enumerate()
                    .map(|(c, x)| {
                        let k = (map.kmin + c as i32) as f32;
                        let w = 2.0 * std::f32::consts::PI * k / n;
                        let h = Complex32::from_polar(1.0, -w * delay)
                            + Complex32::from_polar(echo.0, -w * (delay + echo.1));
                        x * h * Complex32::from_polar(1.0, dphi * j as f32)
                    })
                    .collect()
            })
            .collect()
    }

    fn evm_db(map: &CellMap, sent: &[Vec<Complex32>], eq: &[EqualizedSymbol], first: usize) -> f64 {
        let (mut err, mut pow) = (0.0f64, 0.0f64);
        for (j, (row, e)) in sent.iter().zip(eq.iter()).enumerate() {
            for (c, want) in row.iter().enumerate() {
                if matches!(map.kind(first + j, c), CellKind::Msc | CellKind::Fac) {
                    err += f64::from((e.cells[c] - want).norm_sqr());
                    pow += f64::from(want.norm_sqr());
                }
            }
        }
        10.0 * (err / pow).log10()
    }

    #[test]
    fn eco_dentro_la_guardia_ritardo_e_deriva_di_fase() {
        for mode in RobustnessMode::ALL {
            let map = CellMap::new(mode, SpectrumOccupancy::So1);
            let fac: [Vec<Complex32>; 3] =
                std::array::from_fn(|_| vec![Complex32::new(0.707, 0.707); 45]);
            let sent = crate::ofdm::superframe_cells(&map, &fac, &[]);
            // eco a meta' guardia, ampiezza 0,5; finestra 3 campioni in anticipo; 1 Hz residuo
            let g = mode.guard_size_rx() as f32;
            let ts = mode.symbol_size_rx() as f32 / 12_000.0;
            let dphi = 2.0 * std::f32::consts::PI * 1.0 * ts;
            let rx = apply_channel(&map, &sent, (0.5, g / 2.0), 3.0, dphi);
            let eq = equalize_block(&map, &rx, 0);
            // la sola prima/ultima manciata di simboli usa l'estrapolazione: si misura dentro
            let skip = map.scattered_time_step;
            let e = evm_db(
                &map,
                &sent[skip..sent.len() - skip],
                &eq[skip..eq.len() - skip],
                skip,
            );
            assert!(e < -20.0, "{mode:?}: EVM {e:.1} dB");
        }
    }
}
