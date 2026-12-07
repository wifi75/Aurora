//! Canale principale (MSC): codifica multilivello (MLC), interleaver delle celle e decodifica
//! a stadi.
//!
//! La codifica segue Dream, `mlc/MLC.cpp` (`CalculateParam`, `CMLCEncoder`), `mlc/QAMMapping.cpp`,
//! `tables/TableMLC.h` e `interleaver/SymbolInterleaver.cpp` (Volker Fischer, TU Darmstadt;
//! versione HamDRM di Ties Bos PA0MBO in QSSTV), GPL 2 o successive. HamDRM usa solo la parte B
//! (protezione uguale, N1 = 0) e nessuna gerarchia. Velocita' e interleaver per livello
//! confrontati con `channeldecode.cpp` del ricevitore di PA0MBO (`RatesSM16`, `RatesSM64`,
//! lunghezze del 4-QAM). La decodifica a stadi (livello 0, poi i successivi sapendo i bit gia'
//! decisi) e' scritta da capo.

use std::collections::VecDeque;

use rustfft::num_complex::Complex32;

use crate::coding::{
    Punct, code_rate, conv_encode, deinterleave, energy_dispersal, interleave, interleaver_table,
    puncturing_table, viterbi_decode,
};
use crate::params::{Interleaving, MscCoding};
use crate::qam::{bits_per_axis, demap_axis_level, map_point};

/// Codice del 4-QAM (`iCodRateCombMSC4SM`): 3/5.
const RATE_4SM: usize = 6;
/// Codici dei due livelli del 16-QAM per protezione 0 e 1 (`iCodRateCombMSC16SM`, senza RYlcm).
const RATES_16SM: [[usize; 2]; 2] = [[2, 7], [4, 9]];
/// Codici dei tre livelli del 64-QAM (`iCodRateCombMSC64SM`; HamDRM usa solo le prime due righe,
/// la protezione nel FAC e' un bit).
const RATES_64SM: [[usize; 3]; 4] = [[0, 4, 9], [2, 7, 10], [4, 9, 11], [7, 10, 12]];
/// Costante dell'interleaver delle celle (norma 7.6).
const CELL_INTERLEAVER_T0: usize = 5;

/// Un livello della codifica multilivello.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MscLevel {
    /// Indice dello schema di perforazione.
    pub rate: usize,
    /// Bit d'ingresso del livello per trama MSC.
    pub bits: usize,
    /// Costante dell'interleaver dei bit (`None`: nessun interleaver).
    pub t0: Option<usize>,
}

/// Parametri MSC di una trama logica.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MscParams {
    pub coding: MscCoding,
    /// Celle MSC per trama (`iN_mux`).
    pub n_mux: usize,
    pub levels: Vec<MscLevel>,
}

impl MscParams {
    /// Parametri per modulazione, protezione (0/1 in HamDRM) e celle per trama.
    pub fn new(coding: MscCoding, protection: u8, n_mux: usize) -> Option<Self> {
        let p = usize::from(protection);
        let (rates, t0s): (Vec<usize>, Vec<Option<usize>>) = match coding {
            MscCoding::Qam4 => (vec![RATE_4SM], vec![Some(21)]),
            MscCoding::Qam16 => (RATES_16SM.get(p)?.to_vec(), vec![Some(13), Some(21)]),
            MscCoding::Qam64 => (
                RATES_64SM.get(p)?.to_vec(),
                vec![None, Some(13), Some(21)],
            ),
        };
        let avail = (2 * n_mux).checked_sub(12)?;
        let mut levels = Vec::with_capacity(rates.len());
        for (rate, t0) in rates.into_iter().zip(t0s) {
            let (rx, ry) = code_rate(rate)?;
            levels.push(MscLevel {
                rate,
                bits: rx * (avail / ry),
                t0,
            });
        }
        Some(MscParams {
            coding,
            n_mux,
            levels,
        })
    }

    /// Bit utili per trama MSC (somma dei livelli).
    pub fn input_bits(&self) -> usize {
        self.levels.iter().map(|l| l.bits).sum()
    }

