//! Pulizia delle immagini SSTV ricevute dal rumore, senza sfocare i dettagli.
//!
//! Metodo «non-local means»: ogni punto diventa la media dei punti vicini pesata da quanto la loro zona (una finestra di `2n+1` punti di lato) somiglia
//! alla sua. Il rumore e' stimato riga per riga, perche' in SSTV ogni riga e' un tratto di segnale a se' e arriva con il suo rumore.

use crate::RgbImage;

/// Ordine di partenza (finestra `2n+1`, raggio di ricerca `3n+1`, al massimo 10) e levigatezza di partenza.
pub const DEFAULT_ORDER: u32 = 3;
pub const DEFAULT_SMOOTH: f32 = 0.4;
const MAX_SEARCH: i32 = 10;

/// Risposta del filtro di Immerkaer (maschera 3x3 [1 -2 1; -2 4 -2; 1 -2 1]) nel punto `(x, y)` del canale `c`: annulla le sfumature
/// lineari, resta il rumore (deviazione standard 6 sigma) piu' la trama fine.
fn laplace(img: &RgbImage, x: usize, y: usize, c: usize) -> f32 {
    let w = img.width as usize;
    let p = |xx: usize, yy: usize| f32::from(img.data[(yy * w + xx) * 3 + c]);
    p(x - 1, y - 1) + p(x + 1, y - 1) + p(x - 1, y + 1) + p(x + 1, y + 1) - 2.0 * (p(x, y - 1) + p(x, y + 1) + p(x - 1, y) + p(x + 1, y)) + 4.0 * p(x, y)
}

/// Il rumore di tutta l'immagine, dalle zone piu' tranquille: blocchi 6x6, si prende il blocco al 10% piu' basso. La trama dell'immagine
/// (pelo, erba, scritte) alza le stime dei blocchi che la contengono, non quelle delle zone lisce: cosi' non si scambia il dettaglio per rumore.
fn global_sigma(img: &RgbImage) -> Option<f32> {
    let (w, h) = (img.width as usize, img.height as usize);
    const B: usize = 6;
    let mut blocks = Vec::new();
    let mut by = 1;
    while by + B < h {
        let mut bx = 1;
        while bx + B < w {
            let mut s = 0.0;
            for y in by..by + B {
                for x in bx..bx + B {
                    for c in 0..3 {
                        s += laplace(img, x, y, c).abs();
                    }
                }
            }
            // media di |N(0, 6 sigma)| = 6 sigma * sqrt(2/pi)
            let est = s / (B * B * 3) as f32 / (6.0 * (2.0 / std::f32::consts::PI).sqrt());
            // un blocco perfettamente piatto e' la parte non ancora ricevuta (nera) o un colore saturo: non dice niente sul rumore
            if est > 0.05 {
                blocks.push(est);
            }
            bx += B;
        }
        by += B;
    }
    if blocks.is_empty() {
        return None;
    }
    blocks.sort_by(f32::total_cmp);
    Some(blocks[blocks.len() / 10])
}

/// La deviazione standard del rumore di ogni riga (in SSTV ogni riga arriva con il suo rumore): mediana del filtro di Immerkaer sulla riga,
/// tenuta entro `cap` (il doppio del rumore delle zone lisce), perche' una riga piena di dettaglio non sembri rumorosa.
fn row_sigma(img: &RgbImage, cap: f32) -> Vec<f32> {
    let (w, h) = (img.width as usize, img.height as usize);
    if w < 3 || h < 3 {
        return vec![0.5; h];
    }
    let mut raw = Vec::with_capacity(h);
    let mut v: Vec<f32> = Vec::with_capacity((w - 2) * 3);
    for y in 0..h {
        let yc = y.clamp(1, h - 2);
        v.clear();
        for x in 1..w - 1 {
            for c in 0..3 {
                v.push(laplace(img, x, yc, c).abs());
            }
        }
        let mid = v.len() / 2;
        let median = if v.is_empty() { 0.0 } else { *v.select_nth_unstable_by(mid, f32::total_cmp).1 };
        // mediana di |N(0, 6 sigma)| = 0,6745 * 6 sigma
        raw.push((median / (0.6745 * 6.0)).min(cap).max(0.5));
    }
    // il rumore cambia poco da una riga all'altra: mediana su tre righe contro le stime sbagliate
    (0..h)
        .map(|y| {
            let mut t = [raw[y.saturating_sub(1)], raw[y], raw[(y + 1).min(h - 1)]];
            t.sort_by(f32::total_cmp);
            t[1]
        })
        .collect()
}

