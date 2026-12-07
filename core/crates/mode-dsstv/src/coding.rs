//! Codifica di canale HamDRM: dispersione di energia, CRC, codice convoluzionale con
//! perforazione, interleaver dei bit e decodifica di Viterbi a decisione morbida.
//!
//! Tradotto da Dream (`mlc/EnergyDispersal.cpp`, `mlc/ConvEncoder.cpp`, `mlc/ChannelCode.cpp`,
//! `tables/TableMLC.h`, `interleaver/BlockInterleaver.cpp`, `util/CRC.cpp`; Volker Fischer,
//! TU Darmstadt), GPL 2 o successive. Il decodificatore di Viterbi e' scritto da capo: stesso
//! traliccio del codificatore, metrica a correlazione dei valori morbidi.

/// Lunghezza di vincolo del codice.
pub const CONSTRAINT_LENGTH: usize = 7;
/// Bit di coda (riportano il codificatore a zero).
pub const TAIL_BITS: usize = CONSTRAINT_LENGTH - 1;
const NUM_STATES: usize = 1 << (CONSTRAINT_LENGTH - 1);

/// Polinomi generatori (ottale della norma 133, 171, 145, 133) gia' invertiti come in Dream:
/// il bit piu' recente sta nel bit meno significativo del registro.
const GENERATORS: [u8; 4] = [0o155, 0o117, 0o123, 0o155];

/// Schemi di perforazione di un passo: quali delle quattro uscite si trasmettono.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Punct {
    P0001,
    P0011,
    P0101,
    P0111,
    P1111,
}

impl Punct {
    /// Indici dei generatori trasmessi, nell'ordine di Dream.
    pub fn outputs(self) -> &'static [usize] {
        match self {
            Punct::P0001 => &[0],
            Punct::P0011 => &[0, 1],
            Punct::P0101 => &[0, 2],
            Punct::P0111 => &[0, 1, 2],
            Punct::P1111 => &[0, 1, 2, 3],
        }
    }
}

use Punct::{P0001, P0011, P0101, P0111, P1111};

/// Schemi di perforazione `iPuncturingPatterns` di Dream (indice = codice di velocita').
const PUNCTURING: [&[Punct]; 13] = [
    &[P1111],
    &[P1111, P0111, P0111],
    &[P0111],
    &[P0111, P0111, P0111, P0011],
    &[P0011],
    &[P0011, P0101, P0011, P0001],
    &[P0011, P0001, P0011],
    &[P0011, P0001],
    &[P0011, P0001, P0001, P0011, P0001, P0001, P0011, P0001],
    &[P0011, P0001, P0001],
    &[P0011, P0001, P0001, P0001],
    &[P0011, P0001, P0001, P0001, P0001, P0001, P0001],
    &[P0011, P0001, P0001, P0001, P0001, P0001, P0001, P0001],
];

/// Schemi per i bit di coda `iPunctPatTailbits`.
const TAIL_PUNCTURING: [[Punct; 6]; 12] = [
    [P0011, P0011, P0011, P0011, P0011, P0011],
    [P0111, P0011, P0011, P0011, P0011, P0011],
    [P0111, P0011, P0011, P0111, P0011, P0011],
    [P0111, P0111, P0011, P0111, P0011, P0011],
    [P0111, P0111, P0011, P0111, P0111, P0011],
    [P0111, P0111, P0111, P0111, P0111, P0011],
    [P0111, P0111, P0111, P0111, P0111, P0111],
    [P1111, P0111, P0111, P0111, P0111, P0111],
    [P1111, P0111, P0111, P1111, P0111, P0111],
    [P1111, P1111, P0111, P1111, P0111, P0111],
    [P1111, P1111, P0111, P1111, P0111, P1111],
    [P1111, P1111, P1111, P1111, P0111, P1111],
];

/// Codice di velocita' del FAC (`iCodRateCombFDC4SM`): 3/5.
pub const FAC_CODE_RATE: usize = 6;

/// Bit d'ingresso e bit trasmessi di uno schema (`RX`, `RY` della norma).
pub fn code_rate(rate: usize) -> Option<(usize, usize)> {
    let pat = PUNCTURING.get(rate)?;
    let ones: usize = pat.iter().map(|p| p.outputs().len()).sum();
    Some((pat.len(), ones))
}

