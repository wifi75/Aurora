//! Indicatore di sintonia: spettro dell'audio ricevuto e posizione dei piloti di frequenza.
//!
//! I piloti di frequenza sono le portanti con un pilota in ogni simbolo (`CellMap::continual_pilots`).
//! La loro fase si ripete da un simbolo all'altro (nel modo E i primi due cambiano segno a simboli
//! alterni proprio per questo), percio' nell'audio sono toni continui: in uno spettro mediato e piu'
//! lungo di un simbolo diventano tre righe ferme, come nella cascata di EasyPal e QSSTV. Con la
//! sintonia giusta stanno sulle frequenze nominali date qui.

use std::sync::Arc;

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

use crate::cellmap::CellMap;
use crate::params::{RobustnessMode, SpectrumOccupancy, carrier_freq_hz};

/// Cassetti dello spettro mandato all'interfaccia: da 0 a 3000 Hz.
pub const SPECTRUM_BINS: usize = 256;
/// Larghezza di un cassetto, in Hz (FFT di 1024 punti a 12 kHz).
pub const SPECTRUM_STEP_HZ: f64 = 3000.0 / SPECTRUM_BINS as f64;
/// Escursione della scala: 0 = fondo (mediana meno 6 dB), 255 = 30 dB sopra.
const RANGE_DB: f32 = 30.0;
const FLOOR_BELOW_MEDIAN_DB: f32 = 6.0;
/// Peso di un blocco nuovo nella media (con passo di mezzo blocco: ~0,25 s di memoria a 12 kHz).
const AVG: f32 = 0.15;

/// Frequenze audio nominali dei piloti di frequenza del modo, in Hz (dalla mappa delle celle).
pub fn frequency_pilots_hz(mode: RobustnessMode) -> Vec<f64> {
    // la posizione dei piloti non dipende dall'occupazione: kmin cambia solo l'indice di partenza
    let map = CellMap::new(mode, SpectrumOccupancy::So1);
    map.continual_pilots()
        .into_iter()
        .map(|c| carrier_freq_hz(mode, map.kmin + c as i32))
        .collect()
}

/// Spettro mediato dell'audio reale, a cassetti di [`SPECTRUM_STEP_HZ`].
pub struct SpectrumMeter {
    fft: Arc<dyn Fft<f32>>,
    n: usize,
    window: Vec<f32>,
    buf: Vec<f32>,
    power: Vec<f32>,
    blocks: usize,
    /// Potenza media dell'ultimo blocco (per riconoscere il silenzio).
    last_mean: f32,
    /// Peso di un blocco nuovo nella media.
    avg: f32,
}

impl SpectrumMeter {
    /// Misuratore per audio a `sample_rate` Hz (multiplo di 12 kHz: 12 o 48 kHz).
    pub fn new(sample_rate: u32) -> Self {
        Self::with_avg(sample_rate, AVG)
    }

    /// Come [`SpectrumMeter::new`] ma con il peso `avg` (0,05-1) di un blocco nuovo nella media: piu' alto = piu' reattivo.
    pub fn with_avg(sample_rate: u32, avg: f32) -> Self {
        let n = (1024 * sample_rate as usize / 12_000).max(64);
        let window = (0..n)
            .map(|i| {
                let x = std::f32::consts::PI * 2.0 * i as f32 / n as f32;
                0.5 - 0.5 * x.cos()
            })
            .collect();
        Self {
            fft: FftPlanner::new().plan_fft_forward(n),
            n,
            window,
            buf: Vec::with_capacity(2 * n),
            power: vec![0.0; SPECTRUM_BINS],
            blocks: 0,
            last_mean: 0.0,
            avg: if avg.is_finite() { avg.clamp(0.05, 1.0) } else { AVG },
        }
    }

    /// Dimentica tutto.
    pub fn reset(&mut self) {
        self.buf.clear();
        self.power.iter_mut().for_each(|p| *p = 0.0);
        self.blocks = 0;
        self.last_mean = 0.0;
    }

    /// Aggiunge audio; i valori non finiti valgono zero.
    pub fn push(&mut self, audio: &[f32]) {
        self.buf
            .extend(audio.iter().map(|&v| if v.is_finite() { v } else { 0.0 }));
        let hop = self.n / 2;
        let mut scratch = vec![Complex32::new(0.0, 0.0); self.n];
        while self.buf.len() >= self.n {
            for (i, s) in scratch.iter_mut().enumerate() {
                *s = Complex32::new(self.buf[i] * self.window[i], 0.0);
            }
            self.fft.process(&mut scratch);
            let mut sum = 0.0f32;
            for (k, p) in self.power.iter_mut().enumerate() {
                let v = scratch[k].norm_sqr();
                sum += v;
                *p = if self.blocks == 0 { v } else { *p * (1.0 - self.avg) + v * self.avg };
            }
            self.last_mean = sum / SPECTRUM_BINS as f32;
            self.blocks += 1;
            self.buf.drain(..hop);
        }
    }

