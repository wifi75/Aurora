//! Immagini JPEG2000 (file `.jp2` di EasyPal e QSSTV) con `openjp2`, porting in Rust puro di
//! OpenJPEG (licenza BSD-2), senza codice C e senza thread.
//!
//! Codifica a piu' strati di qualita' (una parte iniziale del file da' gia' un'immagine
//! sfocata), decodifica tollerante dei file troncati, limiti di misura per i dati dalla radio.

use openjp2::{CoreImage, CoreImageComp, DecodeLimits, DecodeParameters, EncodeParameters, Image};

/// Lato massimo accettato in ricezione.
const MAX_SIDE: u32 = 4096;

/// Immagine RGB a 8 bit, righe dall'alto, pixel `[r, g, b]` consecutivi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl RgbImage {
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        (pixels.len() == width as usize * height as usize * 3 && width > 0 && height > 0).then_some(
            Self {
                width,
                height,
                pixels,
            },
        )
    }
}

/// Codifica in JP2. `ratio` e' il rapporto di compressione dello strato finale (per esempio
/// 30 = trenta volte piu' piccolo dei dati grezzi); si aggiungono due strati piu' compressi
/// davanti, per le immagini parziali.
pub fn encode_jp2(img: &RgbImage, ratio: f32) -> Result<Vec<u8>, String> {
    let n = img.width as usize * img.height as usize;
    if img.pixels.len() != n * 3 || n == 0 {
        return Err("misure dell'immagine non coerenti".into());
    }
    let plane = |c: usize| -> Vec<i32> {
        img.pixels
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| i32::from(p[c]))
            .collect()
    };
    let comp = |data: Vec<i32>| CoreImageComp {
        dx: 1,
        dy: 1,
        w: img.width,
        h: img.height,
        x0: 0,
        y0: 0,
        prec: 8,
        bpp: 8,
        sgnd: 0,
        resno_decoded: 0,
        factor: 0,
        alpha: 0,
        data,
    };
    let core = CoreImage {
        x0: 0,
        y0: 0,
        x1: img.width,
        y1: img.height,
        numcomps: 3,
        color_space: openjp2::ColorSpace::Srgb,
        comps: vec![comp(plane(0)), comp(plane(1)), comp(plane(2))],
        icc_profile_buf: Vec::new(),
        icc_profile_is_cielab: false,
    };
    let ratio = ratio.max(1.0);
    let side = img.width.min(img.height);
    // livelli di decomposizione: finche' il lato piu' corto resta di almeno 8 pixel
    let mut res = 1u32;
    while res < 6 && side >> res >= 8 {
        res += 1;
    }
    let mut params = EncodeParameters::new()
        .num_resolutions(res)
        .irreversible(true)
        .layer_rate(ratio * 4.0)
        .layer_rate(ratio * 2.0)
        .layer_rate(ratio);
    params.low_level().tcp_mct = 1;
    Image::from_core_image(core)
        .encode_jp2(params)
        .map_err(|e| e.to_string())
}

/// Decodifica un file JP2 o J2K, anche troncato (l'immagine parziale ha i dettagli che ci sono).
pub fn decode(bytes: &[u8]) -> Option<RgbImage> {
    let limits = DecodeLimits::new()
        .max_image_size(MAX_SIDE, MAX_SIDE)
        .max_mem_alloc(256 << 20);
    let params = DecodeParameters::new().strict(false).limits(limits);
    let img = Image::from_bytes_with(bytes, params).ok()?;
    let comps = img.components();
    let first = comps.first()?;
    let (w, h) = (first.w, first.h);
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return None;
    }
    // ogni componente portata a 8 bit e alla misura della prima (campioni vicini)
    let sample = |c: &CoreImageComp, x: u32, y: u32| -> u8 {
        let cx = (u64::from(x) * u64::from(c.w) / u64::from(w)) as usize;
        let cy = (u64::from(y) * u64::from(c.h) / u64::from(h)) as usize;
        let v = c.data.get(cy * c.w as usize + cx).copied().unwrap_or(0);
        let v = if c.sgnd != 0 {
            v + (1 << c.prec.saturating_sub(1))
        } else {
            v
        };
        let v = if c.prec > 8 {
            v >> (c.prec - 8)
        } else {
            v << (8 - c.prec.min(8))
        };
        v.clamp(0, 255) as u8
    };
    let mut pixels = Vec::with_capacity(w as usize * h as usize * 3);
    for y in 0..h {
        for x in 0..w {
            if comps.len() >= 3 {
                for c in &comps[..3] {
                    pixels.push(sample(c, x, y));
                }
            } else {
                let g = sample(first, x, y);
                pixels.extend_from_slice(&[g, g, g]);
            }
        }
    }
    RgbImage::new(w, h, pixels)
}

