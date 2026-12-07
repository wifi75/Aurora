//! Pacchetti dati del canale MSC (modo a pacchetti di DRM, come Dream e QSSTV).
//!
//! Ogni trama logica MSC porta esattamente un pacchetto di `input_bits / 8` byte (i bit che
//! avanzano sono zeri): intestazione di un byte (primo, ultimo, identificativo, PPI, indice di
//! continuita'), dati e CRC-16. Un gruppo di dati MSC (vedi [`crate::mot`]) occupa uno o piu'
//! pacchetti consecutivi; l'ultimo, se corto, e' riempito (PPI = 1, primo byte = byte utili).
//!
//! Derivato da Dream (`CDataEncoder::GeneratePacket`, V. Fischer, TU Darmstadt; adattamento
//! HamDRM di PA0MBO) e dal ricevitore di QSSTV (`sourceDecoder::setupDataBlock`, J. Maes ON4QZ;
//! `crc16_bytewise`, T. Schorr). GPL 2 o successive.

/// Byte di un pacchetto oltre ai dati: intestazione (1) e CRC (2).
pub const PACKET_OVERHEAD: usize = 3;

/// CRC-16 della norma (ITU-T X.25): polinomio 0x1021, registro iniziale tutto a uno, primo
/// bit il piu' significativo, risultato complementato (come `CCRC` di Dream).
pub fn crc16(bytes: &[u8]) -> u16 {
    let mut reg: u16 = 0xFFFF;
    for &b in bytes {
        for j in (0..8).rev() {
            let bit = (b >> j) & 1;
            let top = (reg >> 15) as u8 & 1;
            reg <<= 1;
            if top ^ bit == 1 {
                reg ^= 0x1021;
            }
        }
    }
    !reg
}

/// Vero se gli ultimi due byte di `bytes` sono il CRC-16 dei precedenti.
pub fn crc16_ok(bytes: &[u8]) -> bool {
    let Some(n) = bytes.len().checked_sub(2) else {
        return false;
    };
    crc16(&bytes[..n]) == u16::from_be_bytes([bytes[n], bytes[n + 1]])
}

/// Byte (primo bit il piu' significativo) dai bit; gli ultimi bit spaiati sono scartati.
pub fn bits_to_bytes(bits: &[u8]) -> Vec<u8> {
    bits.as_chunks::<8>()
        .0
        .iter()
        .map(|c| c.iter().fold(0u8, |acc, &b| (acc << 1) | (b & 1)))
        .collect()
}

/// Bit (primo il piu' significativo) dai byte, completati con zeri fino a `nbits`.
pub fn bytes_to_bits(bytes: &[u8], nbits: usize) -> Vec<u8> {
    let mut out: Vec<u8> = bytes
        .iter()
        .flat_map(|&b| (0..8).rev().map(move |j| (b >> j) & 1))
        .take(nbits)
        .collect();
    out.resize(nbits, 0);
    out
}

/// Byte di un pacchetto (intestazione e CRC compresi) per una trama di `input_bits` bit.
pub fn packet_bytes(input_bits: usize) -> usize {
    input_bits / 8
}

/// Costruttore dei pacchetti: spezza ogni gruppo di dati in pacchetti di lunghezza fissa.
#[derive(Debug, Clone)]
pub struct PacketEncoder {
    /// Byte di dati per pacchetto.
    data_len: usize,
    packet_id: u8,
    continuity: u8,
}

impl PacketEncoder {
    /// `total_len`: byte di un pacchetto intero (vedi [`packet_bytes`]).
    pub fn new(total_len: usize, packet_id: u8) -> Option<Self> {
        let data_len = total_len.checked_sub(PACKET_OVERHEAD).filter(|&d| d > 1)?;
        Some(Self {
            data_len,
            packet_id: packet_id & 3,
            continuity: 0,
        })
    }

    /// Byte di dati di un pacchetto.
    pub fn data_len(&self) -> usize {
        self.data_len
    }

    /// Pacchetti (ciascuno di `data_len + 3` byte) che portano il gruppo `unit`.
    pub fn packets(&mut self, unit: &[u8]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        let mut pos = 0usize;
        loop {
            let remain = unit.len() - pos;
            let first = pos == 0;
            let last = remain <= self.data_len;
            let padded = remain < self.data_len;
            let mut p = Vec::with_capacity(self.data_len + PACKET_OVERHEAD);
            p.push(
                (u8::from(first) << 7)
                    | (u8::from(last) << 6)
                    | (self.packet_id << 4)
                    | (u8::from(padded) << 3)
                    | self.continuity,
            );
            self.continuity = (self.continuity + 1) & 7;
            if padded {
                // primo byte: quanti byte utili seguono, poi riempimento con zeri
                p.push((remain & 0xFF) as u8);
                p.extend_from_slice(&unit[pos..]);
                p.resize(self.data_len + 1, 0);
            } else {
                p.extend_from_slice(&unit[pos..pos + self.data_len]);
            }
            let crc = crc16(&p);
            p.extend_from_slice(&crc.to_be_bytes());
            out.push(p);
            if last {
                break;
            }
            pos += self.data_len;
        }
        out
    }
}

/// Ricompone i gruppi di dati dai pacchetti (CRC, continuita', riempimento).
#[derive(Debug, Clone, Default)]
pub struct PacketDecoder {
    holding: Vec<u8>,
    last_ci: Option<u8>,
    /// Pacchetti scartati per CRC sbagliato.
    pub crc_errors: usize,
}

