//! Codice di JTTY: CRC a 12 bit, convoluzionale tail-biting rate 1/2 con K = 10 e toni 4-FSK (`lib/jtty/tbcc.f90`, GPL 3, WSJT-X 3.3.0).
//!
//! Una trama porta 34 bit di carico utile; il CRC li porta a 46 bit; il codice li trasforma in 92 bit = 46 simboli da due bit, mappati
//! (Gray) sui toni 0..3. Davanti ai 46 simboli stanno i 13 del sincronismo [`SYNC`].

/// Bit di carico utile di una trama.
pub const PAYLOAD_BITS: usize = 34;
/// Bit di controllo (CRC).
pub const CRC_BITS: usize = 12;
/// Bit informativi = simboli di dati di una trama.
pub const TOTAL_K: usize = PAYLOAD_BITS + CRC_BITS;
/// Simboli di sincronismo.
pub const SYNC_SYMBOLS: usize = 13;
/// Simboli di una trama: 13 di sincronismo e 46 di dati.
pub const FRAME_SYMBOLS: usize = SYNC_SYMBOLS + TOTAL_K;
/// Il sincronismo: 13 toni, lobi laterali dell'autocorrelazione al massimo 2/13.
pub const SYNC: [u8; SYNC_SYMBOLS] = [0, 2, 2, 3, 0, 0, 3, 2, 1, 3, 1, 2, 0];

const MEMORY: u32 = 9;
const STATES: usize = 1 << MEMORY;
const REGISTER_MASK: u32 = (1 << (MEMORY + 1)) - 1;
/// Generatori 1167 e 1545 in ottale.
const G0: u32 = 0o1167;
const G1: u32 = 0o1545;
const CRC_POLY: u32 = 0x80F;
const CRC_TOP: u32 = 0x800;
const CRC_MASK: u32 = 0xFFF;
/// Mappa Gray dei due bit codificati (b0 b1) sul tono.
const GRAY: [u8; 4] = [0, 1, 3, 2];

fn parity(x: u32) -> u32 {
    x.count_ones() & 1
}

fn crc12(bits: &[u8]) -> u32 {
    let mut reg = 0u32;
    for &b in bits {
        reg ^= u32::from(b) << (CRC_BITS - 1);
        reg = if reg & CRC_TOP != 0 { (reg << 1) ^ CRC_POLY } else { reg << 1 };
        reg &= CRC_MASK;
    }
    reg
}

/// I 34 bit di carico utile di una trama (bit 1 della specifica = bit 33 del numero), uno per elemento.
pub fn payload_bits(frame: u64) -> [u8; PAYLOAD_BITS] {
    let mut out = [0u8; PAYLOAD_BITS];
    for (i, o) in out.iter_mut().enumerate() {
        *o = ((frame >> (PAYLOAD_BITS - 1 - i)) & 1) as u8;
    }
    out
}

/// Il contrario di [`payload_bits`].
pub fn payload_frame(bits: &[u8]) -> u64 {
    bits.iter().fold(0u64, |acc, &b| (acc << 1) | u64::from(b & 1))
}

/// I 46 simboli di dati (toni 0..3) di una trama da 34 bit.
pub fn encode(frame: u64) -> [u8; TOTAL_K] {
    let payload = payload_bits(frame);
    let mut info = [0u8; TOTAL_K];
    info[..PAYLOAD_BITS].copy_from_slice(&payload);
    let crc = crc12(&payload);
    for i in 0..CRC_BITS {
        info[PAYLOAD_BITS + i] = ((crc >> (CRC_BITS - 1 - i)) & 1) as u8;
    }
    // Tail-biting: il registro parte con gli ultimi 9 bit del blocco.
    let mut state = 0u32;
    for &b in &info[TOTAL_K - (MEMORY as usize)..] {
        state = ((state << 1) | u32::from(b)) & (STATES as u32 - 1);
    }
    let mut tones = [0u8; TOTAL_K];
    for (t, &bit) in info.iter().enumerate() {
        let reg = ((state << 1) | u32::from(bit)) & REGISTER_MASK;
        let b0 = parity(reg & G0);
        let b1 = parity(reg & G1);
        state = reg & (STATES as u32 - 1);
        tones[t] = GRAY[(2 * b0 + b1) as usize];
    }
    tones
}

/// I 59 simboli di una trama: sincronismo e dati.
pub fn frame_tones(frame: u64) -> [u8; FRAME_SYMBOLS] {
    let mut out = [0u8; FRAME_SYMBOLS];
    out[..SYNC_SYMBOLS].copy_from_slice(&SYNC);
    out[SYNC_SYMBOLS..].copy_from_slice(&encode(frame));
    out
}

/// I simboli di una sequenza di trame, una dopo l'altra.
pub fn tones_of_frames(frames: &[u64]) -> Vec<u8> {
    frames.iter().flat_map(|&f| frame_tones(f)).collect()
}

/// Verifica il CRC di 46 bit informativi.
pub fn crc_ok(info: &[u8; TOTAL_K]) -> bool {
    crc12(info) == 0
}