/// Ridimensiona con la media delle aree (riduzione) o i campioni vicini (ingrandimento).
pub fn resize(img: &RgbImage, width: u32, height: u32) -> Option<RgbImage> {
    if width == 0 || height == 0 || img.width == 0 || img.height == 0 {
        return None;
    }
    if (width, height) == (img.width, img.height) {
        return Some(img.clone());
    }
    let (sw, sh) = (img.width as usize, img.height as usize);
    let (dw, dh) = (width as usize, height as usize);
    let mut pixels = Vec::with_capacity(dw * dh * 3);
    for y in 0..dh {
        let y0 = y * sh / dh;
        let y1 = ((y + 1) * sh).div_ceil(dh).clamp(y0 + 1, sh);
        for x in 0..dw {
            let x0 = x * sw / dw;
            let x1 = ((x + 1) * sw).div_ceil(dw).clamp(x0 + 1, sw);
            let mut acc = [0u32; 3];
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let i = (yy * sw + xx) * 3;
                    for (c, a) in acc.iter_mut().enumerate() {
                        *a += u32::from(img.pixels.get(i + c).copied().unwrap_or(0));
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            pixels.extend(acc.iter().map(|a| ((a + n / 2) / n) as u8));
        }
    }
    RgbImage::new(width, height, pixels)
}

/// Misura che entra in `max_w` x `max_h` mantenendo le proporzioni (mai ingrandita).
pub fn fit_size(width: u32, height: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    if width <= max_w && height <= max_h {
        return (width.max(1), height.max(1));
    }
    let k = (f64::from(max_w) / f64::from(width)).min(f64::from(max_h) / f64::from(height));
    (
        ((f64::from(width) * k).round() as u32).clamp(1, max_w.max(1)),
        ((f64::from(height) * k).round() as u32).clamp(1, max_h.max(1)),
    )
}

/// Rapporto segnale/rumore di picco fra due immagini della stessa misura, in dB.
pub fn psnr(a: &RgbImage, b: &RgbImage) -> Option<f64> {
    if a.width != b.width || a.height != b.height {
        return None;
    }
    let mse: f64 = a
        .pixels
        .iter()
        .zip(&b.pixels)
        .map(|(&x, &y)| {
            let d = f64::from(x) - f64::from(y);
            d * d
        })
        .sum::<f64>()
        / a.pixels.len() as f64;
    Some(if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (255.0 * 255.0 / mse).log10()
    })
}

/// Immagine di prova (sfumature e riquadri), per le prove e le catene sintetiche.
pub fn test_pattern(width: u32, height: u32) -> RgbImage {
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 3);
    for y in 0..height {
        for x in 0..width {
            let r = (x * 255 / width.max(1)) as u8;
            let g = (y * 255 / height.max(1)) as u8;
            let b = if ((x / 16) + (y / 16)) % 2 == 0 {
                200
            } else {
                40
            };
            pixels.extend_from_slice(&[r, g, b]);
        }
    }
    RgbImage {
        width,
        height,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jp2_avanti_e_indietro() {
        let img = test_pattern(96, 64);
        let jp2 = encode_jp2(&img, 12.0).unwrap();
        assert_eq!(&jp2[4..8], b"jP  ");
        assert!(jp2.len() < 96 * 64 * 3 / 6, "{} byte", jp2.len());
        let back = decode(&jp2).unwrap();
        assert_eq!((back.width, back.height), (96, 64));
        let p = psnr(&img, &back).unwrap();
        assert!(p > 28.0, "PSNR {p:.1} dB");
    }

    #[test]
    fn file_troncato_da_immagine_parziale() {
        let img = test_pattern(128, 96);
        let jp2 = encode_jp2(&img, 8.0).unwrap();
        let half = &jp2[..jp2.len() / 2];
        let back = decode(half).unwrap();
        assert_eq!((back.width, back.height), (128, 96));
        let p = psnr(&img, &back).unwrap();
        assert!(p > 18.0, "PSNR {p:.1} dB con meta' file");
    }

    #[test]
    fn ridimensionamento() {
        let img = test_pattern(100, 60);
        let small = resize(&img, 50, 30).unwrap();
        assert_eq!(small.pixels.len(), 50 * 30 * 3);
        // la media di 2x2 conserva il colore dei riquadri
        assert_eq!(small.pixels[2], img.pixels[2]);
        assert_eq!(fit_size(640, 480, 320, 320), (320, 240));
        assert_eq!(fit_size(100, 50, 320, 240), (100, 50));
        assert!(resize(&img, 0, 10).is_none());
    }

    #[test]
    fn dati_qualunque_non_fanno_danni() {
        assert!(decode(&[]).is_none());
        assert!(decode(&[0u8; 100]).is_none());
        let mut junk = encode_jp2(&test_pattern(32, 32), 10.0).unwrap();
        for (i, b) in junk.iter_mut().enumerate().skip(60) {
            *b ^= (i * 37) as u8;
        }
        let _ = decode(&junk);
    }
}
