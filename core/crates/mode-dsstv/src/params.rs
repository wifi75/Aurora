//! Parametri del segnale HamDRM: modi di robustezza, occupazione di banda, misure OFDM.
//!
//! Valori ripresi da Dream (`tables/TableDRMGlobal.h`, `tables/TableFAC.h`, autore Volker Fischer,
//! TU Darmstadt, adattati all'uso radioamatoriale da Ties Bos PA0MBO) nella copia di QSSTV
//! (`src/drmtx/common`), GPL 2 o successive. Confrontati con il ricevitore di PA0MBO
//! (`src/drmrx/drmdefs.h`, RXAMADRM), che lavora a 12 kHz con misure divise per quattro.

/// Frequenza di campionamento del trasmettitore (come Dream): 48 kHz.
pub const SAMPLE_RATE_TX: u32 = 48_000;
/// Frequenza di campionamento del ricevitore (come QSSTV): 12 kHz.
pub const SAMPLE_RATE_RX: u32 = 12_000;
/// Fattore fra le due.
pub const DECIMATION: usize = (SAMPLE_RATE_TX / SAMPLE_RATE_RX) as usize;
/// Posizione della portante 0 (DC) nell'audio, in Hz. Dream di QSSTV: `SetCarOffset(350.0)`,
/// applicato dal modulatore OFDM (lo spettro e' spostato da 6000 Hz a 350 Hz).
pub const DC_FREQ_HZ: f64 = 350.0;
/// Trame per supertrama.
pub const FRAMES_PER_SUPERFRAME: usize = 3;
/// Celle FAC per trama (uguale in tutti i modi HamDRM).
pub const FAC_CELLS: usize = 45;
/// Bit FAC per trama, compreso il CRC a 8 bit (HamDRM: 48, il DRM broadcast ne ha 72).
pub const FAC_BITS: usize = 48;
/// Durata di una trama in campioni a 48 kHz (400 ms).
pub const FRAME_SAMPLES_TX: usize = 19_200;

/// Modo di robustezza. HamDRM usa solo A, B ed E (la E di HamDRM non e' la E del DRM+).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RobustnessMode {
    A,
    B,
    E,
}

impl RobustnessMode {
    pub const ALL: [RobustnessMode; 3] = [RobustnessMode::A, RobustnessMode::B, RobustnessMode::E];

    /// Lunghezza della parte utile del simbolo (FFT) a 48 kHz.
    pub fn fft_size_tx(self) -> usize {
        match self {
            RobustnessMode::A => 1152,
            RobustnessMode::B => 1024,
            RobustnessMode::E => 640,
        }
    }

    /// Rapporto intervallo di guardia / parte utile (numeratore, denominatore).
    pub fn guard_ratio(self) -> (usize, usize) {
        match self {
            RobustnessMode::A => (1, 9),
            RobustnessMode::B => (1, 4),
            RobustnessMode::E => (1, 2),
        }
    }

    /// Simboli OFDM per trama.
    pub fn symbols_per_frame(self) -> usize {
        match self {
            RobustnessMode::A | RobustnessMode::B => 15,
            RobustnessMode::E => 20,
        }
    }

    /// Lunghezza dell'intervallo di guardia a 48 kHz (come Dream: la divisione per ultima).
    pub fn guard_size_tx(self) -> usize {
        let (num, den) = self.guard_ratio();
        self.fft_size_tx() * num / den
    }

    /// Lunghezza del simbolo intero (guardia + parte utile) a 48 kHz.
    pub fn symbol_size_tx(self) -> usize {
        self.fft_size_tx() + self.guard_size_tx()
    }

    /// Spaziatura delle portanti in Hz.
    pub fn carrier_spacing_hz(self) -> f64 {
        f64::from(SAMPLE_RATE_TX) / self.fft_size_tx() as f64
    }

    /// Misure a 12 kHz (ricevitore).
    pub fn fft_size_rx(self) -> usize {
        self.fft_size_tx() / DECIMATION
    }
    pub fn guard_size_rx(self) -> usize {
        self.guard_size_tx() / DECIMATION
    }
    pub fn symbol_size_rx(self) -> usize {
        self.symbol_size_tx() / DECIMATION
    }

