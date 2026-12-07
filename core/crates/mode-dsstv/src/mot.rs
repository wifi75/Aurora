//! Trasporto MOT (Multimedia Object Transfer) dei file sopra i gruppi di dati MSC.
//!
//! Trasmissione (come Dream adattato da PA0MBO e da QSSTV): intestazione MOT (dimensione,
//! tipo, TriggerTime, VersionNumber, ContentName per ultimo), corpo diviso in segmenti che
//! riempiono esattamente un pacchetto (`byte del pacchetto - 14`), gruppi di dati con CRC,
//! numero di segmento e identificativo di trasporto ricavato dal nome del file; ordine di invio
//! con «run-in», corpo con l'intestazione ripetuta ogni 50 segmenti e «run-out».
//!
//! Ricezione: i gruppi si raccolgono per identificativo di trasporto anche prima che arrivi
//! l'intestazione; lo stato dice quali segmenti mancano (per il Reed-Solomon e il BSR).
//!
//! Derivato da Dream (`CMOTDABEnc`, V. Fischer, TU Darmstadt) nella copia HamDRM di QSSTV
//! (PA0MBO, J. Maes ON4QZ, `prepareSegmentList`) e dal ricevitore di QSSTV
//! (`sourceDecoder::setupDataPacket`, `addHeaderSegment`). GPL 2 o successive.

use crate::bsr;
use crate::packet::{PACKET_OVERHEAD, PacketEncoder, bytes_to_bits, crc16, crc16_ok};
use crate::rs::{self, RsType};

/// Byte di un gruppo di dati oltre al segmento: intestazione (2), campo segmento (2), accesso
/// utente con identificativo (3), intestazione del segmento (2), CRC (2).
pub const GROUP_OVERHEAD: usize = 11;
/// Byte massimi di un segmento dell'intestazione MOT (Dream: 98).
const HEADER_PARTITION: usize = 98;
/// Lunghezza massima del nome del file (Dream HamDRM: 80).
const MAX_NAME: usize = 80;
/// Segmenti di «run-in» e «run-out» di QSSTV.
pub const RUN_IN: usize = 24;
pub const RUN_OUT: usize = 10;
/// Oggetti ricordati dal ricevitore.
const MAX_OBJECTS: usize = 8;

/// Tipo di gruppo di dati MSC.
const GROUP_MOT_HEADER: u8 = 3;
const GROUP_MOT_BODY: u8 = 4;

/// Identificativo di trasporto di HamDRM, calcolato dal nome del file (`bsr.bin` usa 0..2).
pub fn transport_id(name: &str) -> u16 {
    let b = name.as_bytes();
    let n = b.len().min(MAX_NAME);
    let mut xor = 0u8;
    let mut add = 0u8;
    for (k, &c) in b[..n].iter().enumerate() {
        xor ^= c;
        add = add.wrapping_add(c);
        add ^= k as u8;
    }
    let mut id = 256 * u16::from(add) + u16::from(xor);
    if id <= 2 {
        id += n as u16;
    }
    id
}

/// Tipo e sottotipo MOT dall'estensione (come Dream HamDRM: le immagini e i file RS come JPEG).
pub fn content_type(name: &str) -> (u8, u16) {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "gif" => (2, 0),
        "bmp" => (2, 2),
        "png" => (2, 3),
        _ => (2, 1),
    }
}

/// Intestazione MOT di un file, byte per byte come Dream (ContentName per ultimo: il
/// ricevitore di QSSTV legge il nome fino alla fine).
pub fn header_bytes(name: &str, body_len: usize) -> Vec<u8> {
    let nb = &name.as_bytes()[..name.len().min(MAX_NAME)];
    let size = 7 + 5 + 3 + nb.len() + 2;
    let (ct, cst) = content_type(name);
    let body = (body_len as u64) & 0x0FFF_FFFF;
    // 28 bit corpo, 13 intestazione, 6 tipo, 9 sottotipo = 56 bit
    let core: u64 = (body << 28)
        | ((size as u64 & 0x1FFF) << 15)
        | (u64::from(ct & 0x3F) << 9)
        | u64::from(cst & 0x1FF);
    let mut h: Vec<u8> = core.to_be_bytes()[1..].to_vec();
    // TriggerTime (PLI 2, id 5): «adesso»
    h.extend_from_slice(&[0x80 | 5, 0, 0, 0, 0]);
    // VersionNumber (PLI 1, id 6)
    h.extend_from_slice(&[0x40 | 6, 0]);
    // ContentName (PLI 3, id 12), lunghezza a 7 bit, set di caratteri 0
    h.push(0xC0 | 12);
    h.push((1 + nb.len()) as u8);
    h.push(0);
    h.extend_from_slice(nb);
    h
}

