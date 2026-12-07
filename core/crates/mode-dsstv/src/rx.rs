//! Catena completa: trasmettitore di trame MSC e ricevitore con sincronismo.
//!
//! Trasmissione: bit di ogni trama logica -> MLC -> interleaver delle celle -> supertrame con
//! FAC e piloti -> audio a 48 kHz (come Dream, con le trame MSC consecutive lungo la supertrama
//! e le celle fittizie in fondo). Ricezione: banda base a 12 kHz -> modo e tempo -> deriva del
//! campionamento -> frequenza fine e intera -> inizio trama e FAC -> stima del canale -> MSC.

use rustfft::num_complex::Complex32;

use crate::TxSettings;
use crate::cellmap::{CellKind, CellMap};
use crate::channel::equalize_block;
use crate::fac::{self, FacInfo};
use crate::msc::{CellDeinterleaver, CellInterleaver, MscParams, decode_frame, encode_frame};
use crate::ofdm::{Demodulator, Modulator, superframe_cells, to_baseband_12k};
use crate::params::{DECIMATION, FRAMES_PER_SUPERFRAME, RobustnessMode, SpectrumOccupancy};
use crate::sync;

/// Parametri MSC della trasmissione descritta da `s`.
pub fn msc_params(s: &TxSettings) -> Option<MscParams> {
    let map = CellMap::new(s.mode, s.occupancy);
    MscParams::new(s.msc, s.protection, map.msc_cells_per_frame)
}

/// Audio a 48 kHz che trasporta `frames` (ciascuna lunga `msc_params(s).input_bits()`; le
/// mancanti o corte sono completate con zeri). Si aggiungono le trame che svuotano
/// l'interleaver e si arrotonda alla supertrama.
pub fn transmit(s: &TxSettings, frames: &[Vec<u8>]) -> Option<Vec<f32>> {
    transmit_with_offset(s, frames, 0.0)
}

