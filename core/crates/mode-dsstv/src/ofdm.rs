//! Modulatore OFDM (celle -> audio reale a 48 kHz, DC a 350 Hz) e demodulatore a tempo noto
//! (audio -> banda base complessa a 12 kHz -> FFT -> celle equalizzate con i piloti).
//!
//! Il modulatore segue Dream, `OFDM.cpp` (Volker Fischer, TU Darmstadt; adattato da Ties Bos
//! PA0MBO): IFFT, intervallo di guardia ciclico, spostamento di frequenza a fase continua, parte
//! reale. La stima del canale e' scritta da capo (interpolazione lineare fra i piloti dello
//! stesso simbolo): niente delle routine Numerical Recipes usate dal ricevitore di QSSTV.

use std::sync::Arc;

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

use crate::cellmap::{CellKind, CellMap};
use crate::params::{DC_FREQ_HZ, DECIMATION, FAC_CELLS, SAMPLE_RATE_TX};

/// Celle fittizie del MSC (16-QAM e 4-QAM; Dream usa le stesse anche per 4-QAM).
const DUMMY_16: [Complex32; 2] = [
    Complex32::new(0.316_227_77, 0.316_227_77),
    Complex32::new(0.316_227_77, -0.316_227_77),
];

/// Celle di una supertrama, `[simbolo][portante - kmin]`: piloti, FAC delle tre trame e MSC
/// (`msc` lungo `3 * msc_cells_per_frame`; mancando, si riempie con celle fittizie).
pub fn superframe_cells(
    map: &CellMap,
    fac: &[Vec<Complex32>; 3],
    msc: &[Complex32],
) -> Vec<Vec<Complex32>> {
    let spf = map.mode.symbols_per_frame();
    let zero = Complex32::new(0.0, 0.0);
    let mut out = Vec::with_capacity(map.num_symbols());
    let mut msc_pos = 0usize;
    let mut dummy = 0usize;
    for sym in 0..map.num_symbols() {
        let frame = sym / spf;
        let mut fac_pos = map
            .fac_positions(frame)
            .iter()
            .take_while(|(s, _)| *s < sym % spf)
            .count();
        let mut row = vec![zero; map.num_carriers()];
        let mut msc_in_sym = 0usize;
        for (c, cell) in row.iter_mut().enumerate() {
            match map.kind(sym, c) {
                CellKind::Msc => {
                    if msc_in_sym < map.msc_cells_in_symbol(sym) && msc_pos < msc.len() {
                        *cell = msc[msc_pos];
                        msc_pos += 1;
                    } else {
                        *cell = DUMMY_16[dummy % 2];
                        dummy += 1;
                    }
                    msc_in_sym += 1;
                }
                CellKind::Fac => {
                    *cell = fac[frame].get(fac_pos).copied().unwrap_or(zero);
                    fac_pos += 1;
                }
                CellKind::Pilot { .. } => *cell = map.pilot(sym, c),
                CellKind::Dc => {}
            }
        }
        out.push(row);
    }
    out
}

/// Modulatore OFDM a 48 kHz.
pub struct Modulator {
    kmin: i32,
    fft_size: usize,
    guard: usize,
    amp: f32,
    ifft: Arc<dyn Fft<f32>>,
    /// Passo di fase dello spostamento in frequenza (radianti per campione).
    step: f64,
    /// Fase corrente dello spostamento, in [0, 2 pi).
    phase: f64,
}

impl Modulator {
    pub fn new(map: &CellMap) -> Self {
        Self::with_frequency_offset(map, 0.0)
    }

