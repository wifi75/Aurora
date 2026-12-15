//! «SNR come WSJT-X» (opzione [`crate::decode::Options::snr_wsjtx`], spenta di fabbrica): l'SNR dei messaggi FT8 calcolato come
//! WSJT-X 3.3.0-beta6 invece che come JTDX ([`crate::filters::jtdx_snr`]).
//!
//! Porting di `lib/ft8/get_spectrum_baseline.f90`, `lib/ft8/baseline.f90`, `lib/pctile.f90` e `lib/polyfit.f90` (la linea di base dello
//! spettro che `sync8` calcola a ogni passata), della formula di `lib/ft8/ft8b.f90:480-502` e di quella di `lib/ft8/ft8_a7.f90:389-391`,
//! con `xbase` come in `lib/ft8_decode.f90:298` e `:360` (licenza GNU GPL 3, file `COPYING` dei sorgenti di WSJT-X).
//!
//! WSJT-X divide la potenza dei toni del messaggio per il rumore di fondo dello spettro (la linea di base), che non contiene il segnale;
//! JTDX la divide per gli altri 7 bin dello stesso simbolo, che a segnale forte contengono anche la dispersione del segnale: per questo la
//! scala di JTDX si appiattisce sopra -7/-5 dB (issue #207, `docs/analisi-snr-wsjtx.md`).
//!
//! La scala: le costanti 3e6, -27 e -40 di WSJT-X valgono per l'audio di `jt9` (interi a 16 bit), per la discesa a 200 Hz di
//! `ft8_downsample` (fattore `1/sqrt(192000 * 3200)`) e per la FFT dei simboli a 32 punti non normalizzata. Aurora decodifica sull'audio
//! riportato a ±32768 (`decode.rs`, `SCALE`), la sua discesa a 200 Hz usa `0.01/sqrt(61440)`, che e' lo stesso numero, e la FFT dei
//! simboli e' la stessa: il rapporto `xsig/xbase` e' quindi sulla stessa scala di WSJT-X (e comunque non dipende dal volume, perche'
//! numeratore e denominatore crescono entrambi con il quadrato dell'ampiezza).

use crate::sync::{self, Complex};
use crate::NN;

/// Campioni per simbolo a 12 kHz (`NSPS`).
const NSPS: usize = 1920;
/// Lunghezza delle FFT per la linea di base (`NFFT1 = 2 * NSPS`).
const NFFT1: usize = 2 * NSPS;
/// Bin utili (`NH1`).
const NH1: usize = NFFT1 / 2;
/// Passo tra uno spettro e l'altro (`NST = NFFT1/2`).
const NST: usize = NFFT1 / 2;
/// Spettri al piu' (`NF = 93`; con 180000 campioni se ne calcolano 92, il 93esimo esce dall'audio).
const NF: usize = 93;
/// Campioni del periodo (`NMAX = 15 * 12000`).
const NMAX: usize = 15 * 12_000;
/// Larghezza dei bin della linea di base (12000/3840 Hz).
const DF: f64 = 12_000.0 / NFFT1 as f64;

/// L'intero piu' vicino, con le meta' lontano dallo zero (`nint` di Fortran).
fn nint(x: f64) -> i64 {
    x.round() as i64
}

/// La linea di base dello spettro di un periodo, in dB, indicizzata per bin (bin `i` = `i * 3.125` Hz), come `sbase` di `sync8`.
#[derive(Debug, Clone)]
pub struct Baseline {
    sbase: Vec<f32>,
    ia: usize,
    ib: usize,
}

