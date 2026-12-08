//! SSTV digitale di Aurora: HamDRM (DRM ridotto su ~2,5 kHz, come EasyPal e QSSTV).
//!
//! Stato: primi blocchi della catena, provati solo con segnali sintetici prodotti qui.
//! - [`params`]: modi A/B/E, occupazione SO_0/SO_1, misure OFDM;
//! - [`cellmap`]: mappa delle celle (piloti, FAC, MSC) di una supertrama;
//! - [`qam`]: mappatura 4/16/64-QAM e demappatura morbida;
//! - [`coding`]: dispersione di energia, CRC-8, codice convoluzionale perforato, Viterbi,
//!   interleaver dei bit;
//! - [`fac`]: canale di controllo (parametri e nominativo);
//! - [`ofdm`]: modulatore a 48 kHz e demodulatore a tempo noto a 12 kHz;
//! - [`msc`]: codifica multilivello del canale principale, decodifica a stadi, interleaver
//!   delle celle;
//! - [`channel`]: stima del canale a due dimensioni ed equalizzazione;
//! - [`sync`]: modo, tempo, deriva del campionamento, frequenza fine e intera, inizio trama;
//! - [`rx`]: trasmettitore di trame MSC e ricevitore completo;
//! - [`packet`], [`mot`]: pacchetti con CRC-16 e trasporto MOT dei file;
//! - [`rs`], [`bsr`]: Reed-Solomon dei file e richiesta di ripetizione dei segmenti persi;
//! - [`image`]: JPEG2000 (openjp2, Rust puro);
//! - [`stream`]: ricevitore a flusso con inseguimento, file e immagine;
//! - [`tuning`]: spettro e piloti di frequenza per l'indicatore di sintonia;
//! - [`tx`]: trasmissione vera (parametri, durata, immagine nel tempo massimo, audio a blocchi
//!   con limitazione della cresta e passa-banda, passate, ripetizione dal BSR).
//!
//! Mancano: collegamento al servizio e all'interfaccia, prove con file veri di QSSTV/EasyPal.
//!
//! Crediti: Dream (Volker Fischer, Alexander Kurpiers e altri, TU Darmstadt), adattato
//! all'uso radioamatoriale da Ties Bos PA0MBO e Cesco HB9TLK; ricevitore RXAMADRM di PA0MBO e
//! QSSTV di Johan Maes ON4QZ. GPL 2 o successive, compatibili con la GPL 3 di Aurora.

pub mod bsr;
pub mod cellmap;
pub mod channel;
pub mod coding;
pub mod fac;
pub mod image;
pub mod mot;
pub mod msc;
pub mod ofdm;
pub mod packet;
pub mod params;
pub mod qam;
pub mod resample;
pub mod rs;
pub mod rx;
pub mod stream;
pub mod sync;
pub mod tuning;
pub mod tx;

use rustfft::num_complex::Complex32;

use cellmap::CellMap;
use fac::FacInfo;
use ofdm::{Demodulator, Modulator, superframe_cells, to_baseband_12k};
use params::{FRAMES_PER_SUPERFRAME, Interleaving, MscCoding, RobustnessMode, SpectrumOccupancy};

/// Impostazioni di una trasmissione.
#[derive(Debug, Clone)]
pub struct TxSettings {
    pub mode: RobustnessMode,
    pub occupancy: SpectrumOccupancy,
    pub interleaving: Interleaving,
    pub msc: MscCoding,
    pub protection: u8,
    pub callsign: String,
}

/// Audio a 48 kHz di `superframes` supertrame con FAC vero e MSC di riempimento
/// (`msc` facoltativo, `3 * msc_cells_per_frame` celle per supertrama). Serve alle prove.
pub fn synth_superframes(
    s: &TxSettings,
    superframes: usize,
    msc: &[Complex32],
) -> Option<Vec<f32>> {
    let map = CellMap::new(s.mode, s.occupancy);
    let mut fac: [Vec<Complex32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for (f, slot) in fac.iter_mut().enumerate() {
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
    let per_sf = 3 * map.msc_cells_per_frame;
    let mut m = Modulator::new(&map);
    let mut audio = Vec::new();
    for k in 0..superframes {
        let chunk = msc.get(k * per_sf..(k + 1) * per_sf).unwrap_or(&[]);
        audio.extend(m.superframe(&superframe_cells(&map, &fac, chunk)));
    }
    Some(audio)
}

/// Decodifica i FAC di un segnale con tempo, modo e occupazione noti: `start` e' il primo
/// campione (48 kHz) della prima supertrama. Restituisce un FAC (o `None`) per ogni trama.
pub fn decode_fac_known_timing(
    audio: &[f32],
    start: usize,
    mode: RobustnessMode,
    occupancy: SpectrumOccupancy,
) -> Vec<Option<FacInfo>> {
    let bb = to_baseband_12k(audio);
    let demod = Demodulator::new(CellMap::new(mode, occupancy));
    let ts = mode.symbol_size_rx();
    let spf = mode.symbols_per_frame();
    let start_rx = start / params::DECIMATION;
    let mut out = Vec::new();
    let mut frame = 0usize;
    loop {
        let first = start_rx + frame * spf * ts;
        if first + spf * ts > bb.len() {
            break;
        }
        let f_in_sf = frame % FRAMES_PER_SUPERFRAME;
        let mut syms = Vec::with_capacity(spf);
        for s in 0..spf {
            match demod.raw_cells(&bb, first + s * ts) {
                Some(raw) => syms.push(demod.equalize(&raw, f_in_sf * spf + s)),
                None => break,
            }
        }
        let (cells, weights) = demod.fac_cells(f_in_sf, &syms);
        out.push(fac::decode_cells(&cells, &weights));
        frame += 1;
    }
    out
}
