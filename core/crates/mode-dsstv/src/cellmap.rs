//! Mappa delle celle OFDM di una supertrama: dove stanno MSC, FAC, piloti e portante DC.
//!
//! Tradotto da Dream, `ofdmcellmapping/CellMappingTable.cpp` e `tables/TableCarMap.h`,
//! `tables/TableFAC.h` (Volker Fischer, TU Darmstadt; tabelle HamDRM di Ties Bos PA0MBO), nella
//! copia di QSSTV, GPL 2 o successive. Le divisioni intere troncano verso zero come in C++;
//! `modulo` riproduce la funzione `mod()` di Dream (risultato sempre positivo).

use rustfft::num_complex::Complex32;

use crate::params::{
    FAC_CELLS, FRAMES_PER_SUPERFRAME, RobustnessMode, SpectrumOccupancy, carrier_kmax, carrier_kmin,
};

/// Tipo di una cella.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellKind {
    /// Dato del canale principale.
    Msc,
    /// Canale di controllo veloce.
    Fac,
    /// Pilota (tempo, frequenza o guadagno): valore noto in `CellMap::pilot`.
    Pilot { boosted: bool },
    /// Portante non usata (DC; in modo A anche -1 e +1).
    Dc,
}

/// Posizioni FAC {simbolo nella trama, portante}.
pub(crate) const FAC_POS_A: [(usize, i32); FAC_CELLS] = [
    (1, 10),
    (1, 22),
    (1, 30),
    (1, 50),
    (2, 14),
    (2, 26),
    (2, 34),
    (3, 18),
    (3, 30),
    (3, 38),
    (4, 22),
    (4, 34),
    (4, 42),
    (5, 18),
    (5, 26),
    (5, 38),
    (5, 46),
    (6, 22),
    (6, 30),
    (6, 42),
    (6, 50),
    (7, 26),
    (7, 34),
    (7, 46),
    (8, 10),
    (8, 30),
    (8, 38),
    (8, 50),
    (9, 14),
    (9, 34),
    (9, 42),
    (10, 18),
    (10, 38),
    (10, 46),
    (11, 10),
    (11, 22),
    (11, 42),
    (11, 50),
    (12, 14),
    (12, 26),
    (12, 46),
    (13, 18),
    (13, 30),
    (14, 22),
    (14, 34),
];
pub(crate) const FAC_POS_B: [(usize, i32); FAC_CELLS] = [
    (0, 21),
    (1, 11),
    (1, 23),
    (1, 35),
    (2, 13),
    (2, 25),
    (2, 37),
    (3, 15),
    (3, 27),
    (3, 39),
    (4, 5),
    (4, 17),
    (4, 29),
    (4, 41),
    (5, 7),
    (5, 19),
    (5, 31),
    (6, 9),
    (6, 21),
    (6, 33),
    (7, 11),
    (7, 23),
    (7, 35),
    (8, 13),
    (8, 25),
    (8, 37),
    (9, 15),
    (9, 27),
    (9, 39),
    (10, 5),
    (10, 17),
    (10, 29),
    (10, 41),
    (11, 7),
    (11, 19),
    (11, 31),
    (12, 9),
    (12, 21),
    (12, 33),
    (13, 11),
    (13, 23),
    (13, 35),
    (14, 13),
    (14, 25),
    (14, 37),
];
pub(crate) const FAC_POS_E: [(usize, i32); FAC_CELLS] = [
    (1, 7),
    (1, 23),
    (2, 8),
    (2, 16),
    (2, 24),
    (3, 9),
    (3, 17),
    (4, 10),
    (4, 18),
    (5, 11),
    (5, 19),
    (6, 4),
    (6, 12),
    (7, 13),
    (7, 21),
    (8, 6),
    (8, 14),
    (8, 22),
    (9, 7),
    (9, 23),
    (10, 8),
    (10, 16),
    (10, 24),
    (11, 9),
    (11, 13),
    (11, 17),
    (12, 10),
    (12, 18),
    (13, 11),
    (13, 19),
    (14, 4),
    (14, 12),
    (14, 16),
    (15, 13),
    (15, 21),
    (16, 6),
    (16, 14),
    (16, 22),
    (17, 7),
    (17, 23),
    (18, 8),
    (18, 16),
    (18, 24),
    (19, 9),
    (19, 17),
];

