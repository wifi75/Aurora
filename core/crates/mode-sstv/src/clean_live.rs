//! La vista «Pulita» in diretta: l'immagine in arrivo si pulisce dal rumore riga per riga, mentre arriva, invece di rifiltrarla tutta a
//! intervalli.
//!
//! Si puliscono solo le righe nuove piu' le ultime [`denoise::context_rows`] righe (che cambiano ancora, perche' il filtro guarda anche
//! sotto): quelle piu' in alto sono definitive e non si ricalcolano. Le misure di tutta l'immagine (rumore delle zone lisce, riga tipica) si
//! prendono dalla parte gia' ricevuta e si aggiornano ogni tanto. A fine ricezione (e dopo una correzione di sintonia o un cambio di
//! regolazioni) si rifa' tutta l'immagine in una passata, divisa fra piu' thread: il risultato finale e' identico a [`denoise::denoise`].
//!
//! Il lavoro sta in un thread suo, mai in quello della ricezione, e solo se almeno una pagina ha «Pulita» accesa.

use std::{
    collections::HashMap,
    sync::{Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use aurora_core::SstvEvent;
use base64::Engine as _;

use crate::{
    RgbImage,
    denoise::{self, Stats},
};

/// La pulizia in corso dell'immagine in arrivo, per un ordine e una levigatezza.
pub struct LiveClean {
    order: u32,
    smooth: f32,
    width: u32,
    height: u32,
    out: Vec<u8>,
    /// Le righe `[0, frozen)` sono definitive (con le misure in uso): non si ricalcolano.
    frozen: usize,
    stats: Option<Stats>,
    /// Quante righe c'erano quando si sono prese le misure.
    stats_rows: usize,
}

impl LiveClean {
    pub fn new(order: u32, smooth: f32) -> LiveClean {
        LiveClean { order, smooth, width: 0, height: 0, out: Vec::new(), frozen: 0, stats: None, stats_rows: 0 }
    }

    pub fn params(&self) -> (u32, f32) {
        (self.order, self.smooth)
    }

    /// L'immagine pulita finora (RGB, 3 byte per punto; le righe non ancora arrivate sono nere).
    pub fn image(&self) -> RgbImage {
        RgbImage { width: self.width, height: self.height, data: self.out.clone() }
    }

    /// Si riparte da capo (immagine nuova).
    pub fn reset(&mut self) {
        self.out.fill(0);
        self.frozen = 0;
        self.stats = None;
        self.stats_rows = 0;
    }

    fn fit(&mut self, img: &RgbImage) {
        if img.width != self.width || img.height != self.height {
            self.width = img.width;
            self.height = img.height;
            self.out = vec![0; (img.width * img.height * 3) as usize];
            self.reset();
        }
    }

    /// L'immagine in arrivo con `rows` righe ricevute; `dirty_from`: la prima riga cambiata dalla volta prima (quelle sopra sono uguali).
    /// Restituisce le righe pulite cambiate (prima riga, quante), da mandare all'interfaccia; `None` se nessuna e' cambiata.
    pub fn update(&mut self, img: &RgbImage, rows: usize, dirty_from: usize, threads: usize) -> Option<(usize, usize)> {
        self.fit(img);
        let rows = rows.min(img.height as usize);
        if rows == 0 || img.data.len() < (img.width * img.height * 3) as usize {
            return None;
        }
        let c = denoise::context_rows(self.order);
        if dirty_from < self.frozen {
            // una riga gia' pulita e' stata ridisegnata: si rifanno anche le righe sopra che la guardavano
            self.frozen = dirty_from.saturating_sub(c);
        }
        if rows < self.stats_rows {
            self.stats = None;
        }
        // le misure si rifanno quando la parte ricevuta e' cresciuta di un quarto (almeno 16 righe): costano poco, ma non a ogni riga
        let stats = match self.stats {
            Some(s) if rows < self.stats_rows + (self.stats_rows / 4).max(16) => s,
            _ => {
                let w = img.width as usize;
                let prefix = RgbImage { width: img.width, height: rows as u32, data: img.data[..rows * w * 3].to_vec() };
                let s = Stats::of(&prefix);
                self.stats = Some(s);
                self.stats_rows = rows;
                s
            }
        };
        let first = self.frozen.min(rows);
        if first >= rows {
            return None;
        }
        let data = denoise::rows_parallel(img, rows, first, rows, self.order, self.smooth, &stats, threads);
        let w3 = img.width as usize * 3;
        let old = &mut self.out[first * w3..first * w3 + data.len()];
        // all'interfaccia vanno solo le righe che sono cambiate davvero (di solito le nuove e poche sopra), non tutto il tratto ricalcolato
        let changed: Vec<usize> = data.chunks(w3).zip(old.chunks(w3)).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
        old.copy_from_slice(&data);
        // le righe piu' su del contesto non cambiano piu', qualunque cosa arrivi sotto
        self.frozen = self.frozen.max(rows.saturating_sub(c));
        match (changed.first(), changed.last()) {
            (Some(&a), Some(&b)) => Some((first + a, b + 1 - a)),
            _ => None,
        }
    }

    /// Tutta la parte ricevuta da capo, con le misure prese da capo (fine ricezione, sintonia, regolazioni nuove): con l'immagine finita
    /// il risultato e' identico a [`denoise::denoise`].
    pub fn full(&mut self, img: &RgbImage, rows: usize, threads: usize) -> Option<(usize, usize)> {
        self.fit(img);
        self.reset();
        self.update(img, rows, 0, threads)
    }
}

/// Quanti thread per le passate intere: la meta' dei processori, al massimo 4 (la ricezione e gli altri modi hanno sempre la precedenza).
pub fn clean_threads() -> usize {
    if cfg!(test) {
        return 2;
    }
    std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 4)
}

/// Dopo quanto una pagina che non batte piu' smette di contare (la pagina batte ogni 5 s).
const SUB_TTL: Duration = Duration::from_secs(15);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct Job {
    img: RgbImage,
    rows: usize,
    mode: Option<String>,
    dirty_from: usize,
    full: bool,
    reset: bool,
}

#[derive(Default)]
struct HubState {
    /// Le pagine con «Pulita» accesa: ordine, levigatezza, ultimo battito.
    subs: HashMap<String, (u32, f32, Instant)>,
    job: Option<Job>,
    /// Un'immagine nuova e' cominciata: la prossima consegna riparte da capo.
    reset: bool,
}

impl HubState {
    /// Le regolazioni da usare: quelle della pagina che ha battuto per ultima. `None`: nessuna pagina ha «Pulita» accesa.
    fn params(&mut self) -> Option<(u32, f32)> {
        self.subs.retain(|_, (_, _, at)| at.elapsed() < SUB_TTL);
        self.subs.values().max_by_key(|(_, _, at)| *at).map(|&(o, s, _)| (o, s))
    }
}

/// Il punto d'incontro fra la ricezione (che consegna le righe) e il thread della pulizia.
#[derive(Default)]
pub struct CleanHub {
    state: Mutex<HubState>,
    cv: Condvar,
}

impl CleanHub {
    /// Battito della pagina `id` con «Pulita» accesa. Vero se serve una passata intera (pagina nuova o regolazioni cambiate).
    pub fn subscribe(&self, id: &str, order: u32, smooth: f32) -> bool {
        let order = order.clamp(1, 6);
        let smooth = smooth.clamp(0.05, 2.0);
        let mut st = lock(&self.state);
        let before = st.params();
        let known = st.subs.get(id).is_some_and(|&(o, s, _)| o == order && s == smooth);
        st.subs.insert(id.to_string(), (order, smooth, Instant::now()));
        !known || before != st.params()
    }

    /// La pagina `id` ha spento «Pulita» (o e' stata chiusa).
    pub fn unsubscribe(&self, id: &str) {
        let mut st = lock(&self.state);
        st.subs.remove(id);
        if st.params().is_none() {
            st.job = None;
        }
    }

    /// Almeno una pagina ha «Pulita» accesa: solo allora la ricezione consegna le righe.
    pub fn active(&self) -> bool {
        lock(&self.state).params().is_some()
    }

    /// Un'immagine nuova comincia: la pulizia riparte da capo alla prima riga.
    pub fn reset(&self) {
        let mut st = lock(&self.state);
        st.job = None;
        st.reset = true;
    }

    /// Consegna l'immagine in arrivo (`rows` righe ricevute, cambiate da `dirty_from`); `full`: da rifare tutta (immagine finita,
    /// sintonia, pagina nuova). Se il thread e' ancora occupato si tiene solo l'ultima, con le richieste unite.
    pub fn push(&self, img: RgbImage, rows: usize, mode: Option<String>, dirty_from: usize, full: bool) {
        let mut st = lock(&self.state);
        if st.params().is_none() {
            st.job = None;
            return;
        }
        let pending_reset = std::mem::take(&mut st.reset);
        let (dirty_from, full, reset) = match st.job.take() {
            Some(old) => (old.dirty_from.min(dirty_from), old.full || full, old.reset || pending_reset),
            None => (dirty_from, full, pending_reset),
        };
        st.job = Some(Job { img, rows, mode, dirty_from, full, reset });
        self.cv.notify_one();
    }

    /// Aspetta il prossimo lavoro (solo con almeno una pagina con «Pulita» accesa).
    fn take(&self) -> Option<(Job, (u32, f32))> {
        let mut st = lock(&self.state);
        loop {
            if let Some(p) = st.params()
                && let Some(job) = st.job.take()
            {
                return Some((job, p));
            }
            let (next, _) = self.cv.wait_timeout(st, Duration::from_secs(1)).unwrap_or_else(|e| e.into_inner());
            st = next;
        }
    }
}

/// L'evento con le righe pulite: come `rx_rows`, con l'ordine e la levigatezza usati (una pagina con regolazioni diverse lo ignora).
fn clean_event(live: &LiveClean, mode: Option<String>, first: usize, count: usize) -> SstvEvent {
    let w3 = live.width as usize * 3;
    let from = (first * w3).min(live.out.len());
    let to = ((first + count) * w3).min(live.out.len());
    let (order, smooth) = live.params();
    SstvEvent {
        kind: "rx_clean_rows".into(),
        mode,
        width: Some(live.width),
        height: Some(live.height),
        first_row: Some(first as u32),
        rows: Some(count as u32),
        rgb: Some(base64::engine::general_purpose::STANDARD.encode(&live.out[from..to])),
        clean_order: Some(order),
        clean_smooth: Some(smooth),
        ..SstvEvent::default()
    }
}

/// Il thread della pulizia: aspetta le righe, le pulisce, manda `rx_clean_rows`. Non torna mai.
pub fn run(hub: &CleanHub, emit: &dyn Fn(SstvEvent)) {
    denoise::lower_priority();
    let mut live: Option<LiveClean> = None;
    loop {
        let Some((job, (order, smooth))) = hub.take() else { continue };
        let mut full = job.full;
        let lc = match &mut live {
            Some(l) if l.params() == (order, smooth) => l,
            slot => {
                full = true;
                slot.insert(LiveClean::new(order, smooth))
            }
        };
        if job.reset {
            lc.reset();
        }
        let started = Instant::now();
        let done = if full { lc.full(&job.img, job.rows, clean_threads()) } else { lc.update(&job.img, job.rows, job.dirty_from, clean_threads()) };
        if let Some((first, count)) = done {
            tracing::trace!("SSTV: pulite le righe {first}..{} in {:?}", first + count, started.elapsed());
            emit(clean_event(lc, job.mode, first, count));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 33) as f32) / (1u64 << 31) as f32
        }
    }

    /// Una foto finta con trama, scritte colorate, rumore, puntini e due righe rovinate.
    fn photo(w: u32, h: u32) -> RgbImage {
        let mut rng = Lcg(3);
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let (xf, yf) = (x as f32, y as f32);
                let t = 110.0 + 35.0 * (xf * 0.7 + yf * 0.4).sin() * (xf * 0.3 - yf * 0.8).cos();
                let mut p = [t, t * 0.9, t * 0.75];
                if (x % 16 == 3 || x % 16 == 4) && (y / 24) % 2 == 0 {
                    p = [255.0, 220.0, 0.0];
                }
                for v in &mut p {
                    *v += 8.0 * ((0..12).map(|_| rng.next()).sum::<f32>() - 6.0);
                    if rng.next() < 0.01 {
                        *v = 255.0;
                    }
                }
                data.extend(p.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
            }
        }
        let w3 = w as usize * 3;
        for y in [37usize, 90] {
            data[y * w3..(y + 1) * w3].iter_mut().for_each(|v| *v = (rng.next() * 255.0) as u8);
        }
        RgbImage { width: w, height: h, data }
    }

    #[test]
    fn a_fine_ricezione_uguale_alla_passata_unica() {
        let full = photo(160, 128);
        let expected = denoise::denoise(&full, denoise::DEFAULT_ORDER, denoise::DEFAULT_SMOOTH);
        // la ricezione: righe a gruppi di 3, il resto nero
        let mut rx = RgbImage { width: full.width, height: full.height, data: vec![0; full.data.len()] };
        let mut live = LiveClean::new(denoise::DEFAULT_ORDER, denoise::DEFAULT_SMOOTH);
        let w3 = full.width as usize * 3;
        let mut rows = 0;
        while rows < 128 {
            let first = rows;
            rows = (rows + 3).min(128);
            rx.data[first * w3..rows * w3].copy_from_slice(&full.data[first * w3..rows * w3]);
            if let Some((a, n)) = live.update(&rx, rows, first, 1) {
                assert!(a + n <= rows, "niente oltre l'ultima riga arrivata");
                assert!(a + denoise::context_rows(denoise::DEFAULT_ORDER) + 3 >= rows, "si rifanno solo le ultime righe");
            }
            // la pulita copre sempre tutte le righe arrivate: quelle nuove non sono piu' nere
            assert!(live.out[(rows - 1) * w3..rows * w3].iter().any(|&v| v != 0), "riga {} non pulita", rows - 1);
        }
        assert_eq!(live.full(&rx, 128, 2), Some((0, 128)));
        assert_eq!(live.image(), expected, "la pulita finale deve essere quella della passata unica");
    }

    #[test]
    fn le_righe_definitive_non_si_allontanano_troppo_dalla_passata_unica() {
        let full = photo(160, 128);
        let expected = denoise::denoise(&full, denoise::DEFAULT_ORDER, denoise::DEFAULT_SMOOTH);
        let mut rx = RgbImage { width: full.width, height: full.height, data: vec![0; full.data.len()] };
        let mut live = LiveClean::new(denoise::DEFAULT_ORDER, denoise::DEFAULT_SMOOTH);
        let w3 = full.width as usize * 3;
        for rows in 1..=128usize {
            rx.data[(rows - 1) * w3..rows * w3].copy_from_slice(&full.data[(rows - 1) * w3..rows * w3]);
            live.update(&rx, rows, rows - 1, 1);
        }
        // in diretta le misure vengono dalla parte ricevuta: differenze piccole, la passata finale le toglie
        let diff = live.out.iter().zip(&expected.data).map(|(&a, &b)| (f32::from(a) - f32::from(b)).abs()).sum::<f32>() / live.out.len() as f32;
        eprintln!("diretta contro passata unica: scarto medio {diff:.3}");
        assert!(diff < 1.5, "scarto medio {diff}");
    }

    #[test]
    fn senza_pagine_con_pulita_non_si_tiene_niente() {
        let hub = CleanHub::default();
        hub.push(photo(160, 128), 16, None, 0, false);
        assert!(lock(&hub.state).job.is_none());
        assert!(hub.subscribe("a", 3, 0.4));
        assert!(!hub.subscribe("a", 3, 0.4), "lo stesso battito non chiede una passata intera");
        hub.push(photo(160, 128), 8, None, 4, false);
        hub.push(photo(160, 128), 12, None, 8, false);
        let st = lock(&hub.state);
        let job = st.job.as_ref().expect("lavoro in attesa");
        assert_eq!((job.rows, job.dirty_from), (12, 4), "le consegne si uniscono");
        drop(st);
        hub.unsubscribe("a");
        assert!(!hub.active());
        assert!(lock(&hub.state).job.is_none());
    }

    /// Misura (non fa parte delle prove normali): ricezione alla velocita' vera, tempo di ogni aggiornamento.
    /// `cargo test -p mode-sstv --release --lib -- --ignored misura_diretta --nocapture`
    #[test]
    #[ignore]
    fn misura_diretta() {
        // nome, larghezza, altezza, secondi per riga
        for (nome, w, h, line_s) in [("Scottie 1", 320u32, 256u32, 0.428f64), ("Martin 1", 320, 256, 0.447), ("Scottie 2", 320, 256, 0.278), ("Martin 2", 320, 256, 0.227), ("Robot 36", 320, 240, 0.150), ("PD 120", 640, 496, 0.254)] {
            let full = photo(w, h);
            let mut rx = RgbImage { width: w, height: h, data: vec![0; full.data.len()] };
            let mut live = LiveClean::new(denoise::DEFAULT_ORDER, denoise::DEFAULT_SMOOTH);
            let w3 = w as usize * 3;
            let (mut worst, mut sum, mut n) = (0.0f64, 0.0f64, 0);
            for rows in 1..=h as usize {
                rx.data[(rows - 1) * w3..rows * w3].copy_from_slice(&full.data[(rows - 1) * w3..rows * w3]);
                let t = Instant::now();
                live.update(&rx, rows, rows - 1, 1);
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                worst = worst.max(ms);
                sum += ms;
                n += 1;
            }
            let t = Instant::now();
            live.full(&rx, h as usize, clean_threads());
            let fin = t.elapsed().as_secs_f64() * 1000.0;
            let t = Instant::now();
            let _ = denoise::denoise(&full, denoise::DEFAULT_ORDER, denoise::DEFAULT_SMOOTH);
            let one = t.elapsed().as_secs_f64() * 1000.0;
            eprintln!(
                "{nome} {w}x{h}: riga ogni {:.0} ms; aggiornamento medio {:.1} ms, peggiore {worst:.1} ms; passata finale ({} thread) {fin:.0} ms; passata unica a 1 thread {one:.0} ms",
                line_s * 1000.0,
                sum / f64::from(n),
                clean_threads()
            );
        }
    }
}
