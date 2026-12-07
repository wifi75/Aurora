//! Prova del ricevitore a flusso su una registrazione WAV (mono o stereo, 16 bit PCM, frequenza
//! qualunque: si ricampiona a 48 kHz). Uso:
//!
//! `cargo run -j 2 --release -p mode-dsstv --example prova_wav -- <file.wav> <cartella_uscita>`
//!
//! Stampa lo stato ogni secondo di audio e scrive nella cartella d'uscita i file ricevuti e
//! l'immagine (PPM). La cartella d'uscita deve stare fuori dal repository.

use std::fs;
use std::path::Path;

use mode_dsstv::resample::Resampler;
use mode_dsstv::stream::StreamReceiver;

fn read_wav(path: &Path) -> Result<(usize, Vec<f32>), String> {
    let b = fs::read(path).map_err(|e| e.to_string())?;
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("non e' un WAV".into());
    }
    let mut pos = 12;
    let (mut rate, mut ch, mut bits) = (0usize, 0usize, 0usize);
    while pos + 8 <= b.len() {
        let id = &b[pos..pos + 4];
        let len = u32::from_le_bytes([b[pos + 4], b[pos + 5], b[pos + 6], b[pos + 7]]) as usize;
        let body = pos + 8;
        if id == b"fmt " && body + 16 <= b.len() {
            ch = u16::from_le_bytes([b[body + 2], b[body + 3]]) as usize;
            rate = u32::from_le_bytes([b[body + 4], b[body + 5], b[body + 6], b[body + 7]]) as usize;
            bits = u16::from_le_bytes([b[body + 14], b[body + 15]]) as usize;
        } else if id == b"data" {
            if bits != 16 || ch == 0 {
                return Err(format!("formato non gestito: {bits} bit, {ch} canali"));
            }
            let end = (body + len).min(b.len());
            let s: Vec<f32> = b[body..end]
                .chunks_exact(2 * ch)
                .map(|f| f32::from(i16::from_le_bytes([f[0], f[1]])) / 32768.0)
                .collect();
            return Ok((rate, s));
        }
        pos = body + len + (len & 1);
    }
    Err("manca il blocco data".into())
}

fn write_ppm(path: &Path, img: &mode_dsstv::image::RgbImage) -> Result<(), String> {
    let mut out = format!("P6\n{} {}\n255\n", img.width, img.height).into_bytes();
    out.extend_from_slice(&img.pixels);
    fs::write(path, out).map_err(|e| e.to_string())
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        return Err("uso: prova_wav <file.wav> <cartella_uscita>".into());
    }
    let (rate, audio) = read_wav(Path::new(&args[1]))?;
    let outdir = Path::new(&args[2]);
    fs::create_dir_all(outdir).map_err(|e| e.to_string())?;
    let mut rs = Resampler::new(rate, 48_000).ok_or("frequenza nulla")?;
    let mut rx = StreamReceiver::new();
    println!("{}: {} Hz, {:.1} s", args[1], rate, audio.len() as f64 / rate as f64);
    let mut last = String::new();
    for (sec, chunk) in audio.chunks(rate).enumerate() {
        let a48 = rs.push(chunk);
        rx.push(&a48);
        let s = rx.status();
        let obj = s.object.as_ref().map(|o| {
            format!(
                "tid {} {:?} {}/{:?} mancano {}",
                o.transport_id,
                o.name,
                o.received,
                o.total,
                o.missing.len()
            )
        });
        let line = format!(
            "lock {} modo {:?} occ {:?} call {:?} df {:.1} Hz ppm {:.1} ok {} bad {} acq {} {:?}",
            s.locked,
            s.mode,
            s.occupancy,
            s.callsign.as_ref().map(|_| "presente"),
            s.freq_offset_hz,
            s.clock_ppm,
            s.packets_ok,
            s.packets_bad,
            s.acquisitions,
            obj
        );
        if line != last {
            println!("{sec:4} s  {line}");
            last = line;
        }
        for f in rx.take_files() {
            let safe: String = f
                .name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '_' })
                .collect();
            let p = outdir.join(format!("{}_{}", f.transport_id, safe));
            fs::write(&p, &f.data).map_err(|e| e.to_string())?;
            println!("      file completo: {} ({} byte)", p.display(), f.data.len());
        }
    }
    if let Some(img) = rx.image() {
        let p = outdir.join("immagine.ppm");
        write_ppm(&p, &img)?;
        println!("immagine {}x{} in {}", img.width, img.height, p.display());
    } else {
        println!("nessuna immagine");
    }
    Ok(())
}
