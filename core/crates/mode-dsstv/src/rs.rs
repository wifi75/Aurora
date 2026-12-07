//! Reed-Solomon a livello di file (file `.rs1`..`.rs4` di EasyPal e QSSTV).
//!
//! Il file e' preceduto da 7 byte (eccedenza, numero di blocchi in due byte, estensione del file
//! originale in tre byte, zero), diviso in blocchi RS(255, k) con k = 224, 192, 160, 128 e
//! trasposto (byte `j` del blocco `i` in posizione `j * blocchi + i`): un segmento MOT perso
//! diventa una cancellazione sparsa su molti blocchi. In ricezione i segmenti mancanti sono
//! cancellazioni note.
//!
//! Codice RS su GF(256) con polinomio 1 + x^2 + x^3 + x^4 + x^8, prima radice alpha^1, passo 1:
//! traduzione in Rust di `rs.c` di Phil Karn KA9Q (1996-1999, «may be used under the terms of
//! the GNU public license», senza numero di versione), come incluso in QSSTV. Formato del file e
//! trasposizione da `reedsolomoncoder.cpp` di QSSTV (J. Maes ON4QZ, PA0MBO), distribuito sotto
//! GPL 3.

/// Lunghezza del blocco.
const NN: usize = 255;
/// Elemento nullo in forma di indice.
const A0: usize = NN;
/// Byte d'intestazione in testa al file.
const FILE_HEADER: usize = 7;

/// Tipo di protezione (estensione del file trasmesso).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RsType {
    Rs1,
    Rs2,
    Rs3,
    Rs4,
}

impl RsType {
    /// Simboli di dati per blocco.
    pub fn data_size(self) -> usize {
        match self {
            RsType::Rs1 => 224,
            RsType::Rs2 => 192,
            RsType::Rs3 => 160,
            RsType::Rs4 => 128,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            RsType::Rs1 => "rs1",
            RsType::Rs2 => "rs2",
            RsType::Rs3 => "rs3",
            RsType::Rs4 => "rs4",
        }
    }

    /// Dal nome del file ricevuto (estensione `rs1`..`rs4`).
    pub fn from_name(name: &str) -> Option<Self> {
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        match ext.as_str() {
            "rs1" => Some(RsType::Rs1),
            "rs2" => Some(RsType::Rs2),
            "rs3" => Some(RsType::Rs3),
            "rs4" => Some(RsType::Rs4),
            _ => None,
        }
    }
}

/// Tabelle del campo e polinomio generatore per un dato k.
struct Codec {
    kk: usize,
    alpha_to: [usize; NN + 1],
    index_of: [usize; NN + 1],
    /// Generatore in forma di indice.
    gg: Vec<usize>,
}

impl Codec {
    fn new(kk: usize) -> Self {
        // generate_gf: polinomio primitivo 1 + x^2 + x^3 + x^4 + x^8
        const PP: [u8; 9] = [1, 0, 1, 1, 1, 0, 0, 0, 1];
        const MM: usize = 8;
        let mut alpha_to = [0usize; NN + 1];
        let mut index_of = [0usize; NN + 1];
        let mut mask = 1usize;
        alpha_to[MM] = 0;
        for i in 0..MM {
            alpha_to[i] = mask;
            index_of[alpha_to[i]] = i;
            if PP[i] != 0 {
                alpha_to[MM] ^= mask;
            }
            mask <<= 1;
        }
        index_of[alpha_to[MM]] = MM;
        mask >>= 1;
        for i in MM + 1..NN {
            alpha_to[i] = if alpha_to[i - 1] >= mask {
                alpha_to[MM] ^ ((alpha_to[i - 1] ^ mask) << 1)
            } else {
                alpha_to[i - 1] << 1
            };
            index_of[alpha_to[i]] = i;
        }
        index_of[0] = A0;
        alpha_to[NN] = 0;
        let mut c = Self {
            kk,
            alpha_to,
            index_of,
            gg: Vec::new(),
        };
        c.gen_poly();
        c
    }

    fn modnn(x: usize) -> usize {
        x % NN
    }

    /// gen_poly con B0 = 1, PRIM = 1.
    fn gen_poly(&mut self) {
        let np = NN - self.kk;
        let mut gg = vec![0usize; np + 1];
        gg[0] = 1;
        for i in 0..np {
            gg[i + 1] = 1;
            for j in (1..=i).rev() {
                gg[j] = if gg[j] != 0 {
                    gg[j - 1] ^ self.alpha_to[Self::modnn(self.index_of[gg[j]] + 1 + i)]
                } else {
                    gg[j - 1]
                };
            }
            gg[0] = self.alpha_to[Self::modnn(self.index_of[gg[0]] + 1 + i)];
        }
        self.gg = gg.iter().map(|&g| self.index_of[g]).collect();
    }

