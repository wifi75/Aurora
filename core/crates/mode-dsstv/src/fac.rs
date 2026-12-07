//! FAC di HamDRM: 48 bit per trama (40 di parametri e nominativo, 8 di CRC), codice 3/5,
//! interleaver t0 = 21, 4-QAM su 45 celle.
//!
//! Disposizione dei bit da Dream di QSSTV, `FAC/FAC.cpp` (Volker Fischer, adattato da Ties Bos
//! PA0MBO), e dal ricevitore di PA0MBO, `channeldecode.cpp` (RXAMADRM); GPL 2 o successive.
//!
//! | bit | contenuto |
//! |---|---|
//! | 0-1 | identita' della trama nella supertrama: 11, 01, 10 |
//! | 2 | occupazione di banda (0 = SO_0, 1 = SO_1) |
//! | 3 | interleaver (0 = lungo, 1 = corto) |
//! | 4 | modo MSC (0 = 64-QAM, 1 = 16 o 4-QAM) |
//! | 5 | protezione (0 = alta, 1 = normale) |
//! | 6 | audio/dati (1 = dati) |
//! | 7-8 | identificativo del pacchetto |
//! | 9 | MSC esteso (1 = 4-QAM) |
//! | 10-30 | tre caratteri del nominativo, 7 bit ciascuno |
//! | 31-39 | zero |
//! | 40-47 | CRC-8 |

use rustfft::num_complex::Complex32;

use crate::coding::{
    FAC_CODE_RATE, Punct, conv_encode, crc8, deinterleave, energy_dispersal, interleave,
    puncturing_table, viterbi_decode,
};
use crate::params::{FAC_BITS, FAC_CELLS, Interleaving, MscCoding, SpectrumOccupancy};
use crate::qam::{demap_qam4, map_qam4};

/// Lunghezza massima del nominativo nel FAC (tre trame da tre caratteri).
pub const MAX_LABEL: usize = 9;
const FAC_INTERLEAVER_T0: usize = 21;

/// Contenuto del FAC di una trama.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacInfo {
    /// Posizione della trama nella supertrama (0, 1, 2).
    pub frame_id: u8,
    pub occupancy: SpectrumOccupancy,
    pub interleaving: Interleaving,
    pub msc: MscCoding,
    /// Protezione del MSC: 0 alta, 1 normale.
    pub protection: u8,
    /// Identificativo del pacchetto (2 bit).
    pub packet_id: u8,
    /// Tre caratteri ASCII a 7 bit del nominativo (0 = vuoto).
    pub label: [u8; 3],
}

impl FacInfo {
    /// FAC della trama `frame_id` per il nominativo `callsign` (fino a 9 caratteri).
    pub fn for_frame(
        frame_id: u8,
        callsign: &str,
        occupancy: SpectrumOccupancy,
        interleaving: Interleaving,
        msc: MscCoding,
        protection: u8,
    ) -> Self {
        let bytes: Vec<u8> = callsign.bytes().take(MAX_LABEL).collect();
        let mut label = [0u8; 3];
        for (j, l) in label.iter_mut().enumerate() {
            let i = usize::from(frame_id) * 3 + j;
            *l = bytes.get(i).copied().unwrap_or(0) & 0x7f;
        }
        FacInfo {
            frame_id,
            occupancy,
            interleaving,
            msc,
            protection,
            packet_id: 0,
            label,
        }
    }

    /// I 48 bit (CRC compreso).
    pub fn to_bits(&self) -> [u8; FAC_BITS] {
        let mut b = [0u8; FAC_BITS];
        let mut pos = 0usize;
        let mut put = |v: u32, n: usize, b: &mut [u8; FAC_BITS]| {
            for k in (0..n).rev() {
                b[pos] = ((v >> k) & 1) as u8;
                pos += 1;
            }
        };
        let id = match self.frame_id % 3 {
            0 => 3,
            1 => 1,
            _ => 2,
        };
        put(id, 2, &mut b);
        put(
            u32::from(self.occupancy == SpectrumOccupancy::So1),
            1,
            &mut b,
        );
        put(
            u32::from(self.interleaving == Interleaving::Short),
            1,
            &mut b,
        );
        put(u32::from(self.msc != MscCoding::Qam64), 1, &mut b);
        put(u32::from(self.protection & 1), 1, &mut b);
        put(1, 1, &mut b); // dati
        put(u32::from(self.packet_id & 3), 2, &mut b);
        put(u32::from(self.msc == MscCoding::Qam4), 1, &mut b);
        for c in self.label {
            put(u32::from(c & 0x7f), 7, &mut b);
        }
        let crc = crc8(&b[..40]);
        for k in 0..8 {
            b[40 + k] = (crc >> (7 - k)) & 1;
        }
        b
    }