/// Riferimento a un segmento da trasmettere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Segment {
    Header(usize),
    Body(usize),
}

/// Codificatore MOT di un oggetto.
#[derive(Debug, Clone)]
pub struct MotEncoder {
    pub transport_id: u16,
    header: Vec<Vec<u8>>,
    body: Vec<Vec<u8>>,
    ci_header: u8,
    ci_body: u8,
}

/// Divide in segmenti con l'intestazione di segmento (3 bit ripetizioni a zero, 13 bit misura).
fn partition(data: &[u8], size: usize) -> Vec<Vec<u8>> {
    data.chunks(size.max(1))
        .map(|c| {
            let mut s = Vec::with_capacity(c.len() + 2);
            s.extend_from_slice(&((c.len() as u16) & 0x1FFF).to_be_bytes());
            s.extend_from_slice(c);
            s
        })
        .collect()
}

impl MotEncoder {
    /// `packet_len`: byte di un pacchetto intero (dati, intestazione e CRC).
    pub fn new(name: &str, body: &[u8], packet_len: usize) -> Option<Self> {
        if name.is_empty() || body.is_empty() {
            return None;
        }
        let seg = packet_len.checked_sub(PACKET_OVERHEAD + GROUP_OVERHEAD)?;
        if seg == 0 || seg > 0x1FFF {
            return None;
        }
        let header = partition(&header_bytes(name, body.len()), HEADER_PARTITION);
        let body_segs = partition(body, seg);
        if body_segs.len() > 0x7FFF {
            return None;
        }
        Some(Self {
            transport_id: transport_id(name),
            header,
            body: body_segs,
            ci_header: 0,
            ci_body: 0,
        })
    }

    pub fn body_segments(&self) -> usize {
        self.body.len()
    }

    /// Ordine di invio di QSSTV: run-in (intestazione, ultimo segmento, primi segmenti),
    /// corpo intero (o solo i segmenti di `fix`, per una ripetizione chiesta col BSR) con
    /// l'intestazione ogni 50 (30) segmenti, run-out. Il run-in e il run-out si possono
    /// accorciare (le prove usano trasmissioni brevi).
    pub fn segment_list(&self, run_in: usize, run_out: usize, fix: &[usize]) -> Vec<Segment> {
        self.segment_list_passes(run_in, run_out, fix, 1)
    }

    /// Byte di dati di un segmento pieno del corpo (quelli che il ricevitore scrive nel BSR).
    pub fn segment_size(&self) -> usize {
        self.body.first().map_or(0, |s| s.len().saturating_sub(2))
    }

    /// Come [`MotEncoder::segment_list`], col corpo (o i segmenti di `fix`) ripetuto `passes`
    /// volte fra un solo run-in e un solo run-out (almeno una passata).
    pub fn segment_list_passes(
        &self,
        run_in: usize,
        run_out: usize,
        fix: &[usize],
        passes: usize,
    ) -> Vec<Segment> {
        let nb = self.body.len();
        let mut list = Vec::new();
        let header_block = |list: &mut Vec<Segment>| {
            list.extend((0..self.header.len()).map(Segment::Header));
            list.push(Segment::Body(nb - 1));
        };
        let run = |list: &mut Vec<Segment>, len: usize| {
            let mut counter = 0usize;
            while counter < len {
                header_block(list);
                counter += 1;
                for i in 0..nb {
                    if counter >= len {
                        break;
                    }
                    list.push(Segment::Body(i));
                    counter += 1;
                }
            }
        };
        run(&mut list, run_in);
        for _ in 0..passes.max(1) {
            if fix.is_empty() {
                for i in 0..nb {
                    if i % 50 == 0 {
                        header_block(&mut list);
                    }
                    list.push(Segment::Body(i));
                }
            } else {
                // Dream ripete l'intestazione con un contatore che non avanza: qui ogni 30
                for (m, &i) in fix.iter().filter(|&&i| i < nb).enumerate() {
                    if m % 30 == 0 {
                        header_block(&mut list);
                    }
                    list.push(Segment::Body(i));
                }
            }
        }
        run(&mut list, run_out);
        list
    }