/// Piloti di tempo {portante, fase su 1024} (solo nel simbolo 0 di ogni trama).
const TIME_PIL_A: [(i32, i32); 16] = [
    (6, 973),
    (7, 205),
    (11, 717),
    (12, 264),
    (15, 357),
    (16, 357),
    (23, 952),
    (29, 440),
    (30, 856),
    (33, 88),
    (34, 88),
    (38, 68),
    (39, 836),
    (41, 836),
    (45, 836),
    (46, 1008),
];
const TIME_PIL_B: [(i32, i32); 15] = [
    (6, 304),
    (10, 331),
    (11, 108),
    (14, 620),
    (17, 192),
    (18, 704),
    (27, 44),
    (28, 432),
    (30, 588),
    (33, 844),
    (34, 651),
    (38, 651),
    (40, 651),
    (41, 460),
    (44, 944),
];
const TIME_PIL_E: [(i32, i32); 8] = [
    (7, 432),
    (8, 331),
    (13, 108),
    (14, 620),
    (21, 192),
    (22, 704),
    (26, 44),
    (27, 304),
];

/// Piloti di frequenza {portante, fase su 1024} (in tutti i simboli).
const FREQ_PIL_A: [(i32, i32); 3] = [(9, 205), (27, 836), (36, 215)];
const FREQ_PIL_B: [(i32, i32); 3] = [(8, 331), (24, 651), (32, 555)];
const FREQ_PIL_E: [(i32, i32); 3] = [(5, 788), (15, 1014), (20, 332)];

/// Piloti sparsi: costanti {x, y, k0}, matrici W e Z, Q, portanti potenziate per occupazione.
struct ScatParams {
    freq_int: i32,
    time_int: i32,
    k0: i32,
    w: &'static [&'static [i32]],
    z: &'static [&'static [i32]],
    q: i32,
    boosted: [[i32; 4]; 2],
}

const SCAT_A: ScatParams = ScatParams {
    freq_int: 4,
    time_int: 5,
    k0: 2,
    w: &[
        &[228, 341, 455],
        &[455, 569, 683],
        &[683, 796, 910],
        &[910, 0, 114],
        &[114, 228, 341],
    ],
    z: &[
        &[0, 81, 248],
        &[18, 106, 106],
        &[122, 116, 31],
        &[129, 129, 39],
        &[33, 32, 111],
    ],
    q: 36,
    boosted: [[2, 4, 50, 54], [2, 6, 54, 58]],
};
const SCAT_B: ScatParams = ScatParams {
    freq_int: 2,
    time_int: 3,
    k0: 1,
    w: &[
        &[512, 0, 512, 0, 512],
        &[0, 512, 0, 512, 0],
        &[512, 0, 512, 0, 512],
    ],
    z: &[
        &[0, 57, 164, 64, 12],
        &[168, 255, 161, 106, 118],
        &[25, 232, 132, 233, 38],
    ],
    q: 12,
    boosted: [[1, 3, 43, 45], [1, 3, 49, 51]],
};
const SCAT_E: ScatParams = ScatParams {
    freq_int: 1,
    time_int: 4,
    k0: 1,
    w: &[
        &[512, 0, 512, 0, 512],
        &[0, 512, 0, 512, 0],
        &[512, 0, 512, 0, 512],
        &[0, 512, 0, 512, 0],
    ],
    z: &[
        &[0, 57, 164, 64, 12],
        &[168, 255, 161, 106, 118],
        &[25, 232, 132, 233, 38],
        &[168, 255, 161, 106, 118],
    ],
    q: 10,
    // Dream: {1, 29, 0, 0} e {1, 31, 0, 0}; lo 0 e' la DC, che poi viene comunque azzerata.
    boosted: [[1, 29, 0, 0], [1, 31, 0, 0]],
};

/// Tabelle di un modo: FAC, piloti di tempo, piloti di frequenza, piloti sparsi.
type ModeTables = (
    &'static [(usize, i32)],
    &'static [(i32, i32)],
    &'static [(i32, i32)],
    &'static ScatParams,
);

/// `mod()` di Dream: resto sempre non negativo.
fn modulo(x: i32, y: i32) -> i32 {
    x.rem_euclid(y)
}

/// Fase normalizzata a 1024 -> numero complesso di modulo `amp`.
fn polar(amp: f32, phase1024: i32) -> Complex32 {
    let a = 2.0 * std::f64::consts::PI * f64::from(phase1024) / 1024.0;
    Complex32::new(
        (f64::from(amp) * a.cos()) as f32,
        (f64::from(amp) * a.sin()) as f32,
    )
}