    fn puncturing(&self, level: &MscLevel) -> Option<Vec<Punct>> {
        puncturing_table(0, level.bits, 0, level.rate, 2 * self.n_mux, false)
    }
}

/// Codifica una trama MSC: `bits` lungo [`MscParams::input_bits`] -> `n_mux` celle.
pub fn encode_frame(p: &MscParams, bits: &[u8]) -> Option<Vec<Complex32>> {
    if bits.len() != p.input_bits() {
        return None;
    }
    let mut data = bits.to_vec();
    energy_dispersal(&mut data, 0);
    let mut coded: Vec<Vec<u8>> = Vec::with_capacity(p.levels.len());
    let mut pos = 0usize;
    for level in &p.levels {
        let mut enc = conv_encode(&data[pos..pos + level.bits], &p.puncturing(level)?);
        pos += level.bits;
        if enc.len() != 2 * p.n_mux {
            return None;
        }
        if let Some(t0) = level.t0 {
            interleave(&mut enc, 0, t0);
        }
        coded.push(enc);
    }
    Some(map_levels(p.coding, &coded, p.n_mux))
}

/// Celle dai bit codificati dei livelli: pari -> reale, dispari -> immaginaria, livello 0 nel
/// bit piu' alto dell'indice dell'asse.
fn map_levels(coding: MscCoding, coded: &[Vec<u8>], n: usize) -> Vec<Complex32> {
    (0..n)
        .map(|i| {
            let (mut re, mut im) = (0u8, 0u8);
            for lv in coded {
                re = (re << 1) | (lv[2 * i] & 1);
                im = (im << 1) | (lv[2 * i + 1] & 1);
            }
            map_point(coding, re, im)
        })
        .collect()
}

/// Decodifica a stadi di una trama MSC (celle equalizzate e pesi). Restituisce i bit utili.
pub fn decode_frame(p: &MscParams, cells: &[Complex32], weights: &[f32]) -> Option<Vec<u8>> {
    let n = p.n_mux;
    if cells.len() != n || weights.len() != n || p.levels.len() != bits_per_axis(p.coding) {
        return None;
    }
    // bit codificati gia' decisi (dopo l'interleaver) per ogni posizione 2i / 2i+1
    let mut known = vec![0u8; 2 * n];
    let mut out = Vec::with_capacity(p.input_bits());
    for (l, level) in p.levels.iter().enumerate() {
        let mut soft = Vec::with_capacity(2 * n);
        for (i, (c, &w)) in cells.iter().zip(weights.iter()).enumerate() {
            soft.push(demap_axis_level(p.coding, c.re, w, l, known[2 * i]));
            soft.push(demap_axis_level(p.coding, c.im, w, l, known[2 * i + 1]));
        }
        if let Some(t0) = level.t0 {
            deinterleave(&mut soft, 0, t0);
        }
        let punct = p.puncturing(level)?;
        let bits = viterbi_decode(&soft, &punct)?;
        if l + 1 < p.levels.len() {
            let mut enc = conv_encode(&bits, &punct);
            if let Some(t0) = level.t0 {
                interleave(&mut enc, 0, t0);
            }
            for (k, e) in known.iter_mut().zip(enc.iter()) {
                *k = (*k << 1) | (e & 1);
            }
        }
        out.extend(bits);
    }
    energy_dispersal(&mut out, 0);
    Some(out)
}

/// Profondita' dell'interleaver delle celle, in trame.
pub fn interleaver_depth(i: Interleaving) -> usize {
    match i {
        Interleaving::Long => 5,
        Interleaving::Short => 1,
    }
}

/// Interleaver delle celle (trasmissione): la cella `i` della trama in uscita viene dalla
/// trama logica di `i mod D` trame prima, posizione `tabella[i]`. All'avvio le trame mancanti
/// valgono zero, come la memoria azzerata di Dream.
pub struct CellInterleaver<T> {
    table: Vec<usize>,
    depth: usize,
    /// Ultime `depth` trame logiche, la piu' recente in testa.
    mem: VecDeque<Vec<T>>,
}