    /// Come [`Modulator::new`], con la portante 0 a `350 + offset_hz` Hz: simula l'errore di
    /// sintonia di una radio in SSB.
    pub fn with_frequency_offset(map: &CellMap, offset_hz: f64) -> Self {
        let fft_size = map.mode.fft_size_tx();
        let mut planner = FftPlanner::new();
        Modulator {
            kmin: map.kmin,
            fft_size,
            guard: map.mode.guard_size_tx(),
            // valore efficace dell'audio intorno a 0,2 (picchi OFDM fino a ~1)
            amp: 0.3 / (map.num_carriers() as f32).sqrt(),
            ifft: planner.plan_fft_inverse(fft_size),
            step: 2.0 * std::f64::consts::PI * (DC_FREQ_HZ + offset_hz) / f64::from(SAMPLE_RATE_TX),
            phase: 0.0,
        }
    }

    /// Un simbolo: `cells[portante - kmin]` -> campioni reali (guardia + parte utile).
    pub fn symbol(&mut self, cells: &[Complex32]) -> Vec<f32> {
        let n = self.fft_size;
        let mut buf = vec![Complex32::new(0.0, 0.0); n];
        for (i, c) in cells.iter().enumerate() {
            let k = self.kmin + i as i32;
            let bin = k.rem_euclid(n as i32) as usize;
            buf[bin] = *c * self.amp;
        }
        self.ifft.process(&mut buf);
        let mut out = Vec::with_capacity(n + self.guard);
        for i in 0..n + self.guard {
            let z = buf[(i + n - self.guard) % n];
            let (s, c) = self.phase.sin_cos();
            out.push(z.re * c as f32 - z.im * s as f32);
            self.phase = (self.phase + self.step) % (2.0 * std::f64::consts::PI);
        }
        out
    }

    /// Tutta una supertrama di celle.
    pub fn superframe(&mut self, cells: &[Vec<Complex32>]) -> Vec<f32> {
        cells.iter().flat_map(|row| self.symbol(row)).collect()
    }
}

/// Filtro passa-banda complesso (solo frequenze positive del segnale) e decimazione a 12 kHz.
/// L'audio reale e' prima riportato con la DC a 0 Hz; l'immagine (sotto -700 Hz) viene tolta.
pub fn to_baseband_12k(audio: &[f32]) -> Vec<Complex32> {
    let taps = baseband_taps();
    let half = (taps.len() - 1) / 2;
    let mixed: Vec<Complex32> = audio
        .iter()
        .enumerate()
        .map(|(n, &x)| {
            let (s, c) = dc_phase(n);
            Complex32::new((f64::from(x) * c) as f32, (-f64::from(x) * s) as f32)
        })
        .collect();
    let n_out = audio.len() / DECIMATION;
    let mut out = Vec::with_capacity(n_out);
    for j in 0..n_out {
        let center = j * DECIMATION;
        let mut acc = Complex32::new(0.0, 0.0);
        for (i, h) in taps.iter().enumerate() {
            // y[center] = sum h[i] x[center + half - i]
            let idx = center as isize + half as isize - i as isize;
            if idx >= 0 && (idx as usize) < mixed.len() {
                acc += *h * mixed[idx as usize];
            }
        }
        out.push(acc);
    }
    out
}

/// Seno e coseno dell'oscillatore che porta la DC a 0 Hz, al campione `n` (48 kHz).
pub(crate) fn dc_phase(n: usize) -> (f64, f64) {
    let w = 2.0 * std::f64::consts::PI * DC_FREQ_HZ / f64::from(SAMPLE_RATE_TX);
    let ph = w * (n as u64 % u64::from(SAMPLE_RATE_TX)) as f64;
    ph.sin_cos()
}

/// Coefficienti del filtro passa-banda complesso.
pub(crate) fn baseband_taps() -> Vec<Complex32> {
    const TAPS: usize = 511;
    const CENTER_HZ: f64 = 1250.0;
    const HALF_BW_HZ: f64 = 1450.0;
    let fs = f64::from(SAMPLE_RATE_TX);
    let half = (TAPS - 1) / 2;
    let fc = HALF_BW_HZ / fs;
    let taps: Vec<Complex32> = (0..TAPS)
        .map(|i| {
            let m = i as f64 - half as f64;
            let sinc = if m == 0.0 {
                2.0 * fc
            } else {
                (2.0 * std::f64::consts::PI * fc * m).sin() / (std::f64::consts::PI * m)
            };
            let x = 2.0 * std::f64::consts::PI * i as f64 / (TAPS - 1) as f64;
            let blackman = 0.42 - 0.5 * x.cos() + 0.08 * (2.0 * x).cos();
            let h = sinc * blackman;
            let ph = 2.0 * std::f64::consts::PI * CENTER_HZ / fs * m;
            Complex32::new((h * ph.cos()) as f32, (h * ph.sin()) as f32)
        })
        .collect();
    taps
}