    /// Gruppo di dati MSC di un segmento (con CRC).
    pub fn group(&mut self, seg: Segment) -> Option<Vec<u8>> {
        let (is_header, num, last, data) = match seg {
            Segment::Header(i) => (true, i, i + 1 == self.header.len(), self.header.get(i)?),
            Segment::Body(i) => (false, i, i + 1 == self.body.len(), self.body.get(i)?),
        };
        let mut g = Vec::with_capacity(data.len() + GROUP_OVERHEAD);
        // estensione 0, CRC 1, segmento 1, accesso utente 1, tipo
        let ty = if is_header {
            GROUP_MOT_HEADER
        } else {
            GROUP_MOT_BODY
        };
        g.push(0x70 | ty);
        let ci = if is_header {
            let c = self.ci_header;
            self.ci_header = (c + 1) & 15;
            c
        } else {
            let c = self.ci_body;
            self.ci_body = (c + 1) & 15;
            c
        };
        g.push(ci << 4);
        g.extend_from_slice(&((u16::from(last) << 15) | (num as u16 & 0x7FFF)).to_be_bytes());
        // accesso utente: identificativo presente, lunghezza 2
        g.push(0x12);
        g.extend_from_slice(&self.transport_id.to_be_bytes());
        g.extend_from_slice(data);
        let crc = crc16(&g);
        g.extend_from_slice(&crc.to_be_bytes());
        Some(g)
    }
}

/// Bit delle trame MSC (una per pacchetto, ciascuna di `input_bits`) che portano i segmenti
/// `list` dell'oggetto, nell'ordine. `packets` tiene l'indice di continuita' fra un oggetto e
/// l'altro.
pub fn frames_for(
    enc: &mut MotEncoder,
    packets: &mut PacketEncoder,
    list: &[Segment],
    input_bits: usize,
) -> Option<Vec<Vec<u8>>> {
    let mut out = Vec::new();
    for &s in list {
        let g = enc.group(s)?;
        for p in packets.packets(&g) {
            out.push(bytes_to_bits(&p, input_bits));
        }
    }
    Some(out)
}

/// Gruppo di dati MSC decodificato.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataGroup {
    pub group_type: u8,
    pub segment: u16,
    pub last: bool,
    pub transport_id: Option<u16>,
    /// Dati del segmento (senza l'intestazione di segmento).
    pub data: Vec<u8>,
}

/// Legge un gruppo di dati MSC; `None` se e' troncato o il CRC non torna.
pub fn parse_group(g: &[u8]) -> Option<DataGroup> {
    let h = *g.first()?;
    let ext = h & 0x80 != 0;
    let has_crc = h & 0x40 != 0;
    let has_seg = h & 0x20 != 0;
    let has_ua = h & 0x10 != 0;
    let group_type = h & 0x0F;
    let mut b: &[u8] = g;
    if has_crc {
        if !crc16_ok(g) {
            return None;
        }
        b = &g[..g.len() - 2];
    }
    let mut p = 2usize;
    if ext {
        p += 2;
    }
    let (mut segment, mut last) = (0u16, false);
    if has_seg {
        let s = b.get(p..p + 2)?;
        last = s[0] & 0x80 != 0;
        segment = u16::from_be_bytes([s[0] & 0x7F, s[1]]);
        p += 2;
    }
    let mut transport_id = None;
    if has_ua {
        let ua = *b.get(p)?;
        p += 1;
        let len = usize::from(ua & 0x0F);
        if ua & 0x10 != 0 && len >= 2 {
            let t = b.get(p..p + 2)?;
            transport_id = Some(u16::from_be_bytes([t[0], t[1]]));
        }
        p += len;
    }
    let sh = b.get(p..p + 2)?;
    let size = usize::from(u16::from_be_bytes([sh[0] & 0x1F, sh[1]]));
    p += 2;
    let rest = b.get(p..)?;
    let data = rest[..size.min(rest.len())].to_vec();
    Some(DataGroup {
        group_type,
        segment,
        last,
        transport_id,
        data,
    })
}