/// Come [`transmit`] con un errore di sintonia simulato (prove).
#[doc(hidden)]
pub fn transmit_with_offset(
    s: &TxSettings,
    frames: &[Vec<u8>],
    offset_hz: f64,
) -> Option<Vec<f32>> {
    let map = CellMap::new(s.mode, s.occupancy);
    let p = MscParams::new(s.msc, s.protection, map.msc_cells_per_frame)?;
    let depth = crate::msc::interleaver_depth(s.interleaving);
    let logical = frames.len() + depth - 1;
    let superframes = logical.div_ceil(FRAMES_PER_SUPERFRAME).max(1);
    let mut fac_cells: [Vec<Complex32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for (f, slot) in fac_cells.iter_mut().enumerate() {
        let info = FacInfo::for_frame(
            f as u8,
            &s.callsign,
            s.occupancy,
            s.interleaving,
            s.msc,
            s.protection,
        );
        *slot = fac::encode_cells(&info)?;
    }
    let mut il = CellInterleaver::<Complex32>::new(p.n_mux, s.interleaving);
    let mut m = Modulator::with_frequency_offset(&map, offset_hz);
    let mut audio = Vec::new();
    let nbits = p.input_bits();
    for k in 0..superframes {
        let mut msc = Vec::with_capacity(FRAMES_PER_SUPERFRAME * p.n_mux);
        for f in 0..FRAMES_PER_SUPERFRAME {
            let mut bits = frames
                .get(k * FRAMES_PER_SUPERFRAME + f)
                .cloned()
                .unwrap_or_default();
            bits.resize(nbits, 0);
            let cells = encode_frame(&p, &bits)?;
            msc.extend(il.push(&cells)?);
        }
        audio.extend(m.superframe(&superframe_cells(&map, &fac_cells, &msc)));
    }
    Some(audio)
}

/// Risultato della ricezione.
#[derive(Debug, Clone)]
pub struct Reception {
    pub mode: RobustnessMode,
    pub occupancy: SpectrumOccupancy,
    /// FAC della prima trama decodificata (parametri della trasmissione).
    pub fac: FacInfo,
    /// Nominativo ricomposto dai FAC (se tutte e tre le trame sono state lette).
    pub callsign: Option<String>,
    /// Errore di sintonia stimato, in Hz (positivo = segnale piu' alto del previsto).
    pub freq_offset_hz: f64,
    /// Deriva del campionamento stimata, in parti per milione.
    pub clock_ppm: f64,
    /// Posizione (campione a 48 kHz dell'audio ricevuto) dell'inizio della prima supertrama
    /// decodificata.
    pub first_superframe_48k: f64,
    /// Bit delle trame logiche dalla prima supertrama in poi (le ultime, ancora sparse
    /// nell'interleaver lungo, mancano).
    pub frames: Vec<Vec<u8>>,
}

/// Esito dell'aggancio su un tratto di banda base.
#[derive(Debug, Clone)]
pub(crate) struct Acquired {
    pub mode: RobustnessMode,
    /// Campioni ricevuti per campione nominale (1 + deriva).
    pub ratio: f64,
    /// Errore di sintonia totale, in Hz.
    pub freq_offset_hz: f64,
    /// Inizio (finestra del simbolo 0) della prima supertrama, nella banda base ricampionata.
    pub sf_start: usize,
    /// FAC della trama trovata.
    pub info: FacInfo,
}

/// Aggancio: modo, deriva, frequenza fine e intera, inizio supertrama. Restituisce anche la
/// banda base ricampionata e riportata in frequenza.
pub(crate) fn acquire(bb0: &[Complex32]) -> Option<(Acquired, Vec<Complex32>)> {
    let first = sync::detect_mode(bb0)?;
    let mode = first.mode;
    let drift = sync::estimate_clock_drift(bb0, mode);
    let ratio = 1.0 + drift;
    let mut bb = if drift.abs() > 2e-6 {
        sync::resample(bb0, ratio)
    } else {
        bb0.to_vec()
    };

    let fine = sync::fine_frequency(&bb, mode)?;
    sync::mix(&mut bb, fine);
    let est = sync::detect_mode(&bb)?;
    if est.mode != mode {
        return None;
    }
    let ts = mode.symbol_size_rx();
    let g = mode.guard_size_rx();
    // finestra della FFT un quarto di guardia in anticipo: margine per eco e deriva residua
    let backoff = (g / 4).max(1) as f64;
    let sym0 = (est.guard_start - backoff).rem_euclid(ts as f64).round() as usize % ts;
    let nsym_avail = bb.len().saturating_sub(sym0 + ts) / ts;
    let int = sync::integer_frequency(
        &bb,
        mode,
        sym0,
        nsym_avail.min(3 * mode.symbols_per_frame()),
    )?;
    let coarse = f64::from(int) * mode.carrier_spacing_hz();
    if int != 0 {
        sync::mix(&mut bb, coarse);
    }
    let freq_offset_hz = fine + coarse;

    // inizio trama: candidati dai piloti di tempo, conferma col CRC del FAC
    let spf = mode.symbols_per_frame();
    let mut found: Option<(usize, FacInfo)> = None;
    'cand: for occ in [SpectrumOccupancy::So1, SpectrumOccupancy::So0] {
        let probe = CellMap::new(mode, occ);
        for j0 in sync::frame_start_candidates(&bb, &probe, sym0, 3)
            .into_iter()
            .take(4)
        {
            // si provano le prime tre trame dopo j0: una basta per frame_id e banda
            for f in 0..3 {
                let start = sym0 + (j0 + f * spf) * ts;
                if let Some(info) = frame_fac(&bb, &probe, start) {
                    found = Some((start, info));
                    break 'cand;
                }
            }
        }
    }
    let (fac_start, info) = found?;
    // prima supertrama: trama con frame_id 0 alla stessa distanza o dopo
    let to_sf = (FRAMES_PER_SUPERFRAME - usize::from(info.frame_id)) % FRAMES_PER_SUPERFRAME;
    let sf_start = fac_start + to_sf * spf * ts;
    Some((
        Acquired {
            mode,
            ratio,
            freq_offset_hz,
            sf_start,
            info,
        },
        bb,
    ))
}