/// Il tono emesso quando il bit scartato e' `dropped` ed entra nello stato `state` (stessa tabella del decodificatore).
fn incoming_tone(dropped: usize, state: usize) -> usize {
    let reg = (state as u32) | ((dropped as u32) << MEMORY);
    usize::from(GRAY[(2 * parity(reg & G0) + parity(reg & G1)) as usize])
}

/// Candidato della lista: i 46 bit e la metrica.
#[derive(Clone, Copy)]
struct Candidate {
    metric: f32,
    bits: [u8; TOTAL_K],
}

/// Decodifica tail-biting a lista con le energie dei toni (`tbcc_wava_fsk_decode`): `energies[t][tono]` per i 46 simboli di dati.
/// Si fanno `iterations` giri del traliccio con la metrica che passa da un giro all'altro; dei cammini che chiudono il cerchio si tengono
/// i `list` migliori e si prende il primo con CRC a zero (e, se richiesto, il bit 33 a zero). Restituisce i 34 bit del carico utile.
pub fn wava_decode(energies: &[[f32; 4]; TOTAL_K], list: usize, iterations: usize, reserved_zero_bit: bool) -> Option<u64> {
    if iterations < 1 || list < 1 {
        return None;
    }
    // tabella delle transizioni
    let mut tone_of = [[0usize; STATES]; 2];
    for (dropped, row) in tone_of.iter_mut().enumerate() {
        for (s, t) in row.iter_mut().enumerate() {
            *t = incoming_tone(dropped, s);
        }
    }
    let mut prev_m = [0f32; STATES];
    let mut curr_m = [0f32; STATES];
    let mut trace = vec![[0u8; STATES]; TOTAL_K];
    for _ in 0..iterations {
        for t in 0..TOTAL_K {
            for s in 0..STATES {
                let p0 = s >> 1;
                let p1 = p0 | (STATES >> 1);
                let m0 = prev_m[p0] + energies[t][tone_of[0][s]];
                let m1 = prev_m[p1] + energies[t][tone_of[1][s]];
                if m0 > m1 {
                    curr_m[s] = m0;
                    trace[t][s] = 0;
                } else {
                    curr_m[s] = m1;
                    trace[t][s] = 1;
                }
            }
            prev_m = curr_m;
        }
    }
    let mut cands: Vec<Candidate> = Vec::with_capacity(list + 1);
    for (s, &metric) in curr_m.iter().enumerate() {
        let mut cur = s;
        let mut bits = [0u8; TOTAL_K];
        for t in (0..TOTAL_K).rev() {
            bits[t] = (cur & 1) as u8;
            let prev = (cur >> 1) | (usize::from(trace[t][cur]) << (MEMORY - 1));
            cur = prev;
        }
        if cur != s {
            continue;
        }
        if cands.len() == list && metric <= cands[list - 1].metric {
            continue;
        }
        let pos = cands.iter().position(|c| metric > c.metric).unwrap_or(cands.len());
        cands.insert(pos, Candidate { metric, bits });
        cands.truncate(list);
    }
    for c in &cands {
        if reserved_zero_bit && c.bits[32] != 0 {
            continue;
        }
        if crc_ok(&c.bits) {
            return Some(payload_frame(&c.bits[..PAYLOAD_BITS]));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jtty::source::*;

    #[test]
    fn crc_si_chiude() {
        for frame in [0x026F78D41u64, 0x20007B009, 0x11395558D] {
            let payload = payload_bits(frame);
            let mut info = [0u8; TOTAL_K];
            info[..PAYLOAD_BITS].copy_from_slice(&payload);
            let crc = crc12(&payload);
            for i in 0..CRC_BITS {
                info[PAYLOAD_BITS + i] = ((crc >> (CRC_BITS - 1 - i)) & 1) as u8;
            }
            assert!(crc_ok(&info));
            info[5] ^= 1;
            assert!(!crc_ok(&info));
            assert_eq!(payload_frame(&payload), frame);
        }
    }

    #[test]
    fn andata_e_ritorno_senza_rumore() {
        for text in ["CQ K1ABC CQ", "599 123", "HELLO", "1D EMA", "AGN?"] {
            let p = crate::jtty::pack::pack_text(text, crate::jtty::pack::Profile::Unknown, true).unwrap();
            for &frame in &p.frames {
                let tones = encode(frame);
                let mut e = [[0f32; 4]; TOTAL_K];
                for (t, &tone) in tones.iter().enumerate() {
                    e[t][usize::from(tone)] = 1.0;
                }
                let got = wava_decode(&e, 4, 2, true).expect("decodifica");
                assert_eq!(got, frame);
                assert!(unpack_atom(got).is_some());
            }
        }
    }

    #[test]
    fn con_rumore() {
        // Energie: tono giusto con valore 1,5 piu' rumore pseudocasuale su tutti: il codice (distanza libera 12) corregge.
        let frame = 0x20007B009u64;
        let tones = encode(frame);
        let mut seed = 12345u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32
        };
        let mut e = [[0f32; 4]; TOTAL_K];
        for (row, &tone) in e.iter_mut().zip(&tones) {
            for v in row.iter_mut() {
                *v = rnd() * 2.0;
            }
            row[usize::from(tone)] += 1.5;
        }
        assert_eq!(wava_decode(&e, 4, 2, true), Some(frame));
    }
}