/// Toglie i puntini isolati (rumore impulsivo, un canale alla volta): un valore che si stacca di molto da almeno 7 degli 8 vicini, tutti dalla
/// stessa parte, diventa la mediana dei vicini. Un tratto largo anche un solo punto ha almeno due vicini simili e resta com'e'. Due passate,
/// per prendere anche i puntini appaiati.
fn remove_impulses(img: &RgbImage, threshold: f32) -> RgbImage {
    let (w, h) = (img.width as usize, img.height as usize);
    let mut cur = img.clone();
    if w < 3 || h < 3 {
        return cur;
    }
    for _ in 0..2 {
        let src = cur.data.clone();
        for y in 0..h {
            for x in 0..w {
                for c in 0..3 {
                    let v = f32::from(src[(y * w + x) * 3 + c]);
                    let mut nb = [0.0f32; 8];
                    let mut k = 0;
                    for dy in -1i32..=1 {
                        for dx in -1i32..=1 {
                            if dx == 0 && dy == 0 {
                                continue;
                            }
                            // ai bordi si specchia il punto opposto
                            let xx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                            let yy = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                            let (xx, yy) = if xx == x && dx != 0 || yy == y && dy != 0 {
                                ((x as i32 - dx).clamp(0, w as i32 - 1) as usize, (y as i32 - dy).clamp(0, h as i32 - 1) as usize)
                            } else {
                                (xx, yy)
                            };
                            nb[k] = f32::from(src[(yy * w + xx) * 3 + c]);
                            k += 1;
                        }
                    }
                    let above = nb.iter().filter(|&&n| v - n > threshold).count();
                    let below = nb.iter().filter(|&&n| n - v > threshold).count();
                    if above >= 7 || below >= 7 {
                        nb.sort_by(f32::total_cmp);
                        cur.data[(y * w + x) * 3 + c] = (0.5 * (nb[3] + nb[4])).round() as u8;
                    }
                }
            }
        }
    }
    cur
}

/// Per ogni riga: quanto si scosta dalla media delle righe sopra e sotto (`err`) e quanto quelle due differiscono fra loro (`gap`).
fn row_errors(img: &RgbImage) -> (Vec<f32>, Vec<f32>) {
    let (w, h) = (img.width as usize, img.height as usize);
    let mut err = vec![0.0f32; h];
    let mut gap = vec![0.0f32; h];
    if w < 8 || h < 5 {
        return (err, gap);
    }
    let row = |y: usize| &img.data[y * w * 3..(y + 1) * w * 3];
    let diff = |a: &[u8], b: &[u8], c: &[u8]| -> f32 {
        a.iter().zip(b).zip(c).map(|((&p, &u), &d)| (f32::from(p) - 0.5 * (f32::from(u) + f32::from(d))).abs()).sum::<f32>() / a.len() as f32
    };
    for y in 1..h - 1 {
        err[y] = diff(row(y), row(y - 1), row(y + 1));
        gap[y] = row(y - 1).iter().zip(row(y + 1)).map(|(&u, &d)| (f32::from(u) - f32::from(d)).abs()).sum::<f32>() / (w * 3) as f32;
    }
    (err, gap)
}

/// Lo scarto tipico di una riga dalle vicine in tutta l'immagine (mediana, almeno 2): la misura delle righe normali.
fn row_typical(img: &RgbImage) -> f32 {
    let h = img.height as usize;
    if img.width < 8 || h < 5 {
        return 2.0;
    }
    let (err, _) = row_errors(img);
    let mut sorted: Vec<f32> = err[1..h - 1].to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted[sorted.len() / 2].max(2.0)
}