impl Baseline {
    /// `get_spectrum_baseline(dd, nfa, nfb, sbase)`: la somma degli spettri di potenza (finestra di Nuttall da 3840 punti, passo 1920)
    /// e la linea di base tra `f_low_hz` e `f_high_hz`. `dd` e' l'audio del periodo come lo vede la ricerca dei candidati (12 kHz, scala
    /// ±32768). `None` se la banda e' troppo stretta per i 10 tratti della stima.
    pub fn new(dd: &[f32], f_low_hz: f32, f_high_hz: f32) -> Option<Baseline> {
        let mut window = vec![0.0f32; NFFT1];
        let (a0, a1, a2, a3) = (0.363_581_9f32, -0.489_177_5f32, 0.136_599_5f32, -0.010_641_1f32);
        let pi = 4.0 * 1.0f32.atan();
        for (i, w) in window.iter_mut().enumerate() {
            let x = i as f32 / NFFT1 as f32;
            *w = a0 + a1 * (2.0 * pi * x).cos() + a2 * (4.0 * pi * x).cos() + a3 * (6.0 * pi * x).cos();
        }
        let sum: f32 = window.iter().sum();
        if sum == 0.0 {
            return None;
        }
        for w in &mut window {
            *w = *w / sum * NSPS as f32 * 2.0 / 300.0;
        }

        let plan = sync::fft_plan(NFFT1, false);
        let mut scratch = vec![Complex::new(0.0, 0.0); plan.get_inplace_scratch_len()];
        let mut buf = vec![Complex::new(0.0, 0.0); NFFT1];
        let mut savg = vec![0.0f32; NH1 + 1];
        for j in 0..NF {
            let ia = j * NST;
            let ib = ia + NFFT1;
            if ib > NMAX {
                break;
            }
            for (n, b) in buf.iter_mut().enumerate() {
                let x = dd.get(ia + n).copied().unwrap_or(0.0);
                *b = Complex::new(x * window[n], 0.0);
            }
            plan.process_with_scratch(&mut buf, &mut scratch);
            for (i, s) in savg.iter_mut().enumerate().skip(1) {
                *s += buf[i].norm_sqr();
            }
        }

        let mut nfa = f_low_hz.round() as i64;
        let mut nfb = f_high_hz.round() as i64;
        let nwin = nfb - nfa;
        if nfa < 100 {
            nfa = 100;
            if nwin < 100 {
                nfb = nfa + nwin;
            }
        }
        if nfb > 4910 {
            nfb = 4910;
            if nwin < 100 {
                nfa = nfb - nwin;
            }
        }
        baseline(&savg, nfa, nfb)
    }

    /// `xbase = 10**(0.1*(sbase(max(1,nint(f1/3.125)))-40))` alla frequenza `freq_hz` del candidato; `None` fuori dalla banda della stima.
    pub fn xbase(&self, freq_hz: f32) -> Option<f32> {
        let i = nint(f64::from(freq_hz) / DF).max(1);
        let i = usize::try_from(i).ok()?;
        if i < self.ia || i > self.ib {
            return None;
        }
        let x = 10.0f32.powf(0.1 * (self.sbase[i] - 40.0));
        (x.is_finite() && x > 0.0).then_some(x)
    }
}

/// `baseline(s, nfa, nfb, sbase)`: in dB, il polinomio di quarto grado sui punti piu' bassi (10%) di 10 tratti, piu' 0,65 dB.
fn baseline(savg: &[f32], nfa: i64, nfb: i64) -> Option<Baseline> {
    let ia = nint(nfa as f64 / DF).max(1);
    let ib = nint(nfb as f64 / DF);
    if ib < ia || ib as usize >= savg.len() {
        return None;
    }
    let (ia, ib) = (ia as usize, ib as usize);
    let mut s = savg.to_vec();
    for v in &mut s[ia..=ib] {
        // un bin a zero (audio muto) darebbe -inf e un polinomio di NaN
        *v = (10.0 * f64::from(v.max(1e-30)).log10()) as f32;
    }
    const NSEG: usize = 10;
    const NPCT: usize = 10;
    let nlen = (ib - ia + 1) / NSEG;
    if nlen == 0 {
        return None;
    }
    // `i0=(ib-ia+1)/2`: non e' l'indice del centro (che sarebbe `ia + ...`), ma WSJT-X fa cosi' e il polinomio si adatta comunque
    let i0 = (ib - ia).div_ceil(2) as f64;
    let mut x = [0.0f64; 1000];
    let mut y = [0.0f64; 1000];
    let mut k = 0usize;
    for n in 0..NSEG {
        let ja = ia + n * nlen;
        let jb = ja + nlen - 1;
        let base = pctile(&s[ja..=jb], NPCT);
        for (i, &v) in s.iter().enumerate().take(jb + 1).skip(ja) {
            if v <= base {
                // oltre 1000 punti l'ultimo si sovrascrive (`if (k.lt.1000) k=k+1`)
                if k < 1000 {
                    k += 1;
                }
                x[k - 1] = i as f64 - i0;
                y[k - 1] = f64::from(v);
            }
        }
    }
    let a = polyfit(&x[..k], &y[..k]);
    let mut sbase = vec![0.0f32; savg.len()];
    for (i, b) in sbase.iter_mut().enumerate().take(ib + 1).skip(ia) {
        let t = i as f64 - i0;
        *b = (a[0] + t * (a[1] + t * (a[2] + t * (a[3] + t * a[4]))) + 0.65) as f32;
    }
    Some(Baseline { sbase, ia, ib })
}

/// `pctile(x, npts, npct, xpct)`: il valore al `npct` per cento dei dati ordinati.
fn pctile(x: &[f32], npct: usize) -> f32 {
    let mut tmp = x.to_vec();
    tmp.sort_by(f32::total_cmp);
    let npts = tmp.len();
    if npts == 0 {
        return 1.0;
    }
    let j = nint(npts as f64 * 0.01 * npct as f64).clamp(1, npts as i64) as usize;
    tmp[j - 1]
}