impl<T: Copy + Default> CellInterleaver<T> {
    pub fn new(n_mux: usize, interleaving: Interleaving) -> Self {
        CellInterleaver {
            table: interleaver_table(n_mux, CELL_INTERLEAVER_T0),
            depth: interleaver_depth(interleaving),
            mem: VecDeque::new(),
        }
    }

    /// Una trama logica dentro, una trama da trasmettere fuori. `None` se la lunghezza e'
    /// sbagliata.
    pub fn push(&mut self, frame: &[T]) -> Option<Vec<T>> {
        if frame.len() != self.table.len() {
            return None;
        }
        self.mem.push_front(frame.to_vec());
        self.mem.truncate(self.depth);
        Some(
            self.table
                .iter()
                .enumerate()
                .map(|(i, &j)| {
                    self.mem
                        .get(i % self.depth)
                        .map(|f| f[j])
                        .unwrap_or_default()
                })
                .collect(),
        )
    }
}

/// Deinterleaver delle celle (ricezione): dopo la trama ricevuta `t` restituisce la trama
/// logica `t - (D - 1)`; le prime `D - 1` restituite sono incomplete.
pub struct CellDeinterleaver<T> {
    table: Vec<usize>,
    depth: usize,
    /// Trame logiche in costruzione, la piu' vecchia in testa.
    pending: VecDeque<Vec<T>>,
}

impl<T: Copy + Default> CellDeinterleaver<T> {
    pub fn new(n_mux: usize, interleaving: Interleaving) -> Self {
        let depth = interleaver_depth(interleaving);
        CellDeinterleaver {
            table: interleaver_table(n_mux, CELL_INTERLEAVER_T0),
            depth,
            pending: (0..depth).map(|_| vec![T::default(); n_mux]).collect(),
        }
    }

    /// Una trama ricevuta dentro, la trama logica completa piu' vecchia fuori.
    pub fn push(&mut self, frame: &[T]) -> Option<Vec<T>> {
        if frame.len() != self.table.len() {
            return None;
        }
        let d = self.depth;
        for (i, (&j, &v)) in self.table.iter().zip(frame.iter()).enumerate() {
            // ritardo i mod D: la trama logica sta D-1-(i mod D) posizioni dopo la piu' vecchia
            if let Some(f) = self.pending.get_mut(d - 1 - i % d) {
                f[j] = v;
            }
        }
        let done = self.pending.pop_front();
        self.pending.push_back(vec![T::default(); self.table.len()]);
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cellmap::CellMap;
    use crate::params::{RobustnessMode, SpectrumOccupancy};

    const CODINGS: [MscCoding; 3] = [MscCoding::Qam4, MscCoding::Qam16, MscCoding::Qam64];

    fn bits(n: usize, seed: u32) -> Vec<u8> {
        let mut x = seed.wrapping_mul(2_654_435_761).max(1);
        (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                (x & 1) as u8
            })
            .collect()
    }

    fn all_params() -> Vec<(RobustnessMode, SpectrumOccupancy, MscParams)> {
        let mut v = Vec::new();
        for mode in RobustnessMode::ALL {
            for so in SpectrumOccupancy::ALL {
                let n = CellMap::new(mode, so).msc_cells_per_frame;
                for coding in CODINGS {
                    for prot in 0..2u8 {
                        let p = MscParams::new(coding, prot, n).expect("parametri");
                        v.push((mode, so, p));
                    }
                }
            }
        }
        v
    }

    #[test]
    fn ogni_livello_riempie_esattamente_la_trama() {
        for (mode, so, p) in all_params() {
            for level in &p.levels {
                let punct = p.puncturing(level).expect("perforazione");
                let enc = conv_encode(&vec![0u8; level.bits], &punct);
                assert_eq!(enc.len(), 2 * p.n_mux, "{mode:?} {so:?} {:?}", p.coding);
            }
        }
    }