/// Tabella di perforazione per ogni passo del codificatore (bit di coda compresi), come
/// `GenPuncPatTable` di Dream. `n2_cells` e' N2 (celle della parte B) per il calcolo dello
/// schema dei bit di coda; con `fac = true` la coda usa lo schema normale.
pub fn puncturing_table(
    bits_a: usize,
    bits_b: usize,
    rate_a: usize,
    rate_b: usize,
    tail_param: usize,
    fac: bool,
) -> Option<Vec<Punct>> {
    let pat_a = PUNCTURING.get(rate_a)?;
    let pat_b = PUNCTURING.get(rate_b)?;
    let (_, ry_b) = code_rate(rate_b)?;
    let n = bits_a + bits_b;
    let tail_idx = {
        let t = tail_param.checked_sub(12)?;
        t - ry_b * (t / ry_b)
    };
    let tail = TAIL_PUNCTURING.get(tail_idx)?;
    let mut out = Vec::with_capacity(n + TAIL_BITS);
    for i in 0..n + TAIL_BITS {
        if i < bits_a {
            out.push(pat_a[i % pat_a.len()]);
        } else if i < n || fac {
            out.push(pat_b[(i - bits_a) % pat_b.len()]);
        } else {
            out.push(tail[i - n]);
        }
    }
    Some(out)
}

fn parity(x: u8) -> u8 {
    (x.count_ones() & 1) as u8
}

/// Codificatore convoluzionale: `bits` (0/1) piu' i bit di coda, perforati con `punct`
/// (lungo `bits.len() + TAIL_BITS`).
pub fn conv_encode(bits: &[u8], punct: &[Punct]) -> Vec<u8> {
    let mut out = Vec::with_capacity(punct.len() * 4);
    let mut reg: u8 = 0;
    for (i, p) in punct.iter().enumerate() {
        reg <<= 1;
        if i < bits.len() && bits[i] & 1 != 0 {
            reg |= 1;
        }
        for &g in p.outputs() {
            out.push(parity(reg & GENERATORS[g]));
        }
    }
    out
}

/// Viterbi a decisione morbida per il codice terminato. `soft` ha un valore per bit
/// trasmesso (positivo = 0); restituisce `punct.len() - TAIL_BITS` bit, oppure `None` se la
/// lunghezza non torna.
pub fn viterbi_decode(soft: &[f32], punct: &[Punct]) -> Option<Vec<u8>> {
    let needed: usize = punct.iter().map(|p| p.outputs().len()).sum();
    if soft.len() != needed || punct.len() < TAIL_BITS {
        return None;
    }
    // uscite attese per (stato, bit nuovo): stato = ultimi 6 bit, registro = (stato << 1) | b
    let mut expect = [[0u8; 2]; NUM_STATES];
    for (s, e) in expect.iter_mut().enumerate() {
        for (b, eb) in e.iter_mut().enumerate() {
            let reg = ((s << 1) | b) as u8 & 0x7f;
            let mut v = 0u8;
            for (gi, g) in GENERATORS.iter().enumerate() {
                v |= parity(reg & g) << gi;
            }
            *eb = v;
        }
    }
    const NEG: f32 = f32::NEG_INFINITY;
    let mut metric = [NEG; NUM_STATES];
    metric[0] = 0.0;
    let steps = punct.len();
    let mut decisions: Vec<[u8; NUM_STATES]> = Vec::with_capacity(steps);
    let mut pos = 0usize;
    for p in punct {
        let outs = p.outputs();
        let sv = &soft[pos..pos + outs.len()];
        pos += outs.len();
        let mut next = [NEG; NUM_STATES];
        let mut dec = [0u8; NUM_STATES];
        for s in 0..NUM_STATES {
            let m = metric[s];
            if m == NEG {
                continue;
            }
            for (b, &e) in expect[s].iter().enumerate() {
                let mut bm = 0.0f32;
                for (k, &g) in outs.iter().enumerate() {
                    let bit = (e >> g) & 1;
                    bm += if bit == 0 { sv[k] } else { -sv[k] };
                }
                let ns = ((s << 1) | b) & (NUM_STATES - 1);
                let cand = m + bm;
                if cand > next[ns] {
                    next[ns] = cand;
                    // si ricorda il bit piu' vecchio uscito dal registro: identifica lo stato
                    // precedente
                    dec[ns] = ((s >> (CONSTRAINT_LENGTH - 2)) & 1) as u8;
                }
            }
        }
        metric = next;
        decisions.push(dec);
    }
    // codice terminato: si parte dallo stato 0
    let mut state = 0usize;
    let mut bits = vec![0u8; steps];
    for t in (0..steps).rev() {
        bits[t] = (state & 1) as u8;
        let old = usize::from(decisions[t][state]);
        state = (state >> 1) | (old << (CONSTRAINT_LENGTH - 2));
    }
    bits.truncate(steps - TAIL_BITS);
    Some(bits)
}