/// Campi utili dell'intestazione MOT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MotHeader {
    pub body_size: usize,
    pub content_type: u8,
    pub content_subtype: u16,
    pub name: Option<String>,
}

/// Legge l'intestazione MOT secondo la norma (parametri in qualunque ordine).
pub fn parse_header(h: &[u8]) -> Option<MotHeader> {
    let c = h.get(..7)?;
    let body_size = (usize::from(c[0]) << 20)
        | (usize::from(c[1]) << 12)
        | (usize::from(c[2]) << 4)
        | (usize::from(c[3]) >> 4);
    let header_size =
        (usize::from(c[3] & 0x0F) << 9) | (usize::from(c[4]) << 1) | (usize::from(c[5]) >> 7);
    let content_type = (c[5] >> 1) & 0x3F;
    let content_subtype = (u16::from(c[5] & 1) << 8) | u16::from(c[6]);
    let end = header_size.clamp(7, h.len());
    let mut p = 7usize;
    let mut name = None;
    while p < end {
        let b = h[p];
        let pli = b >> 6;
        let id = b & 0x3F;
        p += 1;
        let len = match pli {
            0 => 0,
            1 => 1,
            2 => 4,
            _ => {
                let l = *h.get(p)?;
                if l & 0x80 != 0 {
                    let l2 = *h.get(p + 1)?;
                    p += 2;
                    (usize::from(l & 0x7F) << 8) | usize::from(l2)
                } else {
                    p += 1;
                    usize::from(l)
                }
            }
        };
        let field = h.get(p..p + len)?;
        if id == 12 && len >= 1 {
            name = Some(field[1..].iter().map(|&c| char::from(c)).collect());
        }
        p += len;
    }
    Some(MotHeader {
        body_size,
        content_type,
        content_subtype,
        name,
    })
}

/// Oggetto in ricezione.
#[derive(Debug, Clone)]
pub struct TransportBlock {
    pub transport_id: u16,
    pub header: Option<MotHeader>,
    header_segs: Vec<Option<Vec<u8>>>,
    header_total: Option<usize>,
    segments: Vec<Option<Vec<u8>>>,
    /// Numero totale dei segmenti del corpo, noto quando arriva l'ultimo.
    pub total_segments: Option<usize>,
    /// Misura dei segmenti pieni (tutti tranne l'ultimo).
    pub segment_size: usize,
}

impl TransportBlock {
    fn new(transport_id: u16) -> Self {
        Self {
            transport_id,
            header: None,
            header_segs: Vec::new(),
            header_total: None,
            segments: Vec::new(),
            total_segments: None,
            segment_size: 0,
        }
    }

    /// Nome del file, se l'intestazione e' arrivata.
    pub fn name(&self) -> Option<&str> {
        self.header.as_ref()?.name.as_deref()
    }

    /// Segmenti del corpo ricevuti.
    pub fn received(&self) -> usize {
        self.segments.iter().filter(|s| s.is_some()).count()
    }

    /// Segmenti noti (il totale, se e' arrivato l'ultimo, altrimenti il piu' alto visto + 1).
    pub fn known_segments(&self) -> usize {
        self.total_segments.unwrap_or(self.segments.len())
    }

    /// Indici dei segmenti mancanti fra quelli noti.
    pub fn missing(&self) -> Vec<usize> {
        (0..self.known_segments())
            .filter(|&i| self.segments.get(i).is_none_or(|s| s.is_none()))
            .collect()
    }

    pub fn segment(&self, i: usize) -> Option<&[u8]> {
        self.segments.get(i)?.as_deref()
    }

    /// Corpo intero, se tutti i segmenti ci sono.
    pub fn body(&self) -> Option<Vec<u8>> {
        let total = self.total_segments?;
        let mut out = Vec::new();
        for i in 0..total {
            out.extend_from_slice(self.segment(i)?);
        }
        Some(out)
    }