/// Mappa completa di una supertrama.
#[derive(Debug, Clone)]
pub struct CellMap {
    pub mode: RobustnessMode,
    pub occupancy: SpectrumOccupancy,
    pub kmin: i32,
    pub kmax: i32,
    /// `kinds[simbolo della supertrama][portante - kmin]`.
    kinds: Vec<Vec<CellKind>>,
    /// Valori dei piloti (zero altrove), stessi indici di `kinds`.
    pilots: Vec<Vec<Complex32>>,
    /// Celle MSC per simbolo, gia' tolte le celle fittizie dell'ultimo simbolo.
    msc_per_symbol: Vec<usize>,
    /// Celle MSC utili per trama (`iNumUsefMSCCellsPerFrame`).
    pub msc_cells_per_frame: usize,
    /// Celle MSC fittizie alla fine della supertrama.
    pub msc_dummy_cells: usize,
    /// Passo dei piloti sparsi in frequenza (portanti) e nel tempo (simboli).
    pub scattered_freq_step: usize,
    pub scattered_time_step: usize,
}

impl CellMap {
    pub fn new(mode: RobustnessMode, occupancy: SpectrumOccupancy) -> Self {
        let kmin = carrier_kmin(mode, occupancy);
        let kmax = carrier_kmax(mode, occupancy);
        let num_car = (kmax - kmin + 1) as usize;
        let sym_per_frame = mode.symbols_per_frame();
        let n_sym = mode.symbols_per_superframe();
        let (fac_tab, time_tab, freq_tab, scat): ModeTables = match mode {
            RobustnessMode::A => (&FAC_POS_A, &TIME_PIL_A, &FREQ_PIL_A, &SCAT_A),
            RobustnessMode::B => (&FAC_POS_B, &TIME_PIL_B, &FREQ_PIL_B, &SCAT_B),
            RobustnessMode::E => (&FAC_POS_E, &TIME_PIL_E, &FREQ_PIL_E, &SCAT_E),
        };
        let boosted = &scat.boosted[occupancy.index()];
        let sqrt2 = std::f32::consts::SQRT_2;

        let mut kinds = vec![vec![CellKind::Msc; num_car]; n_sym];
        let mut pilots = vec![vec![Complex32::new(0.0, 0.0); num_car]; n_sym];
        let mut time_ctr = 0usize;
        let mut freq_ctr = 0usize;
        let mut fac_ctr = 0usize;
        let half_x = (f64::from(scat.freq_int) / 2.0 + 0.5) as i32;

        for sym in 0..n_sym {
            let fs = sym % sym_per_frame;
            let fs_i = fs as i32;
            if fs == 0 {
                fac_ctr = 0;
            }
            // valore iniziale di "p" (troncato verso zero come in Dream)
            let mut scat_ctr =
                (f64::from(kmin - half_x - scat.freq_int * modulo(fs_i, scat.time_int))
                    / f64::from(scat.freq_int * scat.time_int)) as i32;

            for car in kmin..=kmax {
                let ci = (car - kmin) as usize;
                // FAC: posizioni da tabella (Dream legge una voce oltre la fine: qui ci si ferma)
                if fac_ctr < fac_tab.len() {
                    let (fsym, fcar) = fac_tab[fac_ctr];
                    if fsym == fs && fcar == car {
                        fac_ctr += 1;
                        kinds[sym][ci] = CellKind::Fac;
                    }
                }
                // piloti sparsi (prima degli altri piloti, che hanno la precedenza sulla fase)
                if car
                    == half_x
                        + scat.freq_int * modulo(fs_i, scat.time_int)
                        + scat.freq_int * scat.time_int * scat_ctr
                {
                    scat_ctr += 1;
                    let n = modulo(fs_i, scat.time_int) as usize;
                    let m = (f64::from(fs_i) / f64::from(scat.time_int)) as usize;
                    let p = (f64::from(car - scat.k0 - n as i32 * scat.freq_int)
                        / f64::from(scat.freq_int * scat.time_int))
                        as i32;
                    let phase = modulo(
                        4 * scat.z[n][m] + p * scat.w[n][m] + p * p * (1 + fs_i) * scat.q,
                        1024,
                    );
                    let is_boosted = boosted.contains(&car);
                    kinds[sym][ci] = CellKind::Pilot {
                        boosted: is_boosted,
                    };
                    pilots[sym][ci] = polar(if is_boosted { 2.0 } else { sqrt2 }, phase);
                }
                // piloti di tempo: simbolo 0 di ogni trama
                if fs == 0 && time_ctr < time_tab.len() && time_tab[time_ctr].0 == car {
                    let boosted_prev = matches!(kinds[sym][ci], CellKind::Pilot { boosted: true });
                    kinds[sym][ci] = CellKind::Pilot {
                        boosted: boosted_prev,
                    };
                    pilots[sym][ci] = polar(sqrt2, time_tab[time_ctr].1);
                    time_ctr = if time_ctr == time_tab.len() - 1 {
                        0
                    } else {
                        time_ctr + 1
                    };
                }
                // piloti di frequenza: tutti i simboli
                if freq_tab[freq_ctr].0 == car {
                    let boosted_prev = matches!(kinds[sym][ci], CellKind::Pilot { boosted: true });
                    kinds[sym][ci] = CellKind::Pilot {
                        boosted: boosted_prev,
                    };
                    // modo E: i primi due piloti cambiano segno nei simboli dispari
                    let special =
                        mode == RobustnessMode::E && freq_ctr != freq_tab.len() - 1 && fs % 2 == 1;
                    let ph = if special {
                        modulo(freq_tab[freq_ctr].1 + 512, 1024)
                    } else {
                        freq_tab[freq_ctr].1
                    };
                    pilots[sym][ci] = polar(sqrt2, ph);
                    freq_ctr = if freq_ctr == freq_tab.len() - 1 {
                        0
                    } else {
                        freq_ctr + 1
                    };
                }
                // DC (e in modo A le portanti -1 e +1, fuori banda comunque)
                if car == 0 || (mode == RobustnessMode::A && (car == -1 || car == 1)) {
                    kinds[sym][ci] = CellKind::Dc;
                    pilots[sym][ci] = Complex32::new(0.0, 0.0);
                }
            }
        }

        // il valore dei piloti resta solo dove la cella e' davvero un pilota
        for (krow, prow) in kinds.iter().zip(pilots.iter_mut()) {
            for (k, p) in krow.iter().zip(prow.iter_mut()) {
                if !matches!(k, CellKind::Pilot { .. }) {
                    *p = Complex32::new(0.0, 0.0);
                }
            }
        }

        let mut msc_per_symbol: Vec<usize> = kinds
            .iter()
            .map(|row| row.iter().filter(|k| **k == CellKind::Msc).count())
            .collect();
        let total: usize = msc_per_symbol.iter().sum();
        let per_frame = total / FRAMES_PER_SUPERFRAME;
        let dummy = total - per_frame * FRAMES_PER_SUPERFRAME;
        if let Some(last) = msc_per_symbol.last_mut() {
            *last -= dummy;
        }

        CellMap {
            mode,
            occupancy,
            kmin,
            kmax,
            kinds,
            pilots,
            msc_per_symbol,
            msc_cells_per_frame: per_frame,
            msc_dummy_cells: dummy,
            scattered_freq_step: scat.freq_int as usize,
            scattered_time_step: scat.time_int as usize,
        }
    }