/// Celle equalizzate di un simbolo e affidabilita' (|H|^2 normalizzato).
#[derive(Debug, Clone)]
pub struct EqualizedSymbol {
    pub cells: Vec<Complex32>,
    pub weights: Vec<f32>,
}

/// Demodulatore a tempo noto, banda base a 12 kHz.
pub struct Demodulator {
    map: CellMap,
    fft: Arc<dyn Fft<f32>>,
}

impl Demodulator {
    pub fn new(map: CellMap) -> Self {
        let mut planner = FftPlanner::new();
        let fft = planner.plan_fft_forward(map.mode.fft_size_rx());
        Demodulator { map, fft }
    }

    pub fn map(&self) -> &CellMap {
        &self.map
    }

    /// Celle grezze del simbolo che comincia (guardia compresa) al campione `start`.
    pub fn raw_cells(&self, bb: &[Complex32], start: usize) -> Option<Vec<Complex32>> {
        let n = self.map.mode.fft_size_rx();
        let g = self.map.mode.guard_size_rx();
        let seg = bb.get(start + g..start + g + n)?;
        let mut buf = seg.to_vec();
        self.fft.process(&mut buf);
        Some(
            (self.map.kmin..=self.map.kmax)
                .map(|k| buf[k.rem_euclid(n as i32) as usize])
                .collect(),
        )
    }

    /// Equalizza un simbolo (`sym` = indice nella supertrama) con i suoi piloti.
    pub fn equalize(&self, raw: &[Complex32], sym: usize) -> EqualizedSymbol {
        let nc = raw.len();
        // stime del canale nelle posizioni dei piloti
        let pts: Vec<(usize, Complex32)> = (0..nc)
            .filter(|&c| matches!(self.map.kind(sym, c), CellKind::Pilot { .. }))
            .map(|c| (c, raw[c] / self.map.pilot(sym, c)))
            .collect();
        let mut h = vec![Complex32::new(1.0, 0.0); nc];
        if let (Some(first), Some(last)) = (pts.first(), pts.last()) {
            for (c, hc) in h.iter_mut().enumerate() {
                *hc = if c <= first.0 {
                    first.1
                } else if c >= last.0 {
                    last.1
                } else {
                    let r = pts.partition_point(|p| p.0 <= c);
                    let (c0, h0) = pts[r - 1];
                    let (c1, h1) = pts[r];
                    let t = (c - c0) as f32 / (c1 - c0) as f32;
                    h0 * (1.0 - t) + h1 * t
                };
            }
        }
        let mean_pow = h.iter().map(|x| x.norm_sqr()).sum::<f32>() / nc.max(1) as f32;
        let cells = raw
            .iter()
            .zip(h.iter())
            .map(|(r, hc)| if hc.norm_sqr() > 0.0 { *r / *hc } else { *r })
            .collect();
        let weights = h
            .iter()
            .map(|x| x.norm_sqr() / mean_pow.max(1e-20))
            .collect();
        EqualizedSymbol { cells, weights }
    }