    /// Corpo con i segmenti mancanti a zero (lunghezza nominale) e la loro lista.
    pub fn body_with_erasures(&self) -> Option<(Vec<u8>, Vec<usize>)> {
        let total = self.total_segments?;
        let mut out = Vec::new();
        let mut missing = Vec::new();
        for i in 0..total {
            match self.segment(i) {
                Some(s) => out.extend_from_slice(s),
                None => {
                    missing.push(i);
                    out.resize(out.len() + self.segment_size, 0);
                }
            }
        }
        Some((out, missing))
    }

    /// Parte iniziale continua del corpo (per un'immagine parziale).
    pub fn prefix(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for s in &self.segments {
            match s {
                Some(d) => out.extend_from_slice(d),
                None => break,
            }
        }
        out
    }

    /// File ricostruito: per i file `.rsN` col Reed-Solomon (anche con segmenti persi), per gli
    /// altri solo se tutti i segmenti ci sono. Il nome e' quello del file originale.
    pub fn file(&self) -> Option<(String, Vec<u8>)> {
        let name = self.name()?;
        match RsType::from_name(name) {
            Some(ty) => {
                let (rx, missing) = self.body_with_erasures()?;
                let d = rs::decode_file(&rx, ty, &missing, self.segment_size)?;
                let base = name.rsplit_once('.').map_or(name, |(b, _)| b);
                Some((format!("{base}.{}", d.extension), d.data))
            }
            None => Some((name.to_string(), self.body()?)),
        }
    }

    /// Testo del BSR per i segmenti mancanti (`None` se non manca niente o il totale non e'
    /// ancora noto).
    pub fn bsr(&self, compact: bool) -> Option<String> {
        self.total_segments?;
        bsr::build(
            self.transport_id,
            self.segment_size,
            &self.missing(),
            compact,
            None,
        )
    }

    fn add_header_segment(&mut self, g: &DataGroup) {
        let i = usize::from(g.segment);
        if self.header_segs.len() <= i {
            self.header_segs.resize(i + 1, None);
        }
        self.header_segs[i] = Some(g.data.clone());
        if g.last {
            self.header_total = Some(i + 1);
        }
        if self.header.is_none()
            && let Some(n) = self.header_total
        {
            let mut all = Vec::new();
            for s in self.header_segs.iter().take(n) {
                match s {
                    Some(d) => all.extend_from_slice(d),
                    None => return,
                }
            }
            self.header = parse_header(&all);
        }
    }

    /// Vero se il segmento era nuovo.
    fn add_body_segment(&mut self, g: &DataGroup) -> bool {
        let i = usize::from(g.segment);
        if g.last {
            self.total_segments = Some(i + 1);
            self.segments.truncate(i + 1);
        } else if self.segment_size == 0 || g.data.len() > self.segment_size {
            self.segment_size = g.data.len();
        }
        if self.total_segments.is_some_and(|t| i >= t) {
            return false;
        }
        if self.segments.len() <= i {
            self.segments.resize(i + 1, None);
        }
        if self.segments[i].is_some() {
            return false;
        }
        self.segments[i] = Some(g.data.clone());
        true
    }
}

/// Raccoglie i gruppi di dati negli oggetti.
#[derive(Debug, Clone, Default)]
pub struct MotDecoder {
    pub objects: Vec<TransportBlock>,
}