/// Dispersione di energia (PRBS x^9 + x^5 + 1, registro a uno): XOR in posto. `vspp_len` bit
/// iniziali usano un registro a parte, come in Dream.
pub fn energy_dispersal(bits: &mut [u8], vspp_len: usize) {
    let mut reg_vspp: u32 = !0;
    let mut reg_spp: u32 = !0;
    for (i, b) in bits.iter_mut().enumerate() {
        let reg = if i < vspp_len {
            &mut reg_vspp
        } else {
            &mut reg_spp
        };
        let prbs = (((*reg >> 4) & 1) ^ ((*reg >> 8) & 1)) as u8;
        *reg = (*reg << 1) | u32::from(prbs);
        *b ^= prbs;
    }
}

/// Tabella dell'interleaver a blocchi (norma 7.3.3): uscita[i] = ingresso[tabella[i]].
/// `s` come in Dream: per lunghezze potenza di due vale il doppio della lunghezza.
pub fn interleaver_table(size: usize, t0: usize) -> Vec<usize> {
    if size == 0 {
        return Vec::new();
    }
    // Dream: il bit piu' alto di size, una posizione piu' in alto
    let s = 1usize << (usize::BITS - size.leading_zeros());
    let q = s / 4 - 1;
    let mut tab = vec![0usize; size];
    for i in 1..size {
        let mut v = (t0 * tab[i - 1] + q) % s;
        while v >= size {
            v = (t0 * v + q) % s;
        }
        tab[i] = v;
    }
    tab
}

/// Applica l'interleaver dei bit (due blocchi, parte A e parte B).
pub fn interleave<T: Copy>(data: &mut [T], len_a: usize, t0: usize) {
    for (start, len) in [(0, len_a), (len_a, data.len() - len_a)] {
        if len == 0 {
            continue;
        }
        let tab = interleaver_table(len, t0);
        let block: Vec<T> = tab.iter().map(|&j| data[start + j]).collect();
        data[start..start + len].copy_from_slice(&block);
    }
}

/// Toglie l'interleaver dei bit.
pub fn deinterleave<T: Copy>(data: &mut [T], len_a: usize, t0: usize) {
    for (start, len) in [(0, len_a), (len_a, data.len() - len_a)] {
        if len == 0 {
            continue;
        }
        let tab = interleaver_table(len, t0);
        let mut block: Vec<T> = data[start..start + len].to_vec();
        for (i, &j) in tab.iter().enumerate() {
            block[j] = data[start + i];
        }
        data[start..start + len].copy_from_slice(&block);
    }
}

