//! Ricezione a flusso: audio a blocchi qualunque, aggancio, inseguimento di tempo, frequenza e
//! deriva del campionamento su trasmissioni lunghe, pacchetti, MOT, file e immagine.
//!
//! Scritto per Aurora. Aggancio come [`crate::rx::receive`] su una finestra di circa tre
//! secondi; poi, supertrama per supertrama, i campioni si prendono dalla banda base originale
//! con interpolazione cubica a passo `ratio` (deriva) e si riporta la frequenza con un
//! oscillatore a fase assoluta. Dalla correlazione della guardia della supertrama si misurano
//! l'errore di tempo (che corregge la posizione e, in un anello proporzionale-integrale, il
//! passo) e il residuo di frequenza. La stima del canale vede una trama prima e una dopo la
//! supertrama, per non estrapolare ai bordi. Dopo due supertrame senza FAC si torna a cercare.

use rustfft::num_complex::Complex32;

use crate::cellmap::{CellKind, CellMap};
use crate::channel::equalize_block;
use crate::fac::{self, FacInfo};
use crate::image::{self, RgbImage};
use crate::mot::MotDecoder;
use crate::msc::{CellDeinterleaver, MscParams, decode_frame, interleaver_depth};
use crate::ofdm::{Demodulator, baseband_taps, dc_phase};
use crate::packet::{PacketDecoder, bits_to_bytes};
use crate::params::{
    DECIMATION, FRAMES_PER_SUPERFRAME, Interleaving, MscCoding, RobustnessMode, SAMPLE_RATE_RX,
    SpectrumOccupancy,
};
use crate::rs::RsType;
use crate::rx::acquire;
use crate::sync;

/// Campioni (12 kHz) della finestra di aggancio.
const ACQ_WINDOW: usize = 3 * 12_000;
/// Supertrame consecutive senza FAC prima di tornare a cercare.
const MAX_FAC_FAIL: usize = 2;
/// Guadagni dell'anello di tempo (posizione, passo) e di frequenza.
const GAIN_POS: f64 = 0.8;
const GAIN_RATIO: f64 = 0.25;
const GAIN_FREQ: f64 = 0.6;

/// Filtro e decimazione a flusso, campione per campione uguale a
/// [`crate::ofdm::to_baseband_12k`] (tranne la coda finale, che il blocco intero completa con
/// zeri).
#[derive(Debug, Clone)]
pub struct Baseband {
    taps: Vec<Complex32>,
    /// Audio miscelato non ancora consumato; `mixed[0]` e' il campione `mixed_base`.
    mixed: Vec<Complex32>,
    mixed_base: usize,
    /// Campioni d'ingresso visti.
    seen: usize,
    /// Prossima uscita da calcolare.
    next_out: usize,
}

impl Default for Baseband {
    fn default() -> Self {
        Self::new()
    }
}

impl Baseband {
    pub fn new() -> Self {
        Self {
            taps: baseband_taps(),
            mixed: Vec::new(),
            mixed_base: 0,
            seen: 0,
            next_out: 0,
        }
    }

    /// Nuovo audio a 48 kHz; restituisce le uscite a 12 kHz diventate calcolabili.
    pub fn push(&mut self, audio: &[f32]) -> Vec<Complex32> {
        for &x in audio {
            let (s, c) = dc_phase(self.seen);
            self.mixed.push(Complex32::new(
                (f64::from(x) * c) as f32,
                (-f64::from(x) * s) as f32,
            ));
            self.seen += 1;
        }
        let half = (self.taps.len() - 1) / 2;
        let mut out = Vec::new();
        while self.next_out * DECIMATION + half < self.seen {
            let center = self.next_out * DECIMATION;
            let mut acc = Complex32::new(0.0, 0.0);
            for (i, h) in self.taps.iter().enumerate() {
                let idx = center as isize + half as isize - i as isize;
                if idx >= self.mixed_base as isize {
                    acc += *h * self.mixed[idx as usize - self.mixed_base];
                }
            }
            out.push(acc);
            self.next_out += 1;
        }
        // si tiene solo cio' che serve alle prossime uscite
        let keep_from = (self.next_out * DECIMATION).saturating_sub(half + 1);
        if keep_from > self.mixed_base {
            self.mixed.drain(..keep_from - self.mixed_base);
            self.mixed_base = keep_from;
        }
        out
    }
}