    /// encode_rs: parita' di `data` (k byte) in `bb` (255 - k byte).
    fn encode(&self, data: &[u8], bb: &mut [u8]) {
        let np = NN - self.kk;
        bb.iter_mut().for_each(|b| *b = 0);
        for i in (0..self.kk).rev() {
            let feedback = self.index_of[usize::from(data[i] ^ bb[np - 1])];
            if feedback != A0 {
                for j in (1..np).rev() {
                    bb[j] = if self.gg[j] != A0 {
                        bb[j - 1] ^ self.alpha_to[Self::modnn(self.gg[j] + feedback)] as u8
                    } else {
                        bb[j - 1]
                    };
                }
                bb[0] = self.alpha_to[Self::modnn(self.gg[0] + feedback)] as u8;
            } else {
                for j in (1..np).rev() {
                    bb[j] = bb[j - 1];
                }
                bb[0] = 0;
            }
        }
    }

    /// eras_dec_rs: corregge `data` (255 byte) con le cancellazioni `eras`; numero di simboli
    /// corretti o `None` se non si puo'.
    fn decode(&self, data: &mut [u8], eras: &[usize]) -> Option<usize> {
        let np = NN - self.kk;
        let a = &self.alpha_to;
        let ix = &self.index_of;
        let no_eras = eras.len();
        if no_eras > np {
            return None;
        }
        // sindromi
        let mut s = vec![0usize; np + 1];
        for si in s.iter_mut().skip(1) {
            *si = usize::from(data[0]);
        }
        for j in 1..NN {
            if data[j] == 0 {
                continue;
            }
            let tmp = ix[usize::from(data[j])];
            for (i, si) in s.iter_mut().enumerate().skip(1) {
                *si ^= a[Self::modnn(tmp + i * j)];
            }
        }
        let mut syn_error = 0usize;
        for si in s.iter_mut().skip(1) {
            syn_error |= *si;
            *si = ix[*si];
        }
        if syn_error == 0 {
            return Some(0);
        }
        // polinomio delle cancellazioni
        let mut lambda = vec![0usize; np + 1];
        lambda[0] = 1;
        if no_eras > 0 {
            lambda[1] = a[Self::modnn(eras[0])];
            for (i, &e) in eras.iter().enumerate().skip(1) {
                let u = Self::modnn(e);
                for j in (1..=i + 1).rev() {
                    let tmp = ix[lambda[j - 1]];
                    if tmp != A0 {
                        lambda[j] ^= a[Self::modnn(u + tmp)];
                    }
                }
            }
        }
        let mut b: Vec<usize> = lambda.iter().map(|&l| ix[l]).collect();
        let mut t = vec![0usize; np + 1];
        // Berlekamp-Massey
        let mut r = no_eras;
        let mut el = no_eras;
        loop {
            r += 1;
            if r > np {
                break;
            }
            let mut discr_r = 0usize;
            for i in 0..r {
                if lambda[i] != 0 && s[r - i] != A0 {
                    discr_r ^= a[Self::modnn(ix[lambda[i]] + s[r - i])];
                }
            }
            let discr_r = ix[discr_r];
            if discr_r == A0 {
                b.copy_within(0..np, 1);
                b[0] = A0;
            } else {
                t[0] = lambda[0];
                for i in 0..np {
                    t[i + 1] = if b[i] != A0 {
                        lambda[i + 1] ^ a[Self::modnn(discr_r + b[i])]
                    } else {
                        lambda[i + 1]
                    };
                }
                if 2 * el < r + no_eras {
                    el = r + no_eras - el;
                    for i in 0..=np {
                        b[i] = if lambda[i] == 0 {
                            A0
                        } else {
                            Self::modnn(ix[lambda[i]] + NN - discr_r)
                        };
                    }
                } else {
                    b.copy_within(0..np, 1);
                    b[0] = A0;
                }
                lambda.copy_from_slice(&t);
            }
        }
        // forma di indice e grado
        let mut deg_lambda = 0usize;
        for (i, l) in lambda.iter_mut().enumerate() {
            *l = ix[*l];
            if *l != A0 {
                deg_lambda = i;
            }
        }
        // ricerca di Chien
        let mut reg = lambda.clone();
        let mut root = Vec::with_capacity(np);
        let mut loc = Vec::with_capacity(np);
        let mut k = NN - 1;
        for i in 1..=NN {
            let mut q = 1usize;
            for j in (1..=deg_lambda).rev() {
                if reg[j] != A0 {
                    reg[j] = Self::modnn(reg[j] + j);
                    q ^= a[reg[j]];
                }
            }
            if q == 0 {
                root.push(i);
                loc.push(k);
                if root.len() == deg_lambda {
                    break;
                }
            }
            k = Self::modnn(NN + k - 1);
        }
        if root.len() != deg_lambda {
            return None;
        }
        // omega = s * lambda mod x^np
        let mut omega = vec![A0; np + 1];
        let mut deg_omega = 0usize;
        for i in 0..np {
            let mut tmp = 0usize;
            for j in (0..=deg_lambda.min(i)).rev() {
                if s[i + 1 - j] != A0 && lambda[j] != A0 {
                    tmp ^= a[Self::modnn(s[i + 1 - j] + lambda[j])];
                }
            }
            if tmp != 0 {
                deg_omega = i;
            }
            omega[i] = ix[tmp];
        }
        // Forney (con B0 = 1 il termine inv(X)^(B0-1) vale 1)
        for j in (0..root.len()).rev() {
            let mut num1 = 0usize;
            for i in (0..=deg_omega).rev() {
                if omega[i] != A0 {
                    num1 ^= a[Self::modnn(omega[i] + i * root[j])];
                }
            }
            let mut den = 0usize;
            let mut i = deg_lambda.min(np - 1) & !1;
            loop {
                if lambda[i + 1] != A0 {
                    den ^= a[Self::modnn(lambda[i + 1] + i * root[j])];
                }
                if i < 2 {
                    break;
                }
                i -= 2;
            }
            if den == 0 {
                return None;
            }
            if num1 != 0 {
                data[loc[j]] ^= a[Self::modnn(ix[num1] + NN - ix[den])] as u8;
            }
        }
        Some(root.len())
    }
}

