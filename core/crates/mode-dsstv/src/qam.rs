//! Mappatura QAM (4, 16, 64 standard) e demappatura morbida a massimo logaritmico.
//!
//! Tabelle gia' normalizzate da Dream, `tables/TableQAMMapping.h` e `mlc/QAMMapping.cpp`
//! (Volker Fischer, TU Darmstadt), GPL 2 o successive. Per ogni asse l'indice e'
//! `(y0 << 2) | (y1 << 1) | y2` (64-QAM), `(y0 << 1) | y1` (16-QAM), `y0` (4-QAM); la parte
//! reale prende i bit pari, l'immaginaria i dispari.
//!
//! Convenzione dei valori morbidi: positivo = bit 0 piu' probabile, negativo = bit 1.

use rustfft::num_complex::Complex32;

use crate::params::MscCoding;

const QAM4: [f32; 2] = [0.707_106_77, -0.707_106_77];
const QAM16: [f32; 4] = [0.948_683_3, -0.316_227_77, 0.316_227_77, -0.948_683_3];
const QAM64: [f32; 8] = [
    1.080_123_4,
    -0.154_303_35,
    0.462_910_05,
    -0.771_516_75,
    0.771_516_75,
    -0.462_910_05,
    0.154_303_35,
    -1.080_123_4,
];

/// Bit per asse.
pub fn bits_per_axis(coding: MscCoding) -> usize {
    match coding {
        MscCoding::Qam4 => 1,
        MscCoding::Qam16 => 2,
        MscCoding::Qam64 => 3,
    }
}

fn table(coding: MscCoding) -> &'static [f32] {
    match coding {
        MscCoding::Qam4 => &QAM4,
        MscCoding::Qam16 => &QAM16,
        MscCoding::Qam64 => &QAM64,
    }
}

/// Un punto della costellazione. `re_bits` e `im_bits` sono i bit di ciascun asse, il primo
/// (livello 0) nel bit piu' alto.
pub fn map_point(coding: MscCoding, re_bits: u8, im_bits: u8) -> Complex32 {
    let t = table(coding);
    let mask = (t.len() - 1) as u8;
    Complex32::new(
        t[usize::from(re_bits & mask)],
        t[usize::from(im_bits & mask)],
    )
}

/// 4-QAM di una sequenza di bit: (pari -> reale, dispari -> immaginaria).
pub fn map_qam4(bits: &[u8]) -> Vec<Complex32> {
    bits.chunks(2)
        .map(|p| {
            map_point(
                MscCoding::Qam4,
                p[0] & 1,
                p.get(1).copied().unwrap_or(0) & 1,
            )
        })
        .collect()
}

/// Valori morbidi dei bit di un asse: per ogni livello, distanza minima dai punti col bit a 1
/// meno distanza minima dai punti col bit a 0 (massimo logaritmico), pesata con `weight`.
pub fn demap_axis(coding: MscCoding, x: f32, weight: f32, out: &mut [f32]) {
    let t = table(coding);
    let nb = bits_per_axis(coding);
    for (level, o) in out.iter_mut().enumerate().take(nb) {
        let shift = nb - 1 - level;
        let mut d0 = f32::INFINITY;
        let mut d1 = f32::INFINITY;
        for (idx, a) in t.iter().enumerate() {
            let d = (x - a) * (x - a);
            if (idx >> shift) & 1 == 0 {
                d0 = d0.min(d);
            } else {
                d1 = d1.min(d);
            }
        }
        *o = (d1 - d0) * weight;
    }
}

/// Valore morbido del bit di livello `level` di un asse sapendo gia' i bit dei livelli
/// precedenti (`known`, livello 0 nel bit piu' alto, `level` bit in tutto): decodifica a stadi
/// della modulazione multilivello. Con `level = 0` coincide con [`demap_axis`].
pub fn demap_axis_level(coding: MscCoding, x: f32, weight: f32, level: usize, known: u8) -> f32 {
    let t = table(coding);
    let nb = bits_per_axis(coding);
    if level >= nb {
        return 0.0;
    }
    let shift = nb - 1 - level;
    let mut d0 = f32::INFINITY;
    let mut d1 = f32::INFINITY;
    for (idx, a) in t.iter().enumerate() {
        if level > 0 && (idx >> (shift + 1)) as u8 != known {
            continue;
        }
        let d = (x - a) * (x - a);
        if (idx >> shift) & 1 == 0 {
            d0 = d0.min(d);
        } else {
            d1 = d1.min(d);
        }
    }
    (d1 - d0) * weight
}

/// 4-QAM: due valori morbidi per cella (reale, immaginaria), pesati con `weights[i]`.
pub fn demap_qam4(cells: &[Complex32], weights: &[f32]) -> Vec<f32> {
    let mut out = Vec::with_capacity(cells.len() * 2);
    for (c, w) in cells.iter().zip(weights.iter()) {
        let mut b = [0.0f32; 1];
        demap_axis(MscCoding::Qam4, c.re, *w, &mut b);
        out.push(b[0]);
        demap_axis(MscCoding::Qam4, c.im, *w, &mut b);
        out.push(b[0]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn potenza_media_unitaria() {
        for coding in [MscCoding::Qam4, MscCoding::Qam16, MscCoding::Qam64] {
            let n = 1u8 << bits_per_axis(coding);
            let mut p = 0.0f64;
            for r in 0..n {
                for i in 0..n {
                    p += f64::from(map_point(coding, r, i).norm_sqr());
                }
            }
            let mean = p / f64::from(n) / f64::from(n);
            assert!((mean - 1.0).abs() < 1e-5, "{coding:?} {mean}");
        }
    }

    #[test]
    fn demappatura_ritrova_i_bit() {
        for coding in [MscCoding::Qam4, MscCoding::Qam16, MscCoding::Qam64] {
            let nb = bits_per_axis(coding);
            for v in 0..(1u8 << nb) {
                let p = map_point(coding, v, 0);
                let mut soft = [0.0f32; 3];
                demap_axis(coding, p.re, 1.0, &mut soft);
                for (level, s) in soft.iter().enumerate().take(nb) {
                    let bit = (v >> (nb - 1 - level)) & 1;
                    assert!(
                        if bit == 0 { *s > 0.0 } else { *s < 0.0 },
                        "{coding:?} {v} {level}"
                    );
                }
            }
        }
    }
}