/// Stato di un oggetto in ricezione.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectStatus {
    pub transport_id: u16,
    pub name: Option<String>,
    pub received: usize,
    pub total: Option<usize>,
    pub missing: Vec<usize>,
    pub complete: bool,
}

/// Stato del ricevitore.
#[derive(Debug, Clone, Default)]
pub struct RxStatus {
    pub locked: bool,
    pub mode: Option<RobustnessMode>,
    pub occupancy: Option<SpectrumOccupancy>,
    pub callsign: Option<String>,
    /// Modulazione, interleaver e protezione del MSC letti dal FAC all'aggancio.
    pub msc: Option<MscCoding>,
    pub interleaving: Option<Interleaving>,
    /// Protezione del MSC: 0 alta, 1 normale.
    pub protection: Option<u8>,
    /// L'ultima supertrama ha dato almeno un FAC con CRC giusto.
    pub fac_ok: bool,
    /// L'ultima trama MSC ha il CRC giusto.
    pub msc_ok: bool,
    pub freq_offset_hz: f64,
    pub clock_ppm: f64,
    /// Trame MSC lette con CRC giusto e sbagliato.
    pub packets_ok: usize,
    pub packets_bad: usize,
    /// Agganci riusciti (piu' di uno: il segnale e' stato perso e ripreso).
    pub acquisitions: usize,
    pub object: Option<ObjectStatus>,
}

/// File ricevuto completo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedFile {
    pub transport_id: u16,
    pub name: String,
    pub data: Vec<u8>,
    pub callsign: Option<String>,
}

struct Track {
    map: CellMap,
    demod: Demodulator,
    info: FacInfo,
    p: MscParams,
    dil: CellDeinterleaver<(Complex32, f32)>,
    pushed: usize,
    depth: usize,
    /// Posizione assoluta (12 kHz, banda base originale) dell'inizio della prossima supertrama
    /// (finestra del simbolo 0 con l'anticipo di un quarto di guardia).
    pos: f64,
    /// Campioni originali per campione nominale.
    ratio: f64,
    /// Errore di frequenza tolto, in Hz.
    freq: f64,
    /// Integrale dell'anello di tempo (campioni per campione).
    ratio_int: f64,
    fac_fail: usize,
    facs: [Option<FacInfo>; 3],
}

/// Ricevitore HamDRM a flusso.
pub struct StreamReceiver {
    front: Baseband,
    /// Banda base; `buf[0]` e' il campione assoluto `base`.
    buf: Vec<Complex32>,
    base: usize,
    track: Option<Track>,
    last_acq_try: usize,
    packets: PacketDecoder,
    mot: MotDecoder,
    status: RxStatus,
    delivered: Vec<u16>,
    completed: Vec<ReceivedFile>,
    last_tid: Option<u16>,
}

impl Default for StreamReceiver {
    fn default() -> Self {
        Self::new()
    }
}

impl StreamReceiver {
    pub fn new() -> Self {
        Self {
            front: Baseband::new(),
            buf: Vec::new(),
            base: 0,
            track: None,
            last_acq_try: 0,
            packets: PacketDecoder::new(),
            mot: MotDecoder::new(),
            status: RxStatus::default(),
            delivered: Vec::new(),
            completed: Vec::new(),
            last_tid: None,
        }
    }

    /// Nuovo audio a 48 kHz (blocchi di qualunque misura).
    pub fn push(&mut self, audio: &[f32]) {
        let bb = self.front.push(audio);
        self.buf.extend(bb);
        loop {
            let progressed = if self.track.is_some() {
                self.track_step()
            } else {
                self.try_acquire()
            };
            if !progressed {
                break;
            }
        }
    }

    pub fn status(&self) -> &RxStatus {
        &self.status
    }

    /// File completati dall'ultima chiamata.
    pub fn take_files(&mut self) -> Vec<ReceivedFile> {
        std::mem::take(&mut self.completed)
    }

    /// Oggetti in ricezione (segmenti, BSR).
    pub fn mot(&self) -> &MotDecoder {
        &self.mot
    }