    /// Numero di portanti (compresa la DC se cade nella banda).
    pub fn num_carriers(&self) -> usize {
        (self.kmax - self.kmin + 1) as usize
    }

    /// Simboli della supertrama.
    pub fn num_symbols(&self) -> usize {
        self.kinds.len()
    }

    /// Tipo della cella (simbolo della supertrama, indice portante da 0).
    pub fn kind(&self, sym: usize, car_idx: usize) -> CellKind {
        self.kinds[sym % self.kinds.len()][car_idx]
    }

    /// Valore noto del pilota (zero se la cella non e' un pilota).
    pub fn pilot(&self, sym: usize, car_idx: usize) -> Complex32 {
        self.pilots[sym % self.pilots.len()][car_idx]
    }

    /// Celle MSC utili del simbolo (le fittizie dell'ultimo simbolo escluse).
    pub fn msc_cells_in_symbol(&self, sym: usize) -> usize {
        self.msc_per_symbol[sym % self.msc_per_symbol.len()]
    }

    /// Portanti (indice da 0) con un pilota in ogni simbolo: i piloti di frequenza.
    pub fn continual_pilots(&self) -> Vec<usize> {
        (0..self.num_carriers())
            .filter(|&c| {
                (0..self.num_symbols()).all(|s| matches!(self.kind(s, c), CellKind::Pilot { .. }))
            })
            .collect()
    }