impl MotDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn object(&self, transport_id: u16) -> Option<&TransportBlock> {
        self.objects.iter().find(|o| o.transport_id == transport_id)
    }

    fn object_mut(&mut self, transport_id: u16) -> &mut TransportBlock {
        if let Some(i) = self
            .objects
            .iter()
            .position(|o| o.transport_id == transport_id)
        {
            return &mut self.objects[i];
        }
        if self.objects.len() >= MAX_OBJECTS {
            self.objects.remove(0);
        }
        self.objects.push(TransportBlock::new(transport_id));
        let last = self.objects.len() - 1;
        &mut self.objects[last]
    }

    /// Gruppo di dati intero (con CRC): restituisce l'identificativo dell'oggetto toccato.
    pub fn push_group(&mut self, g: &[u8]) -> Option<u16> {
        let dg = parse_group(g)?;
        let tid = dg.transport_id?;
        let obj = self.object_mut(tid);
        match dg.group_type {
            GROUP_MOT_HEADER => obj.add_header_segment(&dg),
            GROUP_MOT_BODY => {
                obj.add_body_segment(&dg);
            }
            _ => return None,
        }
        Some(tid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::{PacketDecoder, bits_to_bytes};

    #[test]
    fn identificativo_di_trasporto() {
        // calcolato a mano: xor e somma con xor dell'indice
        let name = "ab";
        let xor = b'a' ^ b'b';
        let add = b'a'.wrapping_add(b'b') ^ 1;
        assert_eq!(transport_id(name), 256 * u16::from(add) + u16::from(xor));
        assert!(transport_id("x") > 2);
    }

    #[test]
    fn intestazione_avanti_e_indietro() {
        let h = header_bytes("IU3ABC_prova.rs2", 12345);
        assert_eq!(h.len(), 7 + 5 + 3 + 16 + 2);
        let p = parse_header(&h).unwrap();
        assert_eq!(p.body_size, 12345);
        assert_eq!((p.content_type, p.content_subtype), (2, 1));
        assert_eq!(p.name.as_deref(), Some("IU3ABC_prova.rs2"));
        // ContentName per ultimo, come Dream
        assert_eq!(&h[h.len() - 16..], b"IU3ABC_prova.rs2");
    }

    #[test]
    fn segmenti_del_corpo_riempiono_il_pacchetto() {
        let body: Vec<u8> = (0..1000u32).map(|i| (i * 13) as u8).collect();
        let packet_len = 60;
        let mut enc = MotEncoder::new("a.jp2", &body, packet_len).unwrap();
        let mut pk = PacketEncoder::new(packet_len, 0).unwrap();
        let g = enc.group(Segment::Body(0)).unwrap();
        assert_eq!(g.len(), packet_len - PACKET_OVERHEAD);
        assert_eq!(pk.packets(&g).len(), 1);
        assert_eq!(enc.body_segments(), 1000usize.div_ceil(packet_len - 14));
    }

    fn roundtrip(packet_len: usize, list_fix: &[usize], drop: &[usize]) -> MotDecoder {
        let body: Vec<u8> = (0..700u32).map(|i| (i * 31 + 7) as u8).collect();
        let name = "IU3ABC.jp2";
        let mut enc = MotEncoder::new(name, &body, packet_len).unwrap();
        let mut pk = PacketEncoder::new(packet_len, 0).unwrap();
        let list = enc.segment_list(3, 2, list_fix);
        let frames = frames_for(&mut enc, &mut pk, &list, packet_len * 8 + 5).unwrap();
        let mut pd = PacketDecoder::new();
        let mut md = MotDecoder::new();
        for (k, f) in frames.iter().enumerate() {
            if drop.contains(&k) {
                continue;
            }
            if let Some(g) = pd.push(&bits_to_bytes(f)) {
                md.push_group(&g);
            }
        }
        md
    }

    #[test]
    fn oggetto_completo_attraverso_i_pacchetti() {
        for packet_len in [20usize, 40, 120, 400] {
            let md = roundtrip(packet_len, &[], &[]);
            let o = md.object(transport_id("IU3ABC.jp2")).unwrap();
            assert_eq!(o.name(), Some("IU3ABC.jp2"), "pacchetto {packet_len}");
            assert_eq!(o.header.as_ref().unwrap().body_size, 700);
            let body = o.body().unwrap();
            assert_eq!(body.len(), 700);
            assert_eq!(body[699], (699u32 * 31 + 7) as u8);
            assert!(o.missing().is_empty());
        }
    }

    #[test]
    fn segmenti_persi_e_ripetizione() {
        // pacchetto di 40 byte: segmenti di 26 byte, 27 segmenti; run-in 3 = trame 0..
        let packet_len = 40;
        let body_len = 700usize;
        let nseg = body_len.div_ceil(packet_len - 14);
        let tid = transport_id("IU3ABC.jp2");
        // si perde tutto il corpo principale tranne il run-in/run-out: si scartano tutte le
        // trame che portano i segmenti 5 e 9 nel corpo
        let body: Vec<u8> = (0..body_len as u32).map(|i| (i * 31 + 7) as u8).collect();
        let mut enc = MotEncoder::new("IU3ABC.jp2", &body, packet_len).unwrap();
        let list = enc.segment_list(3, 2, &[]);
        let mut pk = PacketEncoder::new(packet_len, 0).unwrap();
        let mut frames = Vec::new();
        let mut owner = Vec::new();
        for &s in &list {
            let g = enc.group(s).unwrap();
            for p in pk.packets(&g) {
                frames.push(p);
                owner.push(s);
            }
        }
        let mut pd = PacketDecoder::new();
        let mut md = MotDecoder::new();
        for (p, s) in frames.iter().zip(&owner) {
            if matches!(s, Segment::Body(5) | Segment::Body(9)) {
                continue;
            }
            if let Some(g) = pd.push(p) {
                md.push_group(&g);
            }
        }
        let o = md.object(tid).unwrap();
        assert_eq!(o.total_segments, Some(nseg));
        assert_eq!(o.missing(), vec![5, 9]);
        assert!(o.body().is_none());
        assert_eq!(o.prefix().len(), 5 * (packet_len - 14));
        // ripetizione dei soli segmenti mancanti con lo stesso identificativo
        let fix = enc.segment_list(0, 0, &[5, 9]);
        assert!(fix.contains(&Segment::Body(5)) && fix.contains(&Segment::Body(9)));
        for &s in &fix {
            let g = enc.group(s).unwrap();
            for p in pk.packets(&g) {
                if let Some(g) = pd.push(&p) {
                    md.push_group(&g);
                }
            }
        }
        let o = md.object(tid).unwrap();
        assert!(o.missing().is_empty());
        assert_eq!(o.body().unwrap(), body);
    }

    #[test]
    fn intestazione_su_piu_pacchetti_con_trama_persa() {
        // pacchetti piccoli: l'intestazione occupa piu' pacchetti; persa una trama del primo
        // invio, arriva alla ripetizione successiva
        let md = roundtrip(20, &[], &[1]);
        let o = md.object(transport_id("IU3ABC.jp2")).unwrap();
        assert_eq!(o.name(), Some("IU3ABC.jp2"));
        assert!(o.body().is_some());
    }

    #[test]
    fn file_rs_con_segmenti_persi_e_bsr() {
        let data: Vec<u8> = (0..3000u32).map(|i| (i * 7 + i / 13) as u8).collect();
        let tx = rs::encode_file(&data, "jp2", RsType::Rs2);
        let name = "IU3ABC.rs2";
        let packet_len = 120;
        let mut enc = MotEncoder::new(name, &tx, packet_len).unwrap();
        let mut pk = PacketEncoder::new(packet_len, 0).unwrap();
        let list = enc.segment_list(0, 0, &[]);
        let n = enc.body_segments();
        let mut pd = PacketDecoder::new();
        let mut md = MotDecoder::new();
        for &s in &list {
            let g = enc.group(s).unwrap();
            if matches!(s, Segment::Body(i) if i % 6 == 2 && i + 1 < n) {
                continue;
            }
            for p in pk.packets(&g) {
                if let Some(g) = pd.push(&p) {
                    md.push_group(&g);
                }
            }
        }
        let o = md.object(transport_id(name)).unwrap();
        assert_eq!(o.missing().len(), (0..n - 1).filter(|i| i % 6 == 2).count());
        let (fname, got) = o.file().unwrap();
        assert_eq!(fname, "IU3ABC.jp2");
        assert_eq!(got, data);
        let req = bsr::parse(&o.bsr(true).unwrap()).unwrap();
        assert_eq!(req.transport_id, transport_id(name));
        assert_eq!(req.segments, o.missing());
    }

    #[test]
    fn ordine_di_qsstv() {
        let body = vec![1u8; 26 * 4];
        let enc = MotEncoder::new("a.jp2", &body, 40).unwrap();
        let l = enc.segment_list(5, 2, &[]);
        use Segment::*;
        assert_eq!(
            &l[..8],
            &[
                Header(0),
                Body(3),
                Body(0),
                Body(1),
                Body(2),
                Body(3),
                Header(0),
                Body(3)
            ]
        );
    }
}