    /// Immagine dell'oggetto corrente: intera se il file e' completo, altrimenti la parte
    /// iniziale continua (non per i file col Reed-Solomon, che si leggono solo interi).
    pub fn image(&self) -> Option<RgbImage> {
        let o = self.mot.object(self.last_tid?)?;
        if let Some((_, data)) = o.file() {
            return image::decode(&data);
        }
        if o.name().is_some_and(|n| RsType::from_name(n).is_some()) {
            return None;
        }
        let prefix = o.prefix();
        if prefix.len() < 64 {
            return None;
        }
        image::decode(&prefix)
    }

    fn drop_before(&mut self, abs: usize) {
        if abs > self.base {
            let n = (abs - self.base).min(self.buf.len());
            self.buf.drain(..n);
            self.base += n;
        }
    }

    fn try_acquire(&mut self) -> bool {
        let end = self.base + self.buf.len();
        if self.buf.len() < ACQ_WINDOW || end < self.last_acq_try + 12_000 / 2 {
            return false;
        }
        self.last_acq_try = end;
        let win_start = self.buf.len() - ACQ_WINDOW;
        let window = &self.buf[win_start..];
        let Some((acq, _)) = acquire(window) else {
            // si scarta la parte vecchia, tenendo meta' finestra
            let keep = ACQ_WINDOW / 2;
            let drop_to = self.base + self.buf.len().saturating_sub(keep);
            self.drop_before(drop_to);
            return false;
        };
        let map = CellMap::new(acq.mode, acq.info.occupancy);
        let Some(p) = MscParams::new(acq.info.msc, acq.info.protection, map.msc_cells_per_frame)
        else {
            return false;
        };
        let abs_start = self.base as f64 + win_start as f64 + acq.sf_start as f64 * acq.ratio;
        self.status.acquisitions += 1;
        self.status.locked = true;
        self.status.mode = Some(acq.mode);
        self.status.occupancy = Some(acq.info.occupancy);
        self.status.msc = Some(acq.info.msc);
        self.status.interleaving = Some(acq.info.interleaving);
        self.status.protection = Some(acq.info.protection);
        self.status.fac_ok = true;
        self.status.msc_ok = false;
        self.track = Some(Track {
            demod: Demodulator::new(map.clone()),
            dil: CellDeinterleaver::new(p.n_mux, acq.info.interleaving),
            depth: interleaver_depth(acq.info.interleaving),
            pushed: 0,
            map,
            info: acq.info,
            p,
            pos: abs_start,
            ratio: acq.ratio,
            ratio_int: acq.ratio,
            freq: acq.freq_offset_hz,
            fac_fail: 0,
            facs: [None, None, None],
        });
        self.packets = PacketDecoder::new();
        true
    }

    /// Campioni ricampionati e riportati in frequenza: `y[m] = x(start + m ratio)`.
    fn extract(&self, start: f64, ratio: f64, freq: f64, len: usize) -> Option<Vec<Complex32>> {
        let last = start + (len as f64 + 2.0) * ratio;
        if start < self.base as f64 + 1.0 || last >= (self.base + self.buf.len()) as f64 {
            return None;
        }
        let w = -2.0 * std::f64::consts::PI * freq / f64::from(SAMPLE_RATE_RX);
        let x = &self.buf;
        let mut out = Vec::with_capacity(len);
        for m in 0..len {
            let t_abs = start + m as f64 * ratio;
            let t = t_abs - self.base as f64;
            let i = t.floor() as usize;
            let u = (t - t.floor()) as f32;
            let (p0, p1, p2, p3) = (x[i - 1], x[i], x[i + 1], x[i + 2]);
            let a = p1 * 2.0;
            let b = p2 - p0;
            let c = p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3;
            let d = -p0 + p1 * 3.0 - p2 * 3.0 + p3;
            let v = (a + b * u + c * (u * u) + d * (u * u * u)) * 0.5;
            let ph = (w * t_abs).rem_euclid(2.0 * std::f64::consts::PI);
            out.push(v * Complex32::from_polar(1.0, ph as f32));
        }
        Some(out)
    }