impl PacketDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Pacchetto intero (intestazione, dati, CRC); restituisce un gruppo completo, se c'e'.
    pub fn push(&mut self, packet: &[u8]) -> Option<Vec<u8>> {
        if packet.len() < PACKET_OVERHEAD + 1 || !crc16_ok(packet) {
            self.crc_errors += 1;
            // un pacchetto perso spezza il gruppo in corso
            self.last_ci = None;
            return None;
        }
        let h = packet[0];
        let first = h & 0x80 != 0;
        let last = h & 0x40 != 0;
        let ppi = h & 0x08 != 0;
        let ci = h & 7;
        let body = &packet[1..packet.len() - 2];
        if first {
            self.holding.clear();
        } else {
            match self.last_ci {
                Some(prev) if (prev + 1) & 7 == ci => {}
                _ => {
                    self.last_ci = None;
                    return None;
                }
            }
        }
        self.last_ci = Some(ci);
        if ppi {
            // Dream scrive i byte utili in 8 bit: oltre 255 resta solo il byte basso. Fra le
            // lunghezze possibili (n + 256 k) si sceglie quella che fa tornare il CRC del gruppo.
            let room = body.len() - 1;
            let mut n = usize::from(body[0]);
            let mut cand = n;
            while cand <= room {
                if last && crc16_ok(&[&self.holding[..], &body[1..1 + cand]].concat()) {
                    n = cand;
                    break;
                }
                cand += 256;
            }
            self.holding.extend_from_slice(&body[1..1 + n.min(room)]);
        } else {
            self.holding.extend_from_slice(body);
        }
        if last {
            self.last_ci = None;
            return Some(std::mem::take(&mut self.holding));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc16_valore_di_controllo() {
        // CRC-16/X-25 con registro a uno e complemento finale, primo bit MSB: "123456789"
        assert_eq!(crc16(b"123456789"), 0xD64E);
    }

    /// Controllo alla maniera di PA0MBO: ultimi due byte invertiti, resto nullo.
    fn crc_pa0mbo(input: &[u8]) -> bool {
        let n = input.len();
        let mut b: u32 = 0xFFFF;
        for (i, &byte) in input.iter().enumerate() {
            for j in (0..8).rev() {
                let bit = u32::from((byte >> j) & 1);
                let y = if i < n - 2 {
                    ((b >> 15) + bit) & 1
                } else {
                    (((b >> 15) + bit) ^ 1) & 1
                };
                b = if y == 1 { (b << 1) ^ 0x1021 } else { b << 1 };
            }
        }
        b & 0xFFFF == 0
    }

    #[test]
    fn pacchetti_accettati_dal_controllo_di_pa0mbo() {
        let mut enc = PacketEncoder::new(40, 0).unwrap();
        let unit: Vec<u8> = (0..100u8).collect();
        for p in enc.packets(&unit) {
            assert_eq!(p.len(), 40);
            assert!(crc16_ok(&p));
            assert!(crc_pa0mbo(&p));
        }
    }

    #[test]
    fn gruppi_lunghi_corti_ed_esatti() {
        let mut enc = PacketEncoder::new(20, 1).unwrap();
        let mut dec = PacketDecoder::new();
        for len in [5usize, 16, 17, 33, 34, 50] {
            let unit: Vec<u8> = (0..len).map(|i| (i * 7 + len) as u8).collect();
            let packets = enc.packets(&unit);
            assert_eq!(packets.len(), len.div_ceil(17));
            let mut got = None;
            for p in &packets {
                if let Some(g) = dec.push(p) {
                    got = Some(g);
                }
            }
            assert_eq!(got.as_deref(), Some(&unit[..]), "lunghezza {len}");
        }
    }

    #[test]
    fn riempimento_oltre_255_byte() {
        // pacchetto di 600 byte, gruppo di 300: il byte dei dati utili vale 300 & 0xFF
        let mut enc = PacketEncoder::new(600, 0).unwrap();
        let unit: Vec<u8> = (0..300u32).map(|i| (i * 3) as u8).collect();
        let mut g = unit.clone();
        let crc = crc16(&g);
        g.extend_from_slice(&crc.to_be_bytes());
        let p = enc.packets(&g);
        assert_eq!(p[0][1], (302 & 0xFF) as u8);
        let mut dec = PacketDecoder::new();
        assert_eq!(dec.push(&p[0]), Some(g));
    }

    #[test]
    fn pacchetto_perso_scarta_il_gruppo() {
        let mut enc = PacketEncoder::new(20, 0).unwrap();
        let mut dec = PacketDecoder::new();
        let a: Vec<u8> = (0..50u8).collect();
        let b: Vec<u8> = (100..110u8).collect();
        let mut ps = enc.packets(&a);
        ps[1][5] ^= 1;
        ps.extend(enc.packets(&b));
        let groups: Vec<Vec<u8>> = ps.iter().filter_map(|p| dec.push(p)).collect();
        assert_eq!(groups, vec![b]);
        assert_eq!(dec.crc_errors, 1);
    }

    #[test]
    fn bit_e_byte() {
        let bytes = [0xA5u8, 0x01];
        let bits = bytes_to_bits(&bytes, 19);
        assert_eq!(bits.len(), 19);
        assert_eq!(&bits[..8], &[1, 0, 1, 0, 0, 1, 0, 1]);
        assert_eq!(bits_to_bytes(&bits), bytes.to_vec());
    }
}
