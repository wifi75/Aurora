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
/// tenuta entro il doppio del rumore delle zone lisce, perche' una riga piena di dettaglio non sembri rumorosa.
fn row_sigma(img: &RgbImage) -> Vec<f32> {
    let (w, h) = (img.width as usize, img.height as usize);
    if w < 3 || h < 3 {
        return vec![0.5; h];
    }
    let cap = global_sigma(img).map_or(f32::MAX, |g| (2.0 * g).max(1.0));
    let mut raw = Vec::with_capacity(h);
    for y in 0..h {
        let yc = y.clamp(1, h - 2);
        let mut v: Vec<f32> = Vec::with_capacity((w - 2) * 3);
        for x in 1..w - 1 {
            for c in 0..3 {
                v.push(laplace(img, x, yc, c).abs());
            }
        }
        v.sort_by(f32::total_cmp);
        let median = v.get(v.len() / 2).copied().unwrap_or(0.0);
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

/// Ripara le righe rovinate (un colpo di disturbo che cancella o sfasa una riga intera): una riga che si scosta dalla media delle righe sopra
/// e sotto molto piu' di quanto quelle due differiscano fra loro, e molto piu' delle righe normali, si sostituisce per l'85% con
/// l'interpolazione fra le righe buone piu' vicine. Si guarda la riga intera: un bordo orizzontale o il tratto di una scritta non basta.
fn repair_rows(img: &RgbImage) -> RgbImage {
    let (w, h) = (img.width as usize, img.height as usize);
    let mut out = img.clone();
    if w < 8 || h < 5 {
        return out;
    }
    let row = |y: usize| &img.data[y * w * 3..(y + 1) * w * 3];
    let diff = |a: &[u8], b: &[u8], c: &[u8]| -> f32 {
        a.iter().zip(b).zip(c).map(|((&p, &u), &d)| (f32::from(p) - 0.5 * (f32::from(u) + f32::from(d))).abs()).sum::<f32>() / a.len() as f32
    };
    let mut err = vec![0.0f32; h];
    let mut gap = vec![0.0f32; h];
    for y in 1..h - 1 {
        err[y] = diff(row(y), row(y - 1), row(y + 1));
        gap[y] = row(y - 1).iter().zip(row(y + 1)).map(|(&u, &d)| (f32::from(u) - f32::from(d)).abs()).sum::<f32>() / (w * 3) as f32;
    }
    let mut sorted: Vec<f32> = err[1..h - 1].to_vec();
    sorted.sort_by(f32::total_cmp);
    let typical = sorted[sorted.len() / 2].max(2.0);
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

/// Pulisce l'immagine. `order`: 1..=6 (ordine del filtro); `smooth`: 0,05..=2,0 (piu' alto = piu' liscio, meno dettaglio).
///
/// Prima si tolgono i guasti che il non-local means non puo' correggere, perche' ogni punto si sposta al massimo di pochi sigma: le righe
/// rovinate e i puntini colorati isolati. Poi il non-local means sul risultato.
pub fn denoise(img: &RgbImage, order: u32, smooth: f32) -> RgbImage {
    let rows = repair_rows(img);
    let threshold = global_sigma(&rows).map_or(40.0, |g| (5.0 * g).max(40.0));
    let pre = remove_impulses(&rows, threshold);
    nlm(&pre, order, smooth)
}

fn nlm(img: &RgbImage, order: u32, smooth: f32) -> RgbImage {
    let (w, h) = (img.width as i32, img.height as i32);
    let n = order.clamp(1, 6) as i32;
    let smooth = smooth.clamp(0.05, 2.0);
    let search = (3 * n + 1).min(MAX_SEARCH);
    let sigma = row_sigma(img);
    let pixels = (w * h) as usize;

    // un punto per posizione, tre canali
    let px = |x: i32, y: i32, c: usize| f32::from(img.data[(((y.clamp(0, h - 1)) * w + x.clamp(0, w - 1)) * 3) as usize + c]);

    let mut acc = vec![0.0f32; pixels * 3];
    let mut wsum = vec![0.0f32; pixels];
    let mut wmax = vec![0.0f32; pixels];
    let iw = (w + 1) as usize;
    let mut integral = vec![0.0f32; iw * (h + 1) as usize];
    let mut d = vec![0.0f32; pixels];

    for dy in -search..=search {
        for dx in -search..=search {
            if dy < 0 || (dy == 0 && dx <= 0) {
                continue; // ogni coppia si guarda una volta e si conta per tutti e due i punti
            }
            // differenza al quadrato, media dei tre canali, fra ogni punto e quello spostato
            for y in 0..h {
                for x in 0..w {
                    let mut s = 0.0;
                    for c in 0..3 {
                        let e = px(x, y, c) - px(x + dx, y + dy, c);
                        s += e * e;
                    }
                    d[(y * w + x) as usize] = s / 3.0;
                }
            }
            // somma sulle finestre con l'immagine integrale
            for y in 0..h {
                let mut row = 0.0;
                for x in 0..w {
                    row += d[(y * w + x) as usize];
                    integral[(y as usize + 1) * iw + x as usize + 1] = integral[y as usize * iw + x as usize + 1] + row;
                }
            }
            let area = ((2 * n + 1) * (2 * n + 1)) as f32;
            for y in 0..h {
                let (y0, y1) = ((y - n).clamp(0, h), (y + n + 1).clamp(0, h));
                for x in 0..w {
                    let (x0, x1) = ((x - n).clamp(0, w), (x + n + 1).clamp(0, w));
                    let cells = ((y1 - y0) * (x1 - x0)) as f32;
                    let sum = integral[y1 as usize * iw + x1 as usize] - integral[y0 as usize * iw + x1 as usize] - integral[y1 as usize * iw + x0 as usize] + integral[y0 as usize * iw + x0 as usize];
                    let dist = sum / cells.max(1.0);
                    // le due righe possono avere rumore diverso: si usa la media delle varianze; si toglie la parte dovuta al solo rumore (2 sigma^2)
                    let (ya, yb) = (y as usize, (y + dy).clamp(0, h - 1) as usize);
                    let var = 0.5 * (sigma[ya] * sigma[ya] + sigma[yb] * sigma[yb]);
                    let excess = (dist - 2.0 * var).max(0.0);
                    let h2 = (smooth * smooth * 4.0 * var).max(1e-3);
                    let wgt = (-excess / h2).exp() * (cells / area).min(1.0);
                    if wgt < 1e-4 {
                        continue;
                    }
                    let (a, b) = ((y * w + x) as usize, ((y + dy).clamp(0, h - 1) * w + (x + dx).clamp(0, w - 1)) as usize);
                    for c in 0..3 {
                        acc[a * 3 + c] += wgt * px(x + dx, y + dy, c);
                        acc[b * 3 + c] += wgt * px(x, y, c);
                    }
                    wsum[a] += wgt;
                    wsum[b] += wgt;
                    wmax[a] = wmax[a].max(wgt);
                    wmax[b] = wmax[b].max(wgt);
                }
            }
        }
    }

    let mut data = Vec::with_capacity(pixels * 3);
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            // il punto stesso pesa quanto il suo miglior vicino
            let own = wmax[i].max(1e-3);
            let total = wsum[i] + own;
            // il rumore sposta un punto di poco: la pulizia non lo sposta piu' di 2,5 sigma (la levigatezza allarga fino a 4), cosi' un bordo
            // netto o una scritta colorata non si sbava mai anche se la stima del rumore sbaglia
            let limit = sigma[y as usize] * (2.5 + 0.75 * smooth);
            for c in 0..3 {
                let orig = px(x, y, c);
                let v = (acc[i * 3 + c] + own * orig) / total;
                data.push(v.clamp(orig - limit, orig + limit).round().clamp(0.0, 255.0) as u8);
            }
        }
    }
    RgbImage { width: img.width, height: img.height, data }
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
                let (before, old, after) = (mse(&clean, &bad), mse(&clean, &nlm(&bad, DEFAULT_ORDER, DEFAULT_SMOOTH)), mse(&clean, &denoise(&bad, DEFAULT_ORDER, DEFAULT_SMOOTH)));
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
            let (before, old, after) = (mse(&clean, &bad), mse(&clean, &nlm(&bad, DEFAULT_ORDER, DEFAULT_SMOOTH)), mse(&clean, &denoise(&bad, DEFAULT_ORDER, DEFAULT_SMOOTH)));
            eprintln!("righe rotte: originale {before:.1}, solo non-local means {old:.1}, pulita {after:.1}");
            assert!(after < before * 0.35, "errore da {before} a {after}");
        }
    }

    #[test]
    fn senza_guasti_i_prepassaggi_non_toccano_nulla() {
        for clean in [scene_testo(160, 96), scene(160, 96)] {
            assert_eq!(repair_rows(&clean), clean);
            let t = global_sigma(&clean).map_or(40.0, |g| (5.0 * g).max(40.0));
            assert_eq!(remove_impulses(&clean, t), clean);
        }
    }
}