/// Ripara le righe rovinate (un colpo di disturbo che cancella o sfasa una riga intera): una riga che si scosta dalla media delle righe sopra
/// e sotto molto piu' di quanto quelle due differiscano fra loro, e molto piu' delle righe normali (`typical`, da [`row_typical`] su tutta
/// l'immagine), si sostituisce per l'85% con l'interpolazione fra le righe buone piu' vicine. Si guarda la riga intera: un bordo orizzontale o
/// il tratto di una scritta non basta.
fn repair_rows(img: &RgbImage, typical: f32) -> RgbImage {
    let (w, h) = (img.width as usize, img.height as usize);
    let mut out = img.clone();
    if w < 8 || h < 5 {
        return out;
    }
    let (err, gap) = row_errors(img);
    // una riga rovinata alza l'errore anche delle due vicine (che la usano come riferimento): conta solo il massimo locale, piu' le righe
    // attaccate ugualmente fuori misura (fino a tre di fila)
    let bad: Vec<bool> = (0..h)
        .map(|y| y > 0 && y < h - 1 && err[y] > 4.0 * typical && err[y] > 1.5 * gap[y] + typical)
        .collect();
    let good = |y: usize| !bad[y];
    let mut y = 0;
    while y < h {
        if !bad[y] {
            y += 1;
            continue;
        }
        let start = y;
        while y < h && bad[y] {
            y += 1;
        }
        let end = y; // righe [start, end) rovinate
        if end - start > 3 || start == 0 || end >= h || !good(start - 1) || !good(end) {
            continue;
        }
        let (up, dn) = (start - 1, end);
        for yy in start..end {
            let t = (yy - up) as f32 / (dn - up) as f32;
            for i in 0..w * 3 {
                let interp = (1.0 - t) * f32::from(img.data[up * w * 3 + i]) + t * f32::from(img.data[dn * w * 3 + i]);
                let v = f32::from(img.data[yy * w * 3 + i]);
                out.data[yy * w * 3 + i] = (0.15 * v + 0.85 * interp).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Le misure di tutta l'immagine che servono alla pulizia: la riga tipica (per le righe rovinate), la soglia dei puntini e il tetto del rumore
/// di riga. Si calcolano una volta su tutta l'immagine (o sulla parte gia' ricevuta) e valgono per ogni fascia di righe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    typical: f32,
    threshold: f32,
    cap: f32,
}

impl Stats {
    pub fn of(img: &RgbImage) -> Stats {
        let typical = row_typical(img);
        let rows = repair_rows(img, typical);
        let threshold = global_sigma(&rows).map_or(40.0, |g| (5.0 * g).max(40.0));
        let pre = remove_impulses(&rows, threshold);
        Stats { typical, threshold, cap: sigma_cap(&pre) }
    }
}

fn sigma_cap(img: &RgbImage) -> f32 {
    global_sigma(img).map_or(f32::MAX, |g| (2.0 * g).max(1.0))
}

/// Quante righe sopra e sotto servono per pulire una riga come se ci fosse tutta l'immagine: la ricerca e la finestra del non-local means,
/// piu' i prepassaggi (righe rovinate fino a tre di fila, due passate dei puntini, la stima del rumore di riga) e un margine.
pub fn context_rows(order: u32) -> usize {
    let n = order.clamp(1, 6) as usize;
    (3 * n + 1).min(MAX_SEARCH as usize) + n + 12
}

/// Pulisce l'immagine. `order`: 1..=6 (ordine del filtro); `smooth`: 0,05..=2,0 (piu' alto = piu' liscio, meno dettaglio).
///
/// Prima si tolgono i guasti che il non-local means non puo' correggere, perche' ogni punto si sposta al massimo di pochi sigma: le righe
/// rovinate e i puntini colorati isolati. Poi il non-local means sul risultato.
pub fn denoise(img: &RgbImage, order: u32, smooth: f32) -> RgbImage {
    denoise_parallel(img, order, smooth, 1)
}

/// Come [`denoise`], con l'immagine divisa in fasce di righe pulite da `threads` thread insieme: il risultato e' identico, byte per byte.
pub fn denoise_parallel(img: &RgbImage, order: u32, smooth: f32, threads: usize) -> RgbImage {
    let h = img.height as usize;
    let stats = Stats::of(img);
    RgbImage { width: img.width, height: img.height, data: rows_parallel(img, h, 0, h, order, smooth, &stats, threads) }
}

/// Le righe `[y0, y1)` pulite, divise in fasce fra `threads` thread (ognuna con le sue righe di contesto): uguali a una sola passata.
#[allow(clippy::too_many_arguments)]
pub fn rows_parallel(img: &RgbImage, limit: usize, y0: usize, y1: usize, order: u32, smooth: f32, stats: &Stats, threads: usize) -> Vec<u8> {
    let y1 = y1.min(limit).min(img.height as usize);
    let y0 = y0.min(y1);
    // una fascia piu' corta del contesto costa piu' in contesto che in righe utili
    let min_band = context_rows(order).max(16);
    let bands = threads.max(1).min(((y1 - y0) / min_band).max(1));
    if bands <= 1 {
        return denoise_rows(img, limit, y0, y1, order, smooth, stats);
    }
    let step = (y1 - y0).div_ceil(bands);
    let cuts: Vec<(usize, usize)> = (0..bands).map(|k| (y0 + k * step, (y0 + (k + 1) * step).min(y1))).filter(|(a, b)| a < b).collect();
    let parts: Vec<Vec<u8>> = std::thread::scope(|s| {
        let handles: Vec<_> = cuts
            .iter()
            .map(|&(a, b)| {
                s.spawn(move || {
                    lower_priority();
                    denoise_rows(img, limit, a, b, order, smooth, stats)
                })
            })
            .collect();
        // un thread che non torna (non dovrebbe succedere): quella fascia si rifa' qui
        handles.into_iter().zip(&cuts).map(|(hd, &(a, b))| hd.join().unwrap_or_else(|_| denoise_rows(img, limit, a, b, order, smooth, stats))).collect()
    });
    parts.concat()
}

/// La pulizia lascia sempre il passo alla ricezione, all'audio e agli altri modi: i suoi thread girano a priorita' sotto la normale.
#[cfg(windows)]
pub fn lower_priority() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
    // SAFETY: GetCurrentThread e' una pseudo-maniglia del thread corrente, sempre valida
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
}

#[cfg(not(windows))]
pub fn lower_priority() {}

/// Le righe `[y0, y1)` pulite (RGB, 3 byte per punto), guardando l'immagine solo fino alla riga `limit` (la parte gia' ricevuta) e solo
/// le righe di contesto attorno: il risultato e' lo stesso che si avrebbe pulendo le prime `limit` righe in una volta con le stesse misure.
pub fn denoise_rows(img: &RgbImage, limit: usize, y0: usize, y1: usize, order: u32, smooth: f32, stats: &Stats) -> Vec<u8> {
    let w = img.width as usize;
    let limit = limit.min(img.height as usize);
    let y1 = y1.min(limit);
    let y0 = y0.min(y1);
    if y0 == y1 || w == 0 {
        return Vec::new();
    }
    let c = context_rows(order);
    let (s0, s1) = (y0.saturating_sub(c), (y1 + c).min(limit));
    let slab = RgbImage { width: img.width, height: (s1 - s0) as u32, data: img.data[s0 * w * 3..s1 * w * 3].to_vec() };
    let rows = repair_rows(&slab, stats.typical);
    let pre = remove_impulses(&rows, stats.threshold);
    nlm(&pre, order, smooth, stats.cap, y0 - s0, y1 - s0)
}

/// Il non-local means sulle righe `[o0, o1)` di `img` (restituite in RGB); `cap`: il tetto del rumore di riga.
fn nlm(img: &RgbImage, order: u32, smooth: f32, cap: f32, o0: usize, o1: usize) -> Vec<u8> {
    let (w, h) = (img.width as usize, img.height as usize);
    let o1 = o1.min(h);
    let o0 = o0.min(o1);
    if w == 0 || o0 == o1 {
        return Vec::new();
    }
    let n = order.clamp(1, 6) as usize;
    let smooth = smooth.clamp(0.05, 2.0);
    let search = (3 * n + 1).min(MAX_SEARCH as usize);
    let sigma = row_sigma(img, cap);
    let var: Vec<f32> = sigma.iter().map(|s| s * s).collect();
    let pixels = w * h;
    let f: Vec<f32> = img.data.iter().map(|&v| f32::from(v)).collect();

    let mut acc = vec![0.0f32; pixels * 3];
    let mut wsum = vec![0.0f32; pixels];
    let mut wmax = vec![0.0f32; pixels];
    let mut d = vec![0.0f32; pixels];
    let mut col = vec![0.0f32; w];
    let area = ((2 * n + 1) * (2 * n + 1)) as f32;
    let h2k = smooth * smooth * 4.0;
    // oltre questo esponente il peso e' sotto 1e-4 e si scarterebbe comunque: non serve calcolare l'esponenziale
    const SKIP: f32 = 9.22;

    let search = search as i32;
    for dy in 0..=search {
        for dx in -search..=search {
            if dy == 0 && dx <= 0 {
                continue; // ogni coppia si guarda una volta e si conta per tutti e due i punti
            }
            let dyu = dy as usize;
            // le coppie che toccano le righe da restituire: il primo punto fra o0 - dy e o1 (il secondo sta dy righe sotto)
            let (ylo, yhi) = (o0.saturating_sub(dyu), o1);
            let (dlo, dhi) = (ylo.saturating_sub(n), (yhi + n).min(h));
            // differenza al quadrato, media dei tre canali, fra ogni punto e quello spostato
            for y in dlo..dhi {
                let yb = (y + dyu).min(h - 1);
                let (ra, rb) = (&f[y * w * 3..(y + 1) * w * 3], &f[yb * w * 3..(yb + 1) * w * 3]);
                let drow = &mut d[y * w..(y + 1) * w];
                for (x, dv) in drow.iter_mut().enumerate() {
                    let xb = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                    let (pa, pb) = (&ra[x * 3..x * 3 + 3], &rb[xb * 3..xb * 3 + 3]);
                    let mut s = 0.0;
                    for c in 0..3 {
                        let e = pa[c] - pb[c];
                        s += e * e;
                    }
                    *dv = s / 3.0;
                }
            }
            for y in ylo..yhi {
                // somma sulle finestre: prima le colonne, poi le righe, sempre da capo (niente somme cumulate che perdono precisione)
                let (y0w, y1w) = (y.saturating_sub(n), (y + n + 1).min(h));
                col.fill(0.0);
                for yy in y0w..y1w {
                    for (cv, dv) in col.iter_mut().zip(&d[yy * w..(yy + 1) * w]) {
                        *cv += dv;
                    }
                }
                let yb = (y + dyu).min(h - 1);
                // le due righe possono avere rumore diverso: si usa la media delle varianze; si toglie la parte dovuta al solo rumore (2 sigma^2)
                let v = 0.5 * (var[y] + var[yb]);
                let h2 = (h2k * v).max(1e-3);
                let rows_in = (y1w - y0w) as f32;
                for x in 0..w {
                    let (x0, x1) = (x.saturating_sub(n), (x + n + 1).min(w));
                    let mut sum = 0.0;
                    for cv in &col[x0..x1] {
                        sum += cv;
                    }
                    let cells = rows_in * (x1 - x0) as f32;
                    let dist = sum / cells.max(1.0);
                    let excess = (dist - 2.0 * v).max(0.0);
                    let q = excess / h2;
                    if q > SKIP {
                        continue;
                    }
                    let wgt = (-q).exp() * (cells / area).min(1.0);
                    if wgt < 1e-4 {
                        continue;
                    }
                    let xb = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                    let (a, b) = (y * w + x, yb * w + xb);
                    for c in 0..3 {
                        acc[a * 3 + c] += wgt * f[b * 3 + c];
                        acc[b * 3 + c] += wgt * f[a * 3 + c];
                    }
                    wsum[a] += wgt;
                    wsum[b] += wgt;
                    wmax[a] = wmax[a].max(wgt);
                    wmax[b] = wmax[b].max(wgt);
                }
            }
        }
    }

    let mut data = Vec::with_capacity((o1 - o0) * w * 3);
    for (y, sg) in sigma.iter().enumerate().take(o1).skip(o0) {
        // il rumore sposta un punto di poco: la pulizia non lo sposta piu' di 2,5 sigma (la levigatezza allarga fino a 4), cosi' un bordo
        // netto o una scritta colorata non si sbava mai anche se la stima del rumore sbaglia
        let limit = sg * (2.5 + 0.75 * smooth);
        for x in 0..w {
            let i = y * w + x;
            // il punto stesso pesa quanto il suo miglior vicino
            let own = wmax[i].max(1e-3);
            let total = wsum[i] + own;
            for c in 0..3 {
                let orig = f[i * 3 + c];
                let v = (acc[i * 3 + c] + own * orig) / total;
                data.push(v.clamp(orig - limit, orig + limit).round().clamp(0.0, 255.0) as u8);
            }
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numeri a caso ripetibili (non serve niente di crittografico).
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 33) as f32) / (1u64 << 31) as f32
        }
        /// Rumore circa gaussiano (somma di dodici numeri uniformi).
        fn gauss(&mut self) -> f32 {
            (0..12).map(|_| self.next()).sum::<f32>() - 6.0
        }
    }

    fn scene(w: u32, h: u32) -> RgbImage {
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let v = if (x / 40 + y / 32) % 2 == 0 { 60.0 } else { 190.0 } + (x as f32 / w as f32) * 30.0;
                data.extend_from_slice(&[v as u8, (v * 0.8) as u8, (255.0 - v) as u8]);
            }
        }
        RgbImage { width: w, height: h, data }
    }

    fn noisy(clean: &RgbImage, sigma: f32) -> RgbImage {
        let mut rng = Lcg(7);
        let w = clean.width as usize;
        let data = clean
            .data
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let row = i / 3 / w;
                let s = sigma * (0.7 + 0.6 * ((row % 5) as f32 / 4.0)); // il rumore cambia da riga a riga
                (f32::from(v) + s * rng.gauss()).round().clamp(0.0, 255.0) as u8
            })
            .collect();
        RgbImage { width: clean.width, height: clean.height, data }
    }

    fn mse(a: &RgbImage, b: &RgbImage) -> f32 {
        a.data.iter().zip(&b.data).map(|(&x, &y)| (f32::from(x) - f32::from(y)).powi(2)).sum::<f32>() / a.data.len() as f32
    }

    /// Il solo non-local means, senza i prepassaggi (per vedere quanto aggiungono).
    fn solo_nlm(img: &RgbImage) -> RgbImage {
        let data = nlm(img, DEFAULT_ORDER, DEFAULT_SMOOTH, sigma_cap(img), 0, img.height as usize);
        RgbImage { width: img.width, height: img.height, data }
    }

    #[test]
    fn toglie_il_rumore_e_tiene_i_bordi() {
        let clean = scene(160, 128);
        let bad = noisy(&clean, 18.0);
        let out = denoise(&bad, DEFAULT_ORDER, DEFAULT_SMOOTH);
        let (before, after) = (mse(&clean, &bad), mse(&clean, &out));
        assert!(after < before * 0.5, "errore da {before} a {after}");
        // un bordo netto resta netto: i due lati di una riga di quadrati restano lontani
        let at = |i: &RgbImage, x: usize, y: usize| i32::from(i.data[(y * 160 + x) * 3]);
        assert!((at(&out, 38, 10) - at(&out, 42, 10)).abs() > 80);
    }

    #[test]
    fn immagine_pulita_resta_quasi_uguale() {
        let clean = scene(80, 64);
        let out = denoise(&clean, DEFAULT_ORDER, DEFAULT_SMOOTH);
        assert!(mse(&clean, &out) < 4.0);
    }

    /// Come una foto vera con scritte in sovraimpressione: fondo con trama fine (pelo), tratti sottili di colori saturi a bordi netti.
    fn scene_testo(w: u32, h: u32) -> RgbImage {
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let (xf, yf) = (x as f32, y as f32);
                let t = 110.0 + 35.0 * (xf * 0.7 + yf * 0.4).sin() * (xf * 0.3 - yf * 0.8).cos() + 25.0 * (xf * 0.05).sin() * (yf * 0.07).cos();
                let mut p = [t, t * 0.9, t * 0.75];
                // lettere fatte di tratti larghi 2-3 punti, colori diversi
                let colori = [[255.0, 30.0, 30.0], [255.0, 220.0, 0.0], [20.0, 230.0, 40.0], [30.0, 80.0, 255.0], [230.0, 0.0, 230.0]];
                let cella = x / 16;
                let (lx, ly) = (x % 16, y % 24);
                let tratto = (ly >= 4 && ly < 20) && (lx == 3 || lx == 4 || lx == 11 || lx == 12 || (ly >= 4 && ly < 7 && lx > 3 && lx < 12) || (ly >= 11 && ly < 13));
                if tratto && (y / 24) % 2 == 0 {
                    p = colori[(cella as usize + (y / 24) as usize) % colori.len()];
                }
                data.extend_from_slice(&[p[0].clamp(0.0, 255.0) as u8, p[1].clamp(0.0, 255.0) as u8, p[2].clamp(0.0, 255.0) as u8]);
            }
        }
        RgbImage { width: w, height: h, data }
    }

    /// Somma dei salti fra punti vicini: se cala, i bordi si sono ammorbiditi.
    fn bordi(i: &RgbImage) -> f32 {
        let w = i.width as usize;
        i.data.chunks(w * 3).map(|r| r.windows(4).map(|p| (f32::from(p[0]) - f32::from(p[3])).abs()).sum::<f32>()).sum::<f32>()
    }

    #[test]
    fn scritte_colorate_non_peggiorano() {
        let clean = scene_testo(160, 96);
        let bad = noisy(&clean, 3.0);
        let out = denoise(&bad, DEFAULT_ORDER, DEFAULT_SMOOTH);
        let (before, after) = (mse(&clean, &bad), mse(&clean, &out));
        let (eb, eo) = (bordi(&clean), bordi(&out));
        eprintln!("scritte: errore originale {before:.2} pulita {after:.2}; bordi {eb:.0} -> {eo:.0} ({:.3})", eo / eb);
        // con poco rumore non c'e' molto da togliere: basta non peggiorare (2% di margine per gli arrotondamenti)
        assert!(after <= before * 1.02, "la pulita peggiora: errore da {before} a {after}");
        assert!(eo > eb * 0.95, "bordi ammorbiditi: {eb} -> {eo}");
        // con piu' rumore deve migliorare, sempre senza sbavare le scritte
        let bad = noisy(&clean, 10.0);
        let out = denoise(&bad, DEFAULT_ORDER, DEFAULT_SMOOTH);
        let (before, after) = (mse(&clean, &bad), mse(&clean, &out));
        eprintln!("scritte rumore forte: errore originale {before:.2} pulita {after:.2}; bordi {:.3}", bordi(&out) / eb);
        assert!(after < before * 0.8, "errore da {before} a {after}");
        assert!(bordi(&out) > eb * 0.9);
        // senza rumore la pulita non deve toccare quasi nulla
        let same = denoise(&clean, DEFAULT_ORDER, DEFAULT_SMOOTH);
        eprintln!("scritte senza rumore: errore {:.2}", mse(&clean, &same));
        assert!(mse(&clean, &same) < 2.0);
    }

    #[test]
    fn piu_levigatezza_piu_pulizia() {
        let clean = scene(120, 96);
        let bad = noisy(&clean, 18.0);
        let low = mse(&clean, &denoise(&bad, 2, 0.1));
        let high = mse(&clean, &denoise(&bad, 2, 0.6));
        assert!(high < low, "{high} contro {low}");
    }

    /// Puntini colorati: la frazione `frac` dei punti ha un canale a caso portato a 0 o 255.
    fn impulsi(clean: &RgbImage, frac: f32, seed: u64) -> RgbImage {
        let mut rng = Lcg(seed);
        let mut out = clean.clone();
        for p in out.data.chunks_mut(3) {
            if rng.next() < frac {
                let c = ((rng.next() * 3.0) as usize).min(2);
                p[c] = if rng.next() < 0.5 { 0 } else { 255 };
            }
        }
        out
    }

    /// Righe intere sostituite da rumore o sfasate di qualche punto.
    fn righe_rotte(clean: &RgbImage, seed: u64) -> RgbImage {
        let mut rng = Lcg(seed);
        let w = clean.width as usize;
        let mut out = clean.clone();
        for (k, y) in [9usize, 23, 40, 41, 66, 80].into_iter().enumerate() {
            let r = &mut out.data[y * w * 3..(y + 1) * w * 3];
            if k % 2 == 0 {
                r.iter_mut().for_each(|v| *v = (rng.next() * 255.0) as u8);
            } else {
                let src = clean.data[y * w * 3..(y + 1) * w * 3].to_vec();
                for x in 0..w {
                    r[x * 3..x * 3 + 3].copy_from_slice(&src[((x + 9) % w) * 3..((x + 9) % w) * 3 + 3]);
                }
            }
        }
        out
    }

    #[test]
    fn toglie_i_puntini_colorati() {
        for clean in [scene_testo(160, 96), scene(160, 96)] {
            for frac in [0.03, 0.1] {
                let bad = impulsi(&clean, frac, 11);
                let (before, old, after) = (mse(&clean, &bad), mse(&clean, &solo_nlm(&bad)), mse(&clean, &denoise(&bad, DEFAULT_ORDER, DEFAULT_SMOOTH)));
                eprintln!("puntini {frac}: originale {before:.1}, solo non-local means {old:.1}, pulita {after:.1}");
                assert!(after < before * 0.25, "errore da {before} a {after}");
            }
        }
        // puntini sopra il rumore normale
        let clean = scene_testo(160, 96);
        let bad = impulsi(&noisy(&clean, 6.0), 0.05, 5);
        let (before, after) = (mse(&clean, &bad), mse(&clean, &denoise(&bad, DEFAULT_ORDER, DEFAULT_SMOOTH)));
        eprintln!("puntini con rumore: {before:.1} -> {after:.1}");
        assert!(after < before * 0.3);
    }

    #[test]
    fn attenua_le_righe_rotte() {
        for clean in [scene_testo(160, 96), scene(160, 96)] {
            let bad = righe_rotte(&clean, 3);
            let (before, old, after) = (mse(&clean, &bad), mse(&clean, &solo_nlm(&bad)), mse(&clean, &denoise(&bad, DEFAULT_ORDER, DEFAULT_SMOOTH)));
            eprintln!("righe rotte: originale {before:.1}, solo non-local means {old:.1}, pulita {after:.1}");
            assert!(after < before * 0.35, "errore da {before} a {after}");
        }
    }

    /// Misura dei tempi (non fa parte delle prove normali): `cargo test -p mode-sstv --release -- --ignored misura --nocapture`.
    #[test]
    #[ignore]
    fn misura_tempi_della_pulizia() {
        for (nome, w, h) in [("Scottie/Martin", 320u32, 256u32), ("Robot 36", 320, 240), ("PD 120", 640, 496)] {
            let img = noisy(&scene_testo(w, h), 8.0);
            let t = std::time::Instant::now();
            let _ = denoise(&img, DEFAULT_ORDER, DEFAULT_SMOOTH);
            let full = t.elapsed().as_secs_f64() * 1000.0;
            eprintln!("{nome} {w}x{h}: immagine intera {full:.0} ms ({:.2} ms/riga)", full / f64::from(h));
        }
    }

    /// A fasce (con le stesse misure) o con piu' thread il risultato e' identico, byte per byte, a una passata unica: anche con righe
    /// rovinate e puntini vicino ai tagli, per ogni ordine.
    #[test]
    fn a_fasce_uguale_alla_passata_unica() {
        let img = impulsi(&righe_rotte(&noisy(&scene_testo(160, 96), 9.0), 4), 0.02, 9);
        for order in [1, 3, 6] {
            let one = denoise(&img, order, 0.5);
            for threads in [2, 3] {
                assert_eq!(denoise_parallel(&img, order, 0.5, threads), one, "ordine {order}, {threads} thread");
            }
            let stats = Stats::of(&img);
            let mut pieces = Vec::new();
            for (a, b) in [(0, 7), (7, 40), (40, 41), (41, 80), (80, 96)] {
                pieces.extend(denoise_rows(&img, 96, a, b, order, 0.5, &stats));
            }
            assert_eq!(pieces, one.data, "ordine {order} a fasce");
        }
        // solo la parte ricevuta: come pulire l'immagine tagliata a quella riga
        let cut = RgbImage { width: 160, height: 50, data: img.data[..160 * 50 * 3].to_vec() };
        let stats = Stats::of(&cut);
        assert_eq!(denoise_rows(&img, 50, 20, 50, 3, 0.4, &stats), denoise(&cut, 3, 0.4).data[20 * 160 * 3..].to_vec());
    }

    #[test]
    fn senza_guasti_i_prepassaggi_non_toccano_nulla() {
        for clean in [scene_testo(160, 96), scene(160, 96)] {
            assert_eq!(repair_rows(&clean, row_typical(&clean)), clean);
            let t = global_sigma(&clean).map_or(40.0, |g| (5.0 * g).max(40.0));
            assert_eq!(remove_impulses(&clean, t), clean);
        }
    }
}