    /// Una supertrama inseguita; `false` se mancano campioni.
    fn track_step(&mut self) -> bool {
        let Some(tr) = self.track.as_ref() else {
            return false;
        };
        let mode = tr.map.mode;
        let ts = mode.symbol_size_rx();
        let g = mode.guard_size_rx();
        let spf = mode.symbols_per_frame();
        let nsf = tr.map.num_symbols();
        let backoff = (g / 4).max(1) as f64;
        // una trama prima, la supertrama, una trama dopo, piu' un simbolo per la guardia
        let nsym = spf + nsf + spf;
        let len = nsym * ts + ts;
        let (mut pos, ratio, freq) = (tr.pos, tr.ratio, tr.freq);
        let ctx = (spf * ts) as f64 * ratio;
        if pos - ctx < self.base as f64 + 2.0 {
            // manca la trama di contesto davanti: si salta questa supertrama
            if let Some(tr) = self.track.as_mut() {
                tr.pos += (nsf * ts) as f64 * ratio;
            }
            return true;
        }
        let Some(mut seg) = self.extract(pos - ctx, ratio, freq, len) else {
            return false;
        };
        // errore di tempo e residuo di frequenza dalla guardia della sola supertrama
        let measure = |seg: &[Complex32]| sync::guard_peak(seg, mode, spf * ts, nsf);
        let Some((mut peak, mut gr, mut corr)) = measure(&seg) else {
            return false;
        };
        let wrap = |p: f64| {
            let mut e = p - backoff;
            let half = ts as f64 / 2.0;
            while e > half {
                e -= ts as f64;
            }
            while e < -half {
                e += ts as f64;
            }
            e
        };
        let mut err = wrap(peak);
        if err.abs() > g as f64 / 8.0 && gr >= 0.2 {
            // spostamento grande: si riprende la supertrama gia' corretta
            pos += err * ratio;
            let Some(s2) = self.extract(pos - ctx, ratio, freq, len) else {
                return false;
            };
            seg = s2;
            match measure(&seg) {
                Some(m) => (peak, gr, corr) = m,
                None => return false,
            }
            err = wrap(peak);
        }
        let n = mode.fft_size_rx() as f64;
        let fine =
            -f64::from(corr.arg()) * f64::from(SAMPLE_RATE_RX) / (2.0 * std::f64::consts::PI * n);

        let Some(tr) = self.track.as_mut() else {
            return false;
        };
        let raw: Option<Vec<Vec<Complex32>>> = (0..nsym)
            .map(|s| tr.demod.raw_cells(&seg, s * ts))
            .collect();
        let Some(raw) = raw else {
            return false;
        };
        let eq_all = equalize_block(&tr.map, &raw, nsf - spf);
        if eq_all.len() != nsym {
            return false;
        }
        let eq = &eq_all[spf..spf + nsf];

        // FAC: conferma dell'allineamento e parametri
        let mut fac_ok = 0usize;
        let mut misaligned = false;
        let mut changed: Option<FacInfo> = None;
        for f in 0..FRAMES_PER_SUPERFRAME {
            let (c, w) = tr.demod.fac_cells(f, &eq[f * spf..(f + 1) * spf]);
            if let Some(fi) = fac::decode_cells(&c, &w) {
                if usize::from(fi.frame_id) % 3 != f {
                    misaligned = true;
                } else {
                    fac_ok += 1;
                    if fi.msc != tr.info.msc
                        || fi.protection != tr.info.protection
                        || fi.interleaving != tr.info.interleaving
                        || fi.occupancy != tr.info.occupancy
                    {
                        changed = Some(fi.clone());
                    }
                    tr.facs[f] = Some(fi);
                }
            }
        }
        if fac_ok == 0 {
            tr.fac_fail += 1;
        } else {
            tr.fac_fail = 0;
        }
        self.status.fac_ok = fac_ok > 0;
        if misaligned || tr.fac_fail >= MAX_FAC_FAIL || changed.is_some() {
            // segnale perso o cambiato: si riparte dalla posizione attuale
            let restart = (tr.pos - ctx).max(0.0) as usize;
            self.track = None;
            self.status.locked = false;
            self.status.fac_ok = false;
            self.status.msc_ok = false;
            self.last_acq_try = 0;
            self.drop_before(restart);
            return true;
        }

        // anelli: posizione, passo, frequenza
        let span = (nsf * ts) as f64;
        if gr >= 0.2 {
            tr.ratio_int += GAIN_RATIO * err / span;
            tr.ratio = tr.ratio_int;
            tr.freq += GAIN_FREQ * fine;
        }
        tr.pos = pos + err * GAIN_POS * ratio + span * ratio;
        let ratio_now = tr.ratio;

        // MSC
        let mut cells: Vec<(Complex32, f32)> =
            Vec::with_capacity(FRAMES_PER_SUPERFRAME * tr.p.n_mux);
        for (s, es) in eq.iter().enumerate() {
            let mut taken = 0usize;
            for c in 0..tr.map.num_carriers() {
                if tr.map.kind(s, c) == CellKind::Msc && taken < tr.map.msc_cells_in_symbol(s) {
                    cells.push((es.cells[c], es.weights[c]));
                    taken += 1;
                }
            }
        }
        let mut frames: Vec<Vec<u8>> = Vec::new();
        for chunk in cells.chunks_exact(tr.p.n_mux).take(FRAMES_PER_SUPERFRAME) {
            let Some(out) = tr.dil.push(chunk) else {
                continue;
            };
            tr.pushed += 1;
            if tr.pushed >= tr.depth {
                let (c, w): (Vec<Complex32>, Vec<f32>) = out.into_iter().unzip();
                if let Some(bits) = decode_frame(&tr.p, &c, &w) {
                    frames.push(bits);
                }
            }
        }
        let callsign = fac::callsign_from(&tr.facs);
        let keep_from = (tr.pos - 2.0 * ctx).max(0.0) as usize;
        self.status.freq_offset_hz = tr.freq;
        self.status.clock_ppm = (ratio_now - 1.0) * 1e6;
        if callsign.is_some() {
            self.status.callsign = callsign;
        }
        for bits in frames {
            self.on_packet(&bits_to_bytes(&bits));
        }
        self.check_objects();
        self.drop_before(keep_from);
        true
    }

