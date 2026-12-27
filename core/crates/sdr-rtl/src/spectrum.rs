//! Lo spettro radio largo della chiavetta (#191): la banda intera attorno alla frequenza centrale, prima del demodulatore.
//!
//! Si calcola solo quando qualcuno lo guarda: la pagina chiede l'ultima immagine con [`RfSpectrum::latest`] e finche' le richieste
//! arrivano (almeno una ogni [`KEEP_ALIVE`]) il thread di ricezione aggiorna lo spettro; se nessuno chiede, [`RfSpectrum::feed`] esce
//! subito e non costa nulla. Lo spettro e' una media di FFT di [`FFT_SIZE`] punti con finestra di Hann, in dB rispetto al fondo scala
//! (dBFS), ridotta a [`BINS`] punti e ordinata dalla frequenza piu' bassa alla piu' alta.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

/// Punti di ogni FFT.
pub const FFT_SIZE: usize = 1024;
/// Punti dello spettro consegnato (la meta' dei punti dell'FFT: due vicini diventano il piu' alto dei due).
pub const BINS: usize = FFT_SIZE / 2;
/// Dopo quanto tempo senza richieste lo spettro smette di essere calcolato.
pub const KEEP_ALIVE: Duration = Duration::from_secs(3);
/// Ogni quanto si prepara una nuova immagine.
const EMIT_EVERY: Duration = Duration::from_millis(100);
/// Al massimo tante FFT per blocco letto (tiene basso il costo con blocchi grandi).
const MAX_FFT_PER_BLOCK: usize = 4;
/// Il fondo della scala: sotto questo valore (dBFS) un punto si legge come questo.
pub const FLOOR_DB: f32 = -140.0;

/// Una immagine dello spettro.
#[derive(Debug, Clone, PartialEq)]
pub struct SpectrumFrame {
    /// Frequenza centrale della chiavetta (Hz): e' il punto di mezzo dello spettro.
    pub center_hz: u64,
    /// Campioni al secondo dell'IQ: lo spettro copre `center_hz ± sample_rate / 2`.
    pub sample_rate: u32,
    /// Livello di ogni punto in dBFS, dalla frequenza piu' bassa alla piu' alta.
    pub bins: Vec<f32>,
    /// Numero progressivo dell'immagine (cresce a ogni nuova).
    pub seq: u64,
}

struct Inner {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    /// Somma delle potenze delle FFT dall'ultima immagine.
    sum: Vec<f32>,
    count: u32,
    work: Vec<Complex32>,
    /// Il valore di `window` al quadrato sommato: per portare la potenza a dBFS.
    window_power: f32,
    last_emit: Instant,
    /// Frequenza centrale e campionamento di quanto e' nella somma: se cambiano si ricomincia.
    key: (u64, u32),
    frame: Option<SpectrumFrame>,
    seq: u64,
}

/// Lo spettro largo: lo scrive il thread di ricezione, lo legge chi risponde alla pagina.
pub struct RfSpectrum {
    t0: Instant,
    /// Millisecondi dall'avvio (piu' uno) dell'ultima richiesta; 0 = mai chiesto.
    asked_ms: AtomicU64,
    inner: Mutex<Inner>,
}

impl fmt::Debug for RfSpectrum {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RfSpectrum").field("active", &self.active()).finish()
    }
}

impl Default for RfSpectrum {
    fn default() -> Self {
        let fft = FftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
        let window: Vec<f32> = (0..FFT_SIZE)
            .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / FFT_SIZE as f32).cos())
            .collect();
        let window_power = window.iter().map(|w| w * w).sum::<f32>();
        RfSpectrum {
            t0: Instant::now(),
            asked_ms: AtomicU64::new(0),
            inner: Mutex::new(Inner {
                fft,
                window,
                sum: vec![0.0; FFT_SIZE],
                count: 0,
                work: vec![Complex32::new(0.0, 0.0); FFT_SIZE],
                window_power,
                last_emit: Instant::now(),
                key: (0, 0),
                frame: None,
                seq: 0,
            }),
        }
    }
}

impl RfSpectrum {
    fn now_ms(&self) -> u64 {
        self.t0.elapsed().as_millis() as u64 + 1
    }

    /// Vero se qualcuno ha chiesto lo spettro da poco.
    pub fn active(&self) -> bool {
        let asked = self.asked_ms.load(Ordering::Relaxed);
        asked != 0 && self.now_ms().saturating_sub(asked) <= KEEP_ALIVE.as_millis() as u64
    }

    /// L'ultima immagine; chiamarla tiene acceso il calcolo per altri [`KEEP_ALIVE`]. `None` finche' non ce n'e' una (la prima
    /// richiesta accende il calcolo) o se la frequenza e' cambiata da poco.
    pub fn latest(&self) -> Option<SpectrumFrame> {
        self.asked_ms.store(self.now_ms(), Ordering::Relaxed);
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        inner.frame.clone()
    }