/// `polyfit(x, y, y, npts, 5, 0, a, chisqr)`: minimi quadrati non pesati di un polinomio di quarto grado (`a[0] + a[1] t + ...`).
/// WSJT-X risolve le equazioni normali con i determinanti (Cramer); qui con l'eliminazione di Gauss, che da' lo stesso risultato a meno
/// degli arrotondamenti. Sistema singolare: tutti zero, come WSJT-X.
fn polyfit(x: &[f64], y: &[f64]) -> [f64; 5] {
    const NT: usize = 5;
    let mut sumx = [0.0f64; 2 * NT - 1];
    let mut sumy = [0.0f64; NT];
    for (&xi, &yi) in x.iter().zip(y) {
        let mut xt = 1.0;
        for s in &mut sumx {
            *s += xt;
            xt *= xi;
        }
        let mut yt = yi;
        for s in &mut sumy {
            *s += yt;
            yt *= xi;
        }
    }
    let mut m = [[0.0f64; NT + 1]; NT];
    for (j, row) in m.iter_mut().enumerate() {
        for (k, v) in row.iter_mut().take(NT).enumerate() {
            *v = sumx[j + k];
        }
        row[NT] = sumy[j];
    }
    for col in 0..NT {
        let mut piv = col;
        for r in col + 1..NT {
            if m[r][col].abs() > m[piv][col].abs() {
                piv = r;
            }
        }
        if m[piv][col] == 0.0 || !m[piv][col].is_finite() {
            return [0.0; NT];
        }
        m.swap(col, piv);
        for r in 0..NT {
            if r != col {
                let f = m[r][col] / m[col][col];
                if f != 0.0 {
                    for c in col..=NT {
                        m[r][c] -= f * m[col][c];
                    }
                }
            }
        }
    }
    let mut a = [0.0f64; NT];
    for (i, v) in a.iter_mut().enumerate() {
        *v = m[i][NT] / m[i][i];
        if !v.is_finite() {
            return [0.0; NT];
        }
    }
    a
}

/// Potenza dei toni del messaggio (`xsig`) e dei toni «opposti» `mod(tono+4, 7)` (`xnoi`), come `ft8b.f90:480-486`: dagli spettri a
/// 32 punti dei 79 simboli di `cd` (200 Hz, centrato sul segnale) a partire da `ibest`, senza i ritocchi di JTDX (equalizzazione dei
/// toni, bordi dei simboli deboli) che cambiano gli `s8` del resto del decodificatore.
pub fn tone_powers(cd: &[Complex], ibest: i64, tones: &[u8; NN]) -> (f32, f32) {
    let plan = sync::fft_plan(32, false);
    let mut scratch = vec![Complex::new(0.0, 0.0); plan.get_inplace_scratch_len()];
    let (mut xsig, mut xnoi) = (0.0f32, 0.0f32);
    for (k, &tone) in tones.iter().enumerate() {
        let i1 = ibest + (k * 32) as i64;
        let mut c = [Complex::new(0.0, 0.0); 32];
        // `if(i1.ge.0 .and. i1+31.le.NP2-1)`: un simbolo che esce dai 2812 campioni utili resta a zero
        if i1 >= 0 && i1 + 31 <= 2811 {
            for (n, v) in c.iter_mut().enumerate() {
                *v = sync::cd_at(cd, i1 + n as i64);
            }
        }
        plan.process_with_scratch(&mut c, &mut scratch);
        let t = usize::from(tone);
        xsig += c[t].norm_sqr();
        xnoi += c[(t + 4) % 7].norm_sqr();
    }
    (xsig, xnoi)
}

/// L'SNR di WSJT-X (`ft8b.f90:489-502`), in dB, minimo -25: `10 log10(xsig/(xbase*3e6) - 1) - 27`, con l'argomento a 0,001 se non
/// supera 0,1. Con `xbase` `None` (la ridecodifica `nagain` di WSJT-X) l'argomento e' `xsig/xnoi - 1`: i toni opposti invece della
/// linea di base.
pub fn wsjtx_snr(xsig: f32, xnoi: f32, xbase: Option<f32>) -> f32 {
    let arg = match xbase {
        Some(xb) => xsig / xb / 3.0e6 - 1.0,
        None => xsig / xnoi - 1.0,
    };
    let x = if arg > 0.1 { arg } else { 0.001 };
    (10.0 * x.log10() - 27.0).max(-25.0)
}