    fn on_packet(&mut self, p: &[u8]) {
        let before = self.packets.crc_errors;
        let group = self.packets.push(p);
        if self.packets.crc_errors > before {
            self.status.packets_bad += 1;
            self.status.msc_ok = false;
        } else {
            self.status.packets_ok += 1;
            self.status.msc_ok = true;
        }
        if let Some(g) = group
            && let Some(tid) = self.mot.push_group(&g)
        {
            // i BSR (identificativi 0..2) non cambiano l'oggetto mostrato
            if tid > 2 {
                self.last_tid = Some(tid);
            }
        }
    }

    fn check_objects(&mut self) {
        let Some(tid) = self.last_tid else {
            return;
        };
        let Some(o) = self.mot.object(tid) else {
            return;
        };
        let missing = o.missing();
        let mut complete = false;
        if !self.delivered.contains(&tid)
            && o.total_segments.is_some()
            && let Some((name, data)) = o.file()
        {
            complete = true;
            self.delivered.push(tid);
            self.completed.push(ReceivedFile {
                transport_id: tid,
                name,
                data,
                callsign: self.status.callsign.clone(),
            });
        }
        let complete = complete || self.delivered.contains(&tid);
        self.status.object = Some(ObjectStatus {
            transport_id: tid,
            name: o.name().map(str::to_string),
            received: o.received(),
            total: o.total_segments,
            missing,
            complete,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ofdm::to_baseband_12k;

    #[test]
    fn banda_base_a_flusso_uguale_al_blocco() {
        let audio: Vec<f32> = (0..20_000)
            .map(|n| ((n as f32) * 0.37).sin() * 0.5 + ((n as f32) * 0.011).cos() * 0.3)
            .collect();
        let whole = to_baseband_12k(&audio);
        let mut bb = Baseband::new();
        let mut got = Vec::new();
        let mut pos = 0usize;
        let mut k = 1usize;
        while pos < audio.len() {
            let n = (k * 997 % 1500 + 1).min(audio.len() - pos);
            got.extend(bb.push(&audio[pos..pos + n]));
            pos += n;
            k += 1;
        }
        // la coda (mezzo filtro) il blocco intero la completa con zeri
        assert!(got.len() >= whole.len() - 70);
        for (a, b) in got.iter().zip(&whole) {
            assert!((a - b).norm() < 1e-5);
        }
    }
}