    /// Simboli per supertrama.
    pub fn symbols_per_superframe(self) -> usize {
        self.symbols_per_frame() * FRAMES_PER_SUPERFRAME
    }

    pub(crate) fn index(self) -> usize {
        match self {
            RobustnessMode::A => 0,
            RobustnessMode::B => 1,
            RobustnessMode::E => 2,
        }
    }
}

/// Occupazione di banda (HamDRM: solo due, un bit nel FAC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpectrumOccupancy {
    /// Banda stretta (~2,3 kHz).
    So0,
    /// Banda larga (~2,5 kHz).
    So1,
}

impl SpectrumOccupancy {
    pub const ALL: [SpectrumOccupancy; 2] = [SpectrumOccupancy::So0, SpectrumOccupancy::So1];

    pub(crate) fn index(self) -> usize {
        match self {
            SpectrumOccupancy::So0 => 0,
            SpectrumOccupancy::So1 => 1,
        }
    }
}

/// Portante minima per [occupazione][modo] (`iTableCarrierKmin`).
const CARRIER_KMIN: [[i32; 3]; 2] = [[2, 1, 1], [2, 1, 1]];
/// Portante massima per [occupazione][modo] (`iTableCarrierKmax`).
const CARRIER_KMAX: [[i32; 3]; 2] = [[54, 45, 29], [58, 51, 31]];

/// Prima portante usata.
pub fn carrier_kmin(mode: RobustnessMode, so: SpectrumOccupancy) -> i32 {
    CARRIER_KMIN[so.index()][mode.index()]
}

/// Ultima portante usata.
pub fn carrier_kmax(mode: RobustnessMode, so: SpectrumOccupancy) -> i32 {
    CARRIER_KMAX[so.index()][mode.index()]
}

/// Frequenza audio di una portante, in Hz.
pub fn carrier_freq_hz(mode: RobustnessMode, k: i32) -> f64 {
    DC_FREQ_HZ + f64::from(k) * mode.carrier_spacing_hz()
}

/// Schema di modulazione del MSC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MscCoding {
    Qam4,
    Qam16,
    Qam64,
}

/// Profondita' dell'interleaver del MSC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Interleaving {
    /// Lungo (2 s, 5 trame).
    Long,
    /// Corto (400 ms, una trama).
    Short,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ogni_trama_dura_400_ms() {
        for mode in RobustnessMode::ALL {
            assert_eq!(
                mode.symbol_size_tx() * mode.symbols_per_frame(),
                FRAME_SAMPLES_TX
            );
            assert_eq!(mode.fft_size_tx() % DECIMATION, 0);
            assert_eq!(mode.guard_size_tx() % DECIMATION, 0);
        }
    }

    #[test]
    fn misure_a_12_khz_come_pa0mbo() {
        // drmdefs.h: Tu_A 288, Tg_A 32, Tu_B 256, Tg_B 64, Tu_C (la E di HamDRM) 160, Ts_C 240.
        assert_eq!(RobustnessMode::A.fft_size_rx(), 288);
        assert_eq!(RobustnessMode::A.guard_size_rx(), 32);
        assert_eq!(RobustnessMode::B.fft_size_rx(), 256);
        assert_eq!(RobustnessMode::B.guard_size_rx(), 64);
        assert_eq!(RobustnessMode::E.fft_size_rx(), 160);
        // Tg_C in drmdefs.h vale 64, ma Ts_C - Tu_C = 80: vale il rapporto 1/2 di Dream.
        assert_eq!(RobustnessMode::E.symbol_size_rx(), 240);
        assert_eq!(RobustnessMode::E.guard_size_rx(), 80);
    }

    #[test]
    fn segnale_dentro_la_banda_ssb() {
        for mode in RobustnessMode::ALL {
            for so in SpectrumOccupancy::ALL {
                let lo = carrier_freq_hz(mode, carrier_kmin(mode, so));
                let hi = carrier_freq_hz(mode, carrier_kmax(mode, so));
                assert!(lo > 350.0 && lo < 450.0, "{mode:?} {so:?} {lo}");
                assert!(hi > 2200.0 && hi < 2800.0, "{mode:?} {so:?} {hi}");
            }
        }
    }
}