    /// Dà all'analisi un blocco di IQ (la chiama il thread di ricezione a ogni lettura). Senza richieste recenti non fa nulla.
    pub fn feed(&self, block: &[Complex32], center_hz: u64, sample_rate: u32) {
        if !self.active() || block.len() < FFT_SIZE {
            return;
        }
        let Ok(mut guard) = self.inner.try_lock() else { return };
        let s = &mut *guard;
        if s.key != (center_hz, sample_rate) {
            // un'altra frequenza o un altro campionamento: quel che c'era non vale piu'
            s.key = (center_hz, sample_rate);
            s.sum.iter_mut().for_each(|v| *v = 0.0);
            s.count = 0;
            s.frame = None;
        }
        for chunk in block.chunks_exact(FFT_SIZE).take(MAX_FFT_PER_BLOCK) {
            for (i, x) in chunk.iter().enumerate() {
                s.work[i] = *x * s.window[i];
            }
            s.fft.process(&mut s.work);
            for (acc, x) in s.sum.iter_mut().zip(s.work.iter()) {
                *acc += x.norm_sqr();
            }
            s.count += 1;
        }
        if s.count > 0 && s.last_emit.elapsed() >= EMIT_EVERY {
            let n = s.count as f32;
            let norm = (n * s.window_power).max(f32::MIN_POSITIVE);
            // dBFS di ogni punto dell'FFT, con le frequenze negative a sinistra (come lo spettro di una radio)
            let half = FFT_SIZE / 2;
            let db = |k: usize| -> f32 {
                let src = (k + half) % FFT_SIZE;
                (10.0 * (s.sum[src] / norm).max(1e-30).log10()).max(FLOOR_DB)
            };
            let bins: Vec<f32> = (0..BINS).map(|b| db(2 * b).max(db(2 * b + 1))).collect();
            s.seq += 1;
            s.frame = Some(SpectrumFrame { center_hz, sample_rate, bins, seq: s.seq });
            s.sum.iter_mut().for_each(|v| *v = 0.0);
            s.count = 0;
            s.last_emit = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un blocco con una portante a `hz` dal centro, ampiezza 0,5.
    fn tone(hz: f64, rate: u32, n: usize) -> Vec<Complex32> {
        (0..n)
            .map(|i| {
                let ph = 2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(rate);
                Complex32::new((0.5 * ph.cos()) as f32, (0.5 * ph.sin()) as f32)
            })
            .collect()
    }

    #[test]
    fn idle_does_nothing_and_first_request_wakes_it() {
        let s = RfSpectrum::default();
        let block = tone(100_000.0, 2_400_000, 16_384);
        s.feed(&block, 145_800_000, 2_400_000);
        assert!(s.latest().is_none());
        assert!(s.active());
    }

    #[test]
    fn a_carrier_shows_up_at_its_frequency() {
        let s = RfSpectrum::default();
        let rate = 2_400_000;
        let block = tone(300_000.0, rate, 16_384);
        assert!(s.latest().is_none());
        // piu' blocchi finche' passano i 100 ms dell'immagine
        let mut frame = None;
        for _ in 0..200 {
            s.feed(&block, 145_800_000, rate);
            std::thread::sleep(Duration::from_millis(2));
            if let Some(f) = s.latest() {
                frame = Some(f);
                break;
            }
        }
        let f = frame.expect("una immagine dello spettro");
        assert_eq!(f.bins.len(), BINS);
        assert_eq!((f.center_hz, f.sample_rate), (145_800_000, rate));
        let (peak, _) = f.bins.iter().enumerate().fold((0, f32::MIN), |(bi, bv), (i, v)| if *v > bv { (i, *v) } else { (bi, bv) });
        // +300 kHz su 2,4 MHz: a 0,5 + 300/2400 = 0,625 della larghezza
        let want = (0.625 * BINS as f64) as usize;
        assert!(peak.abs_diff(want) <= 2, "picco al punto {peak}, atteso {want}");
        // ampiezza 0,5 = -6 dBFS (con la finestra e' un po' meno)
        assert!(f.bins[peak] > -12.0 && f.bins[peak] < 0.0, "livello {}", f.bins[peak]);
    }

    #[test]
    fn another_frequency_starts_over() {
        let s = RfSpectrum::default();
        let block = tone(0.0, 2_400_000, 16_384);
        let _ = s.latest();
        for _ in 0..100 {
            s.feed(&block, 100_000_000, 2_400_000);
            std::thread::sleep(Duration::from_millis(2));
        }
        s.feed(&block, 200_000_000, 2_400_000);
        let after = s.latest();
        assert!(after.map(|f| f.center_hz == 200_000_000).unwrap_or(true));
    }
}