    /// Celle FAC (e pesi) di una trama, dati i simboli equalizzati della trama.
    pub fn fac_cells(
        &self,
        frame: usize,
        symbols: &[EqualizedSymbol],
    ) -> (Vec<Complex32>, Vec<f32>) {
        let mut cells = Vec::with_capacity(FAC_CELLS);
        let mut weights = Vec::with_capacity(FAC_CELLS);
        for (s, c) in self.map.fac_positions(frame) {
            if let Some(es) = symbols.get(s) {
                cells.push(es.cells[c]);
                weights.push(es.weights[c]);
            }
        }
        (cells, weights)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{RobustnessMode, SpectrumOccupancy};

    fn cells_pseudo(map: &CellMap, seed: u32) -> Vec<Vec<Complex32>> {
        let mut x = seed.wrapping_mul(2_654_435_761).max(1);
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x
        };
        let fac: [Vec<Complex32>; 3] = std::array::from_fn(|_| {
            (0..FAC_CELLS)
                .map(|_| {
                    let v = next();
                    crate::qam::map_point(
                        crate::params::MscCoding::Qam4,
                        (v & 1) as u8,
                        ((v >> 1) & 1) as u8,
                    )
                })
                .collect()
        });
        let msc: Vec<Complex32> = (0..3 * map.msc_cells_per_frame)
            .map(|_| {
                let v = next();
                crate::qam::map_point(
                    crate::params::MscCoding::Qam16,
                    (v & 3) as u8,
                    ((v >> 2) & 3) as u8,
                )
            })
            .collect();
        superframe_cells(map, &fac, &msc)
    }

    #[test]
    fn spettro_fra_350_e_2800_hz() {
        let map = CellMap::new(RobustnessMode::A, SpectrumOccupancy::So1);
        let mut m = Modulator::new(&map);
        let audio = m.superframe(&cells_pseudo(&map, 7));
        // potenza fuori banda trascurabile: DFT grossolana a passi di 50 Hz
        let fs = f64::from(SAMPLE_RATE_TX);
        let pow_at = |f: f64| {
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (n, &x) in audio.iter().enumerate() {
                let ph = 2.0 * std::f64::consts::PI * f * n as f64 / fs;
                re += f64::from(x) * ph.cos();
                im += f64::from(x) * ph.sin();
            }
            re * re + im * im
        };
        let inside = pow_at(1500.0) + pow_at(1000.0) + pow_at(2000.0);
        let outside = pow_at(100.0) + pow_at(3500.0) + pow_at(5000.0);
        // senza il filtro passa-banda del trasmettitore di Dream (ancora da fare) i lobi dei
        // simboli rettangolari restano: basta un margine di 17 dB
        assert!(outside * 50.0 < inside, "dentro {inside} fuori {outside}");
    }

    #[test]
    fn anello_ideale_ritrova_le_celle() {
        for mode in RobustnessMode::ALL {
            let map = CellMap::new(mode, SpectrumOccupancy::So1);
            let cells = cells_pseudo(&map, 3);
            let mut m = Modulator::new(&map);
            // silenzio davanti (multiplo di 4 campioni) per il transitorio del filtro
            let pre = 4 * 300;
            let mut audio = vec![0.0f32; pre];
            audio.extend(m.superframe(&cells));
            audio.extend(vec![0.0f32; 4 * 300]);
            let bb = to_baseband_12k(&audio);
            let demod = Demodulator::new(map.clone());
            let ts = mode.symbol_size_rx();
            let mut err = 0.0f64;
            let mut pow = 0.0f64;
            for (sym, row) in cells.iter().enumerate() {
                let raw = demod.raw_cells(&bb, pre / 4 + sym * ts).expect("simbolo");
                let eq = demod.equalize(&raw, sym);
                for (c, want) in row.iter().enumerate() {
                    if matches!(map.kind(sym, c), CellKind::Msc | CellKind::Fac) {
                        err += f64::from((eq.cells[c] - want).norm_sqr());
                        pow += f64::from(want.norm_sqr());
                    }
                }
            }
            let evm_db = 10.0 * (err / pow).log10();
            // senza rumore la sola imperfezione e' il filtro e l'interpolazione del canale
            assert!(evm_db < -30.0, "{mode:?}: EVM {evm_db:.1} dB");
        }
    }
}