    /// Posizioni FAC di una trama (simbolo nella trama, indice portante), in ordine di invio.
    pub fn fac_positions(&self, frame: usize) -> Vec<(usize, usize)> {
        let spf = self.mode.symbols_per_frame();
        let mut out = Vec::with_capacity(FAC_CELLS);
        for s in 0..spf {
            let sym = frame * spf + s;
            for c in 0..self.num_carriers() {
                if self.kind(sym, c) == CellKind::Fac {
                    out.push((s, c));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarantacinque_celle_fac_per_trama_come_nella_tabella() {
        // Le posizioni FAC non devono essere coperte dai piloti: il ricevitore di PA0MBO
        // (mkfacmap.cpp) le legge tutte e 45 dalla stessa tabella.
        for mode in RobustnessMode::ALL {
            let tab: &[(usize, i32)] = match mode {
                RobustnessMode::A => &FAC_POS_A,
                RobustnessMode::B => &FAC_POS_B,
                RobustnessMode::E => &FAC_POS_E,
            };
            for so in SpectrumOccupancy::ALL {
                let map = CellMap::new(mode, so);
                for frame in 0..FRAMES_PER_SUPERFRAME {
                    let pos = map.fac_positions(frame);
                    assert_eq!(pos.len(), FAC_CELLS, "{mode:?} {so:?} trama {frame}");
                    for ((s, c), (ts, tk)) in pos.iter().zip(tab.iter()) {
                        assert_eq!(*s, *ts);
                        assert_eq!(*c as i32 + map.kmin, *tk);
                    }
                }
            }
        }
    }

    #[test]
    fn celle_msc_e_fittizie_coerenti() {
        for mode in RobustnessMode::ALL {
            for so in SpectrumOccupancy::ALL {
                let map = CellMap::new(mode, so);
                let total: usize = (0..map.num_symbols())
                    .map(|s| map.msc_cells_in_symbol(s))
                    .sum();
                assert_eq!(total, map.msc_cells_per_frame * FRAMES_PER_SUPERFRAME);
                assert!(map.msc_dummy_cells < FRAMES_PER_SUPERFRAME);
                assert!(map.msc_cells_per_frame > 200, "{mode:?} {so:?}");
            }
        }
    }

    #[test]
    fn interleaver_msc_mai_su_potenze_di_due() {
        // Dream e PA0MBO calcolano s in modo diverso solo per lunghezze potenza di due: con
        // parte A vuota (HamDRM) l'interleaver del MSC e' lungo 2 * celle per trama.
        for mode in RobustnessMode::ALL {
            for so in SpectrumOccupancy::ALL {
                let n = 2 * CellMap::new(mode, so).msc_cells_per_frame;
                assert!(!n.is_power_of_two(), "{mode:?} {so:?} {n}");
            }
        }
    }

    #[test]
    fn piloti_con_potenza_giusta() {
        for mode in RobustnessMode::ALL {
            for so in SpectrumOccupancy::ALL {
                let map = CellMap::new(mode, so);
                let mut n_pil = 0;
                for s in 0..map.num_symbols() {
                    let mut freq_pil_in_sym = 0;
                    for c in 0..map.num_carriers() {
                        match map.kind(s, c) {
                            CellKind::Pilot { boosted } => {
                                n_pil += 1;
                                freq_pil_in_sym += 1;
                                let p = map.pilot(s, c).norm_sqr();
                                let want = if boosted { 4.0 } else { 2.0 };
                                // un pilota potenziato puo' essere riscritto da un pilota di
                                // frequenza o di tempo (potenza 2), come in Dream
                                assert!((p - want).abs() < 1e-4 || (p - 2.0).abs() < 1e-4);
                            }
                            _ => assert_eq!(map.pilot(s, c), Complex32::new(0.0, 0.0)),
                        }
                    }
                    // almeno i tre piloti di frequenza in ogni simbolo
                    assert!(freq_pil_in_sym >= 3);
                }
                assert!(n_pil > 0);
            }
        }
    }

    #[test]
    fn modo_a_senza_portanti_vicine_alla_dc() {
        let map = CellMap::new(RobustnessMode::A, SpectrumOccupancy::So1);
        assert_eq!(map.kmin, 2);
        // in modo A kmin = 2: le portanti -1, 0, 1 non sono nella banda
        assert!((0..map.num_symbols()).all(|s| map.kind(s, 0) != CellKind::Dc));
    }
}