/// L'SNR di "a7" in WSJT-X (`ft8_a7.f90:389-391`): `max(-25, 10 log10(pbest/xbase/3e6 - 1) - 27)` se l'argomento e' positivo, se no -25.
pub fn wsjtx_snr_a7(pbest: f32, xbase: f32) -> f32 {
    let arg = pbest / xbase / 3.0e6 - 1.0;
    if arg > 0.0 { (10.0 * arg.log10() - 27.0).max(-25.0) } else { -25.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `xsig` che da' `db` dB con linea di base `xbase` (inverso della formula).
    fn xsig_for(db: f32, xbase: f32) -> f32 {
        (10f32.powf((db + 27.0) / 10.0) + 1.0) * xbase * 3.0e6
    }

    #[test]
    fn la_formula_di_wsjtx_da_i_valori_attesi() {
        for xbase in [1.0e-3f32, 1.0, 250.0] {
            for db in [-20.0f32, -10.0, -5.0, 0.0, 10.0, 20.0] {
                let got = wsjtx_snr(xsig_for(db, xbase), 0.0, Some(xbase));
                assert!((got - db).abs() < 0.01, "xbase {xbase} atteso {db} avuto {got}");
                assert_eq!(got.round() as i32, db as i32);
            }
        }
        // a meno di 0,1 sopra la linea di base: 10 log10(0,001) - 27 = -57, cioe' il minimo -25
        assert_eq!(wsjtx_snr(1.05 * 3.0e6, 0.0, Some(1.0)), -25.0);
        assert_eq!(wsjtx_snr(0.0, 0.0, Some(1.0)), -25.0);
        // -26 dB si porta a -25
        assert_eq!(wsjtx_snr(xsig_for(-26.0, 1.0), 0.0, Some(1.0)), -25.0);
        // senza linea di base: i toni opposti (`nagain`), 10 log10(1000 - 1) - 27 = 3 dB
        assert!((wsjtx_snr(1000.0, 1.0, None) - 2.9957).abs() < 1e-3);
    }

    #[test]
    fn la_formula_di_a7_ha_la_sua_soglia() {
        let xbase = 2.0;
        assert!((wsjtx_snr_a7(xsig_for(-10.0, xbase), xbase) + 10.0).abs() < 0.01);
        // argomento positivo ma sotto 0,1: a7 lo usa, ft8b no
        let small = 1.05 * xbase * 3.0e6;
        assert_eq!(wsjtx_snr_a7(small, xbase), -25.0);
        assert_eq!(wsjtx_snr_a7(0.5 * xbase * 3.0e6, xbase), -25.0);
    }

    #[test]
    fn pctile_come_wsjtx() {
        let v: Vec<f32> = (1..=20).rev().map(|i| i as f32).collect();
        // nint(20 * 0,1) = 2: il secondo piu' piccolo
        assert_eq!(pctile(&v, 10), 2.0);
        assert_eq!(pctile(&v[..4], 10), 17.0);
    }

    #[test]
    fn polyfit_ritrova_un_polinomio() {
        let x: Vec<f64> = (-50..50).map(f64::from).collect();
        let y: Vec<f64> = x.iter().map(|t| 3.0 - 0.5 * t + 0.01 * t * t - 1e-5 * t * t * t + 2e-8 * t * t * t * t).collect();
        let a = polyfit(&x, &y);
        for (got, want) in a.iter().zip([3.0, -0.5, 0.01, -1e-5, 2e-8]) {
            assert!((got - want).abs() < 1e-6 * want.abs().max(1.0), "{a:?}");
        }
    }

    #[test]
    fn la_linea_di_base_del_rumore_bianco_e_piatta_e_segue_il_volume() {
        // rumore bianco pseudocasuale (uniforme a media zero): la linea di base e' piatta nella banda
        let mut seed = 12345u64;
        let mut rnd = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 40) as f32 / (1u64 << 24) as f32) - 0.5
        };
        let dd: Vec<f32> = (0..NMAX).map(|_| 1000.0 * rnd()).collect();
        let b = Baseline::new(&dd, 200.0, 3000.0).expect("banda larga");
        let (lo, hi) = (b.xbase(500.0).expect("in banda"), b.xbase(2500.0).expect("in banda"));
        assert!((10.0 * (lo / hi).log10()).abs() < 1.0, "{lo} {hi}");
        // fuori banda: niente
        assert!(b.xbase(100.0).is_none() && b.xbase(3500.0).is_none());
        // ampiezza doppia: +6 dB
        let dd2: Vec<f32> = dd.iter().map(|x| 2.0 * x).collect();
        let b2 = Baseline::new(&dd2, 200.0, 3000.0).expect("banda larga");
        let ratio = 10.0 * (b2.xbase(1500.0).expect("in banda") / b.xbase(1500.0).expect("in banda")).log10();
        assert!((ratio - 6.02).abs() < 0.05, "{ratio}");
        // banda troppo stretta (ridecodifica a +-25 Hz): 16 bin, nlen 1, ancora valida; audio muto: niente NaN
        let mute = vec![0.0f32; NMAX];
        let m = Baseline::new(&mute, 200.0, 3000.0).expect("banda larga");
        assert!(m.xbase(1000.0).is_some_and(f32::is_finite));
    }
}