/// Trasposizione di QSSTV (`distribute`): `reverse = false` da blocchi a file trasmesso.
fn distribute(src: &[u8], rows: usize, cols: usize, reverse: bool) -> Vec<u8> {
    let rc = rows * cols;
    let mut dst = vec![0u8; rc];
    let rl = if reverse { cols } else { rows };
    let mut ri = 0usize;
    for &v in src.iter().take(rc) {
        dst[ri] = v;
        ri += rl;
        if ri >= rc {
            ri -= rc - 1;
        }
    }
    dst
}

/// Codifica un file: `ext` e' l'estensione del file originale (al massimo 3 caratteri).
/// Il risultato si trasmette col nome `<base>.rsN`.
pub fn encode_file(data: &[u8], ext: &str, ty: RsType) -> Vec<u8> {
    let k = ty.data_size();
    let codec = Codec::new(k);
    let got = data.len();
    let chunks = (got + FILE_HEADER).div_ceil(k);
    let mut payload = Vec::with_capacity(chunks * k);
    payload.push((k - got % k) as u8);
    payload.push((chunks % 256) as u8);
    payload.push((chunks / 256) as u8);
    let e = ext.as_bytes();
    for i in 0..3 {
        payload.push(e.get(i).copied().unwrap_or(0));
    }
    payload.push(0);
    payload.extend_from_slice(data);
    payload.resize(chunks * k, 0);
    let mut blocks = vec![0u8; chunks * NN];
    for (i, chunk) in payload.chunks_exact(k).enumerate() {
        let blk = &mut blocks[i * NN..(i + 1) * NN];
        blk[..k].copy_from_slice(chunk);
        let (d, p) = blk.split_at_mut(k);
        codec.encode(d, p);
    }
    distribute(&blocks, chunks, NN, false)
}

/// File decodificato.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedFile {
    /// Estensione del file originale (per esempio `jp2`).
    pub extension: String,
    pub data: Vec<u8>,
    /// Simboli corretti.
    pub corrected: usize,
}