/// CRC a 8 bit del FAC: x^8 + x^4 + x^3 + x^2 + 1, registro iniziale a uno, risultato
/// complementato, bit dal piu' significativo.
pub fn crc8(bits: &[u8]) -> u8 {
    let mut reg: u8 = 0xff;
    for b in bits {
        let fb = (reg >> 7) ^ (b & 1);
        reg <<= 1;
        if fb != 0 {
            reg ^= 0x1d;
        }
    }
    !reg
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `deinterleaver()` di PA0MBO (RXAMADRM), scritto a parte: s = 2^ceil(log2(x)),
    /// risultato deinterl[PI(i)] = i.
    fn deinterleaver_pa0mbo(xin: usize, t: usize) -> Vec<usize> {
        let s = 2usize.pow((xin as f64).log2().ceil() as u32);
        let q = s / 4 - 1;
        let mut d = vec![0usize; xin];
        let mut pi = 0usize;
        for i in 1..xin {
            pi = (t * pi + q) % s;
            while pi >= xin {
                pi = (t * pi + q) % s;
            }
            d[pi] = i;
        }
        d
    }

    /// `crc8_c` di PA0MBO: sui 48 bit col CRC invertito il resto deve essere zero.
    fn crc8_pa0mbo_resto(bits: &[u8]) -> u32 {
        let mut b: u32 = 0xff;
        for &x in bits {
            let y = ((b >> 7) + u32::from(x)) & 1;
            b = if y == 1 { (b << 1) ^ 0x1d } else { b << 1 };
        }
        b & 0xff
    }

    #[test]
    fn interleaver_fac_inverso_di_quello_di_pa0mbo() {
        let tab = interleaver_table(90, 21);
        let d = deinterleaver_pa0mbo(90, 21);
        for (i, &t) in tab.iter().enumerate() {
            assert_eq!(d[t], i);
        }
    }

    #[test]
    fn interleaver_e_una_permutazione() {
        for size in [90usize, 100, 128, 500, 1000, 1729] {
            for t0 in [13usize, 21] {
                let mut v: Vec<usize> = (0..size).collect();
                interleave(&mut v, 0, t0);
                let mut sorted = v.clone();
                sorted.sort_unstable();
                assert_eq!(sorted, (0..size).collect::<Vec<_>>());
                deinterleave(&mut v, 0, t0);
                assert_eq!(v, (0..size).collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn crc8_uguale_al_controllo_di_pa0mbo() {
        let mut bits: Vec<u8> = (0..40).map(|i| ((i * 7 + 3) % 5 == 0) as u8).collect();
        let crc = crc8(&bits);
        for k in (0..8).rev() {
            bits.push(((crc >> k) & 1) ^ 1); // QSSTV inverte gli 8 bit del CRC prima del conto
        }
        assert_eq!(crc8_pa0mbo_resto(&bits), 0);
        bits[5] ^= 1;
        assert_ne!(crc8_pa0mbo_resto(&bits), 0);
    }

    #[test]
    fn crc8_come_il_registro_di_dream() {
        // CCRC di Dream: registro a uno, maschera bit 2,3,4, retroazione nel bit 0, uscita negata
        fn dream(bits: &[u8]) -> u32 {
            let mask: u32 = (1 << 2) | (1 << 3) | (1 << 4);
            let out_bit: u32 = 1 << 8;
            let mut reg: u32 = !0;
            for &b in bits {
                reg <<= 1;
                if reg & out_bit > 0 {
                    reg |= 1;
                }
                if b > 0 {
                    reg ^= 1;
                }
                if reg & 1 != 0 {
                    reg ^= mask;
                }
            }
            (!reg) & (out_bit - 1)
        }
        for seed in 0..50u32 {
            let bits: Vec<u8> = (0..40)
                .map(|i| (((i * 31 + seed * 17) >> 2) & 1) as u8)
                .collect();
            assert_eq!(u32::from(crc8(&bits)), dream(&bits), "seme {seed}");
        }
    }

    #[test]
    fn fac_occupa_novanta_bit() {
        let p = puncturing_table(0, 48, 0, FAC_CODE_RATE, 90, true).expect("tabella");
        let n: usize = p.iter().map(|x| x.outputs().len()).sum();
        assert_eq!(n, 90);
    }

    #[test]
    fn viterbi_senza_rumore_e_con_errori() {
        let bits: Vec<u8> = (0..300).map(|i| ((i * 13 + 5) % 7 < 3) as u8).collect();
        for rate in [0usize, 2, 4, 6, 9] {
            let p = puncturing_table(0, bits.len(), 0, rate, 2 * 400, false).expect("tabella");
            let enc = conv_encode(&bits, &p);
            let mut soft: Vec<f32> = enc
                .iter()
                .map(|&b| if b == 0 { 1.0 } else { -1.0 })
                .collect();
            assert_eq!(
                viterbi_decode(&soft, &p).expect("decodifica"),
                bits,
                "velocita' {rate}"
            );
            if rate <= 4 {
                // qualche errore sparso si corregge
                for k in (7..soft.len()).step_by(41) {
                    soft[k] = -soft[k];
                }
                assert_eq!(
                    viterbi_decode(&soft, &p).expect("decodifica"),
                    bits,
                    "velocita' {rate}"
                );
            }
        }
    }

    #[test]
    fn dispersione_di_energia_come_il_ricevitore_di_pa0mbo() {
        // msdhardfac.cpp: PRBS_INIT 511, bit = (reg ^ reg >> 4) & 1, reg = (bit << 8) | (reg >> 1)
        let mut reg: u32 = 511;
        let mut theirs = Vec::new();
        for _ in 0..200 {
            let bit = (reg ^ (reg >> 4)) & 1;
            theirs.push(bit as u8);
            reg = (bit << 8) | (reg >> 1);
        }
        let mut ours = vec![0u8; 200];
        energy_dispersal(&mut ours, 0);
        assert_eq!(ours, theirs);
    }

    #[test]
    fn dispersione_di_energia_si_annulla() {
        let mut v: Vec<u8> = vec![0; 64];
        energy_dispersal(&mut v, 0);
        // primi bit della PRBS con registro a uno: 0000 0111 1011 ...
        assert_eq!(&v[..12], &[0, 0, 0, 0, 0, 1, 1, 1, 1, 0, 1, 1]);
        energy_dispersal(&mut v, 0);
        assert!(v.iter().all(|&b| b == 0));
    }
}