    #[test]
    fn lunghezze_4qam_come_pa0mbo() {
        // channeldecode.cpp: L[1] per modo (A, B, E) e banda (SO_0, SO_1)
        let want = [[768, 837], [537, 627], [399, 435]];
        for (mi, mode) in RobustnessMode::ALL.iter().enumerate() {
            for (si, so) in SpectrumOccupancy::ALL.iter().enumerate() {
                let n = CellMap::new(*mode, *so).msc_cells_per_frame;
                let p = MscParams::new(MscCoding::Qam4, 0, n).expect("parametri");
                assert_eq!(p.input_bits(), want[mi][si], "{mode:?} {so:?}");
            }
        }
    }

    #[test]
    fn interleaver_delle_celle_mai_su_potenze_di_due() {
        for mode in RobustnessMode::ALL {
            for so in SpectrumOccupancy::ALL {
                let n = CellMap::new(mode, so).msc_cells_per_frame;
                assert!(!n.is_power_of_two(), "{mode:?} {so:?} {n}");
            }
        }
    }

    #[test]
    fn trama_avanti_e_indietro_senza_rumore() {
        for (mode, so, p) in all_params() {
            let b = bits(p.input_bits(), p.n_mux as u32);
            let cells = encode_frame(&p, &b).expect("codifica");
            assert_eq!(cells.len(), p.n_mux);
            let got = decode_frame(&p, &cells, &vec![1.0; p.n_mux]).expect("decodifica");
            assert_eq!(got, b, "{mode:?} {so:?} {:?}", p.coding);
        }
    }

    /// Rumore gaussiano deterministico (Box-Muller su xorshift).
    fn noise(cells: &mut [Complex32], snr_db: f32, seed: u32) {
        let mut x = seed.max(1);
        let mut u = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (f64::from(x) + 1.0) / (f64::from(u32::MAX) + 2.0)
        };
        let sigma = (10f64.powf(-f64::from(snr_db) / 10.0) / 2.0).sqrt();
        for c in cells.iter_mut() {
            let r = (-2.0 * u().ln()).sqrt() * sigma;
            let a = 2.0 * std::f64::consts::PI * u();
            *c += Complex32::new((r * a.cos()) as f32, (r * a.sin()) as f32);
        }
    }

    #[test]
    fn decodifica_a_stadi_col_rumore() {
        // SNR per cella sopra la soglia di ciascuna modulazione: nessun errore atteso
        let mode = RobustnessMode::B;
        let n = CellMap::new(mode, SpectrumOccupancy::So1).msc_cells_per_frame;
        for (coding, snr) in [
            (MscCoding::Qam4, 5.0),
            (MscCoding::Qam16, 13.0),
            (MscCoding::Qam64, 19.0),
        ] {
            for prot in 0..2u8 {
                let p = MscParams::new(coding, prot, n).expect("parametri");
                let b = bits(p.input_bits(), 99);
                let mut cells = encode_frame(&p, &b).expect("codifica");
                noise(&mut cells, snr, 7 + u32::from(prot));
                let got = decode_frame(&p, &cells, &vec![1.0; n]).expect("decodifica");
                let errors = got.iter().zip(b.iter()).filter(|(a, b)| a != b).count();
                assert_eq!(errors, 0, "{coding:?} protezione {prot}");
            }
        }
    }

    #[test]
    fn interleaver_delle_celle_avanti_e_indietro() {
        for il in [Interleaving::Short, Interleaving::Long] {
            let n = 703usize;
            let d = interleaver_depth(il);
            let mut tx = CellInterleaver::<u32>::new(n, il);
            let mut rx = CellDeinterleaver::<u32>::new(n, il);
            let frames: Vec<Vec<u32>> = (0..12u32)
                .map(|f| (0..n as u32).map(|i| f * 10_000 + i + 1).collect())
                .collect();
            for (t, f) in frames.iter().enumerate() {
                let sent = tx.push(f).expect("trama");
                // ogni trama trasmessa rimescola le celle (anche con profondita' 1)
                assert_ne!(&sent, f);
                let back = rx.push(&sent).expect("trama");
                if t + 1 >= d {
                    assert_eq!(back, frames[t + 1 - d], "{il:?} trama {t}");
                }
            }
        }
    }
}