/// Decodifica un file ricevuto: `rx` e' il corpo con i segmenti mancanti a zero, `missing` gli
/// indici dei segmenti mancanti, `segment_size` la misura dei segmenti pieni.
pub fn decode_file(
    rx: &[u8],
    ty: RsType,
    missing: &[usize],
    segment_size: usize,
) -> Option<DecodedFile> {
    let k = ty.data_size();
    let bep = rx.len().div_ceil(NN);
    if bep == 0 {
        return None;
    }
    let mut tr = rx.to_vec();
    tr.resize(bep * NN, 0);
    // posizione nel blocco di ogni byte del file trasmesso (fuori misura: non cancellato)
    let mut erased = vec![false; bep * NN];
    for &m in missing {
        let start = m * segment_size;
        for t in start..start + segment_size {
            if let Some(e) = erased.get_mut(t) {
                *e = true;
            }
        }
    }
    let mut blocks = distribute(&tr, bep, NN, true);
    let eras_blocks = {
        let flags: Vec<u8> = erased.iter().map(|&e| u8::from(e)).collect();
        distribute(&flags, bep, NN, true)
    };
    let codec = Codec::new(k);
    let mut out = Vec::with_capacity(bep * k);
    let mut corrected = 0usize;
    for i in 0..bep {
        let eras: Vec<usize> = (0..NN).filter(|&j| eras_blocks[i * NN + j] != 0).collect();
        let blk = &mut blocks[i * NN..(i + 1) * NN];
        corrected += codec.decode(blk, &eras)?;
        out.extend_from_slice(&blk[..k]);
    }
    if bep != usize::from(out[1]) + 256 * usize::from(out[2]) {
        return None;
    }
    let surplus = usize::from(out[0]);
    let extension: String = out[3..6]
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| char::from(c))
        .collect();
    // misura vera: l'unica con resto `k - eccedenza` (modulo k) e lo stesso numero di blocchi
    // (QSSTV usa `blocchi * k - eccedenza`, che e' giusto solo se il file sta in un blocco in
    // meno dell'intestazione, e taglia allo spazio disponibile)
    if surplus == 0 || surplus > k {
        return None;
    }
    let rem = (k - surplus) % k;
    let lo = ((bep - 1) * k).saturating_sub(FILE_HEADER - 1);
    let hi = bep * k - FILE_HEADER;
    let size = (lo..=hi).find(|g| g % k == rem)?;
    let data = out[FILE_HEADER..FILE_HEADER + size].to_vec();
    Some(DecodedFile {
        extension,
        data,
        corrected,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(n: usize, seed: u32) -> Vec<u8> {
        let mut x = seed;
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (x >> 16) as u8
            })
            .collect()
    }

    #[test]
    fn blocco_e_una_parola_di_codice() {
        // il blocco [dati, parita'] ha sindromi nulle nella convenzione del decodificatore
        let c = Codec::new(224);
        let mut blk = sample(255, 1);
        let (d, p) = blk.split_at_mut(224);
        c.encode(d, p);
        let orig = blk.clone();
        assert_eq!(c.decode(&mut blk, &[]), Some(0));
        // errori e cancellazioni
        blk[3] ^= 0x55;
        blk[100] ^= 1;
        blk[250] = 0;
        blk[10] = 0;
        let n = c.decode(&mut blk, &[250, 10]);
        assert!(n.is_some());
        assert_eq!(blk, orig);
    }

    #[test]
    fn trent_due_cancellazioni_per_blocco() {
        let c = Codec::new(192);
        let mut blk = sample(255, 2);
        let (d, p) = blk.split_at_mut(192);
        c.encode(d, p);
        let orig = blk.clone();
        let eras: Vec<usize> = (0..63).map(|i| i * 4).collect();
        for &e in &eras {
            blk[e] ^= 0xA7;
        }
        assert!(c.decode(&mut blk, &eras).is_some());
        assert_eq!(blk, orig);
        let mut too_many = orig.clone();
        let eras: Vec<usize> = (0..64).collect();
        assert!(c.decode(&mut too_many, &eras).is_none());
    }

    #[test]
    fn trasposizione_avanti_e_indietro() {
        let x = sample(255 * 7, 3);
        let y = distribute(&x, 7, 255, false);
        assert_eq!(y[3 * 7 + 2], x[2 * 255 + 3]);
        assert_eq!(distribute(&y, 7, 255, true), x);
    }

    #[test]
    fn file_avanti_e_indietro_a_ogni_misura() {
        for ty in [RsType::Rs1, RsType::Rs2, RsType::Rs3, RsType::Rs4] {
            let k = ty.data_size();
            for n in [
                1usize,
                100,
                k - 8,
                k - 7,
                k - 6,
                k - 1,
                k,
                k + 1,
                2 * k - 3,
                3000,
            ] {
                let data = sample(n, n as u32);
                let tx = encode_file(&data, "jp2", ty);
                assert_eq!(tx.len() % 255, 0);
                let d = decode_file(&tx, ty, &[], 100).unwrap();
                assert_eq!(d.extension, "jp2");
                assert_eq!(d.data, data, "{ty:?} misura {n}");
            }
        }
    }

    #[test]
    fn segmenti_persi_recuperati() {
        let data = sample(5000, 9);
        let tx = encode_file(&data, "jp2", RsType::Rs2);
        let seg = 110;
        let nseg = tx.len().div_ceil(seg);
        // si perde un segmento ogni otto (12,5 %, la protezione rs2 regge il 24,7 %)
        let missing: Vec<usize> = (0..nseg).filter(|i| i % 8 == 3).collect();
        let mut rx = tx.clone();
        for &m in &missing {
            for b in rx.iter_mut().skip(m * seg).take(seg) {
                *b = 0;
            }
        }
        let d = decode_file(&rx, RsType::Rs2, &missing, seg).unwrap();
        assert_eq!(d.data, data);
        assert!(d.corrected > 0);
        // troppi segmenti persi: niente file
        let missing: Vec<usize> = (0..nseg).filter(|i| i % 3 != 0).collect();
        assert!(decode_file(&rx, RsType::Rs2, &missing, seg).is_none());
    }
}