/// Ricezione completa di un audio a 48 kHz: `None` se non c'e' un segnale HamDRM leggibile.
pub fn receive(audio: &[f32]) -> Option<Reception> {
    let bb0 = to_baseband_12k(audio);
    let (acq, bb) = acquire(&bb0)?;
    let Acquired {
        mode,
        ratio,
        freq_offset_hz,
        sf_start: sym0,
        info,
    } = acq;
    let drift = ratio - 1.0;
    let ts = mode.symbol_size_rx();
    let spf = mode.symbols_per_frame();
    let map = CellMap::new(mode, info.occupancy);

    // tutti i simboli fino alla fine, equalizzati in un blocco
    let demod = Demodulator::new(map.clone());
    let nsf_sym = map.num_symbols();
    let mut raw = Vec::new();
    while let Some(r) = demod.raw_cells(&bb, sym0 + raw.len() * ts) {
        raw.push(r);
    }
    let superframes = raw.len() / nsf_sym;
    if superframes == 0 {
        return None;
    }
    raw.truncate(superframes * nsf_sym);
    let eq = equalize_block(&map, &raw, 0);

    // FAC di ogni trama (nominativo) e celle MSC
    let mut facs: [Option<FacInfo>; 3] = [None, None, None];
    let p = MscParams::new(info.msc, info.protection, map.msc_cells_per_frame)?;
    let mut dil = CellDeinterleaver::<(Complex32, f32)>::new(p.n_mux, info.interleaving);
    let depth = crate::msc::interleaver_depth(info.interleaving);
    let mut frames = Vec::new();
    let mut pushed = 0usize;
    for k in 0..superframes {
        let block = &eq[k * nsf_sym..(k + 1) * nsf_sym];
        for f in 0..FRAMES_PER_SUPERFRAME {
            let (c, w) = demod.fac_cells(f, &block[f * spf..(f + 1) * spf]);
            if let Some(fi) = fac::decode_cells(&c, &w) {
                let id = usize::from(fi.frame_id) % 3;
                facs[id] = Some(fi);
            }
        }
        let mut cells: Vec<(Complex32, f32)> = Vec::with_capacity(FRAMES_PER_SUPERFRAME * p.n_mux);
        for (s, es) in block.iter().enumerate() {
            let mut taken = 0usize;
            for c in 0..map.num_carriers() {
                if map.kind(s, c) == CellKind::Msc && taken < map.msc_cells_in_symbol(s) {
                    cells.push((es.cells[c], es.weights[c]));
                    taken += 1;
                }
            }
        }
        for chunk in cells.chunks_exact(p.n_mux).take(FRAMES_PER_SUPERFRAME) {
            let out = dil.push(chunk)?;
            pushed += 1;
            if pushed >= depth {
                let (c, w): (Vec<Complex32>, Vec<f32>) = out.into_iter().unzip();
                frames.push(decode_frame(&p, &c, &w)?);
            }
        }
    }
    let callsign = fac::callsign_from(&facs);
    Some(Reception {
        mode,
        occupancy: info.occupancy,
        fac: info,
        callsign,
        freq_offset_hz,
        clock_ppm: drift * 1e6,
        first_superframe_48k: sym0 as f64 * ratio * DECIMATION as f64,
        frames,
    })
}

/// FAC della trama che comincia (guardia del simbolo 0) in `start`, se il CRC torna.
fn frame_fac(bb: &[Complex32], map: &CellMap, start: usize) -> Option<FacInfo> {
    let demod = Demodulator::new(map.clone());
    let ts = map.mode.symbol_size_rx();
    let spf = map.mode.symbols_per_frame();
    let raw: Option<Vec<Vec<Complex32>>> = (0..spf)
        .map(|s| demod.raw_cells(bb, start + s * ts))
        .collect();
    let eq = equalize_block(map, &raw?, 0);
    let (c, w) = demod.fac_cells(0, &eq);
    fac::decode_cells(&c, &w)
}

/// Trame MSC (bit) che trasportano un file col MOT: `run_in`/`run_out` come QSSTV (24 e 10)
/// o piu' corti; `fix` vuoto per l'invio intero, altrimenti i soli segmenti chiesti col BSR.
pub fn file_frames(
    s: &TxSettings,
    name: &str,
    data: &[u8],
    run_in: usize,
    run_out: usize,
    fix: &[usize],
) -> Option<Vec<Vec<u8>>> {
    let p = msc_params(s)?;
    let bits = p.input_bits();
    let plen = crate::packet::packet_bytes(bits);
    let mut enc = crate::mot::MotEncoder::new(name, data, plen)?;
    let mut pk = crate::packet::PacketEncoder::new(plen, 0)?;
    let list = enc.segment_list(run_in, run_out, fix);
    crate::mot::frames_for(&mut enc, &mut pk, &list, bits)
}