    /// Legge i 48 bit; `None` se il CRC non torna o i valori non sono validi.
    pub fn from_bits(b: &[u8]) -> Option<Self> {
        if b.len() != FAC_BITS {
            return None;
        }
        let crc = (0..8).fold(0u8, |acc, k| acc | ((b[40 + k] & 1) << (7 - k)));
        if crc8(&b[..40]) != crc {
            return None;
        }
        let get = |from: usize, n: usize| -> u32 {
            (from..from + n).fold(0u32, |acc, i| (acc << 1) | u32::from(b[i] & 1))
        };
        // come PA0MBO: (2*b0 + b1) % 3 -> 11 = 0, 01 = 1, 10 = 2
        let frame_id = (get(0, 2) % 3) as u8;
        let occupancy = if get(2, 1) == 1 {
            SpectrumOccupancy::So1
        } else {
            SpectrumOccupancy::So0
        };
        let interleaving = if get(3, 1) == 1 {
            Interleaving::Short
        } else {
            Interleaving::Long
        };
        let msc_mode = get(4, 1) + if get(6, 1) == 1 { 2 * get(9, 1) } else { 0 };
        let msc = match msc_mode {
            0 => MscCoding::Qam64,
            1 => MscCoding::Qam16,
            3 => MscCoding::Qam4,
            _ => return None,
        };
        let mut label = [0u8; 3];
        for (j, l) in label.iter_mut().enumerate() {
            *l = get(10 + 7 * j, 7) as u8;
        }
        Some(FacInfo {
            frame_id,
            occupancy,
            interleaving,
            msc,
            protection: get(5, 1) as u8,
            packet_id: get(7, 2) as u8,
            label,
        })
    }
}

fn fac_puncturing() -> Option<Vec<Punct>> {
    puncturing_table(0, FAC_BITS, 0, FAC_CODE_RATE, 2 * FAC_CELLS, true)
}

/// Codifica completa del FAC: 45 celle 4-QAM, nell'ordine delle posizioni FAC della trama.
pub fn encode_cells(info: &FacInfo) -> Option<Vec<Complex32>> {
    let mut bits = info.to_bits().to_vec();
    energy_dispersal(&mut bits, 0);
    let mut coded = conv_encode(&bits, &fac_puncturing()?);
    if coded.len() != 2 * FAC_CELLS {
        return None;
    }
    interleave(&mut coded, 0, FAC_INTERLEAVER_T0);
    Some(map_qam4(&coded))
}

/// Decodifica del FAC da 45 celle gia' equalizzate; `weights` e' l'affidabilita' di ciascuna
/// (per esempio |H|^2 del canale). `None` se il CRC non torna.
pub fn decode_cells(cells: &[Complex32], weights: &[f32]) -> Option<FacInfo> {
    if cells.len() != FAC_CELLS || weights.len() != FAC_CELLS {
        return None;
    }
    let mut soft = demap_qam4(cells, weights);
    deinterleave(&mut soft, 0, FAC_INTERLEAVER_T0);
    let mut bits = viterbi_decode(&soft, &fac_puncturing()?)?;
    energy_dispersal(&mut bits, 0);
    FacInfo::from_bits(&bits)
}

/// Ricompone il nominativo dai FAC delle tre trame (indice = `frame_id`).
pub fn callsign_from(frames: &[Option<FacInfo>; 3]) -> Option<String> {
    let mut s = String::new();
    for f in frames {
        let f = f.as_ref()?;
        for &c in &f.label {
            if c != 0 {
                s.push(char::from(c));
            }
        }
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(frame: u8) -> FacInfo {
        FacInfo::for_frame(
            frame,
            "IU3ABC",
            SpectrumOccupancy::So1,
            Interleaving::Long,
            MscCoding::Qam16,
            0,
        )
    }

    #[test]
    fn bit_avanti_e_indietro() {
        for msc in [MscCoding::Qam4, MscCoding::Qam16, MscCoding::Qam64] {
            for frame in 0..3u8 {
                let mut i = info(frame);
                i.msc = msc;
                let b = i.to_bits();
                assert!(b[31..40].iter().all(|&x| x == 0));
                assert_eq!(FacInfo::from_bits(&b), Some(i));
            }
        }
    }

    #[test]
    fn crc_sbagliato_scartato() {
        let mut b = info(0).to_bits();
        b[12] ^= 1;
        assert_eq!(FacInfo::from_bits(&b), None);
    }

    #[test]
    fn celle_avanti_e_indietro_e_nominativo() {
        let mut frames: [Option<FacInfo>; 3] = [None, None, None];
        for frame in 0..3u8 {
            let cells = encode_cells(&info(frame)).expect("codifica");
            assert_eq!(cells.len(), FAC_CELLS);
            let got = decode_cells(&cells, &[1.0; FAC_CELLS]).expect("decodifica");
            assert_eq!(got, info(frame));
            let id = usize::from(got.frame_id);
            frames[id] = Some(got);
        }
        assert_eq!(callsign_from(&frames).as_deref(), Some("IU3ABC"));
    }
}