    /// `true` se l'ultimo blocco era (quasi) silenzio: niente da mostrare.
    pub fn is_silent(&self) -> bool {
        self.blocks == 0 || self.last_mean < 1e-9
    }

    /// Potenza media per cassetto (scala lineare, per le prove).
    pub fn power(&self) -> &[f32] {
        &self.power
    }

    /// Lo spettro in 256 livelli (vedi [`RANGE_DB`]): 0 al fondo, 255 trenta dB sopra.
    pub fn levels(&self) -> Vec<u8> {
        let db: Vec<f32> = self
            .power
            .iter()
            .map(|&p| 10.0 * (p.max(1e-20)).log10())
            .collect();
        let mut sorted = db.clone();
        sorted.sort_by(f32::total_cmp);
        let floor = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0) - FLOOR_BELOW_MEDIAN_DB;
        db.iter()
            .map(|&d| (((d - floor) / RANGE_DB).clamp(0.0, 1.0) * 255.0).round() as u8)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TxSettings;
    use crate::params::{Interleaving, MscCoding, SAMPLE_RATE_TX};
    use crate::rx::{msc_params, receive, transmit_with_offset};

    fn settings(mode: RobustnessMode) -> TxSettings {
        TxSettings {
            mode,
            occupancy: SpectrumOccupancy::So1,
            msc: MscCoding::Qam16,
            protection: 0,
            interleaving: Interleaving::Short,
            callsign: "IU3ABC".into(),
        }
    }

    #[test]
    fn i_piloti_vengono_dalla_mappa_e_sono_uguali_nei_tre_modi() {
        for mode in RobustnessMode::ALL {
            let p = frequency_pilots_hz(mode);
            assert_eq!(p.len(), 3, "{mode:?}");
            // 350 Hz + k * spaziatura: k = 9/27/36, 8/24/32, 5/15/20
            for (got, want) in p.iter().zip([725.0, 1475.0, 1850.0]) {
                assert!((got - want).abs() < 1e-6, "{mode:?} {got}");
            }
        }
    }

    /// Le tre righe piu' alte nello spettro dell'audio trasmesso con un errore di sintonia stanno
    /// sui piloti spostati di quell'errore, e il ricevitore stima lo stesso errore.
    #[test]
    fn le_righe_dello_spettro_coincidono_con_i_piloti_spostati() {
        for (mode, off) in [
            (RobustnessMode::B, 60.0),
            (RobustnessMode::A, -35.0),
            (RobustnessMode::E, 20.0),
        ] {
            let s = settings(mode);
            let p = msc_params(&s).expect("parametri");
            let frames: Vec<Vec<u8>> = (0..6)
                .map(|f| (0..p.input_bits()).map(|i| ((i * 7 + f * 13) % 2) as u8).collect())
                .collect();
            let audio = transmit_with_offset(&s, &frames, off).expect("audio");
            let mut m = SpectrumMeter::new(SAMPLE_RATE_TX);
            m.push(&audio);
            assert!(!m.is_silent());
            let pw = m.power();
            let mut sorted = pw.to_vec();
            sorted.sort_by(f32::total_cmp);
            let median = sorted[sorted.len() / 2];
            for hz in frequency_pilots_hz(mode) {
                let want = (hz + off) / SPECTRUM_STEP_HZ;
                // la punta in +-60 Hz attorno al pilota spostato
                let lo = (want - 5.0).floor() as usize;
                let hi = (want + 5.0).ceil() as usize;
                let (k, v) = (lo..=hi)
                    .map(|k| (k, pw[k]))
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .expect("cassetti");
                assert!((k as f64 - want).abs() <= 1.0, "{mode:?} {off} pilota {hz}: punta {k}, attesa {want:.1}");
                // riga netta: almeno 5 dB sopra la mediana delle portanti dati
                assert!(v > median * 3.0, "{mode:?} pilota {hz}: {v} contro mediana {median}");
            }
            let r = receive(&audio).expect("ricezione");
            assert!((r.freq_offset_hz - off).abs() < 2.0, "{mode:?}: stima {} invece di {off}", r.freq_offset_hz);
        }
    }

    #[test]
    fn il_silenzio_si_riconosce_e_i_livelli_stanno_in_scala() {
        let mut m = SpectrumMeter::new(12_000);
        assert!(m.is_silent());
        m.push(&[0.0; 4096]);
        assert!(m.is_silent());
        let tone: Vec<f32> = (0..12_000)
            .map(|i| (2.0 * std::f32::consts::PI * 1475.0 * i as f32 / 12_000.0).sin() * 0.3 + ((i * 7919) % 101) as f32 * 1e-4)
            .collect();
        m.push(&tone);
        assert!(!m.is_silent());
        let lv = m.levels();
        assert_eq!(lv.len(), SPECTRUM_BINS);
        let top = m.power().iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|x| x.0).expect("max");
        assert!((top as f64 * SPECTRUM_STEP_HZ - 1475.0).abs() < SPECTRUM_STEP_HZ, "{top}");
        assert_eq!(lv[top], 255);
        m.reset();
        assert!(m.is_silent());
    }
}
