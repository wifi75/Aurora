//! Audio ricevuto verso il telefono (`/api/v1/audio/rx`): solo ascolto, solo dalla rete di casa, spento finche' nessuno lo chiede.
//!
//! Il passaggio dell'audio del programma (`aurora-audio-tap`) chiama [`RxAudio::feed`] con ogni blocco della scheda. Senza ascoltatori la
//! funzione esce subito (un confronto atomico): il motore non fa lavoro in piu'. Con almeno un ascoltatore il blocco si porta a 8 kHz mono
//! (filtro passa basso e interpolazione lineare, a flusso), si converte in interi a 16 bit e si spedisce in pacchetti di 100 ms su un canale
//! `broadcast` corto: un ascoltatore lento perde i pacchetti vecchi (`Lagged`) e riparte dai nuovi, la memoria non cresce mai.

use std::f64::consts::{PI, TAU};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use auth::DeviceId;
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        ConnectInfo, State,
    },
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use tokio::sync::broadcast::{self, error::RecvError};

use crate::{routes::Authed, AppState};

/// Frequenza dei campioni spediti.
pub const OUT_RATE: u32 = 8_000;
/// Campioni per pacchetto (100 ms).
pub const PACKET_SAMPLES: usize = 800;
/// Pacchetti tenuti per chi resta indietro (0,4 s; potenza di due, come vuole `broadcast`): oltre si buttano i piu' vecchi.
const QUEUE_PACKETS: usize = 4;
/// Ascoltatori contemporanei al massimo.
pub const MAX_LISTENERS: usize = 2;
const TAPS: usize = 63;
const SEND_TIMEOUT: Duration = Duration::from_secs(5);
const REVOCATION_CHECK: Duration = Duration::from_secs(1);

/// Da una frequenza qualsiasi a [`OUT_RATE`]: passa basso (Blackman, 63 coefficienti) e interpolazione lineare, con lo stato tra un blocco e
/// l'altro (nessun clic ai bordi dei pacchetti).
pub struct Resampler {
    in_rate: u32,
    taps: Vec<f32>,
    buf: Vec<f32>,
    next: f64,
}

impl Resampler {
    pub fn new(in_rate: u32) -> Resampler {
        let in_rate = in_rate.max(1);
        let fc = (0.45 * f64::from(OUT_RATE) / f64::from(in_rate)).min(0.5);
        let mid = (TAPS - 1) as f64 / 2.0;
        let mut taps: Vec<f64> = (0..TAPS)
            .map(|i| {
                let x = i as f64 - mid;
                let sinc = if x == 0.0 { 2.0 * fc } else { (TAU * fc * x).sin() / (PI * x) };
                let n = (TAPS - 1) as f64;
                sinc * (0.42 - 0.5 * (TAU * i as f64 / n).cos() + 0.08 * (2.0 * TAU * i as f64 / n).cos())
            })
            .collect();
        let sum: f64 = taps.iter().sum();
        if sum.abs() > f64::EPSILON {
            for t in &mut taps {
                *t /= sum;
            }
        }
        Resampler { in_rate, taps: taps.into_iter().map(|t| t as f32).collect(), buf: vec![0.0; TAPS - 1], next: 0.0 }
    }

    pub fn in_rate(&self) -> u32 {
        self.in_rate
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.in_rate == OUT_RATE {
            out.extend_from_slice(input);
            return;
        }
        self.buf.extend_from_slice(input);
        let flen = self.buf.len() - (TAPS - 1);
        let step = f64::from(self.in_rate) / f64::from(OUT_RATE);
        while self.next + 1.0 < flen as f64 {
            let i = self.next.floor() as usize;
            let frac = (self.next - i as f64) as f32;
            out.push(self.fir(i) * (1.0 - frac) + self.fir(i + 1) * frac);
            self.next += step;
        }
        let drop = (self.next.floor() as usize).min(flen);
        self.buf.drain(..drop);
        self.next -= drop as f64;
    }

    fn fir(&self, j: usize) -> f32 {
        self.taps.iter().zip(&self.buf[j..j + TAPS]).map(|(t, h)| t * h).sum()
    }
}

/// Da virgola mobile (-1..1) a 16 bit con segno, piccolo endian.
pub fn to_pcm16(samples: &[f32], out: &mut Vec<u8>) {
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
}

struct Work {
    resampler: Option<Resampler>,
    pending: Vec<f32>,
    scratch: Vec<f32>,
}

/// Il flusso dell'audio ricevuto, condiviso tra il passaggio dell'audio e le connessioni dei telefoni.
pub struct RxAudio {
    tx: broadcast::Sender<Arc<[u8]>>,
    listeners: AtomicUsize,
    work: Mutex<Work>,
}

impl Default for RxAudio {
    fn default() -> Self {
        RxAudio::new()
    }
}

impl RxAudio {
    pub fn new() -> RxAudio {
        let (tx, _) = broadcast::channel(QUEUE_PACKETS);
        RxAudio { tx, listeners: AtomicUsize::new(0), work: Mutex::new(Work { resampler: None, pending: Vec::new(), scratch: Vec::new() }) }
    }

    /// Ascoltatori collegati adesso.
    pub fn listeners(&self) -> usize {
        self.listeners.load(Ordering::SeqCst)
    }

    /// Prende un posto d'ascolto, se ce n'e' uno libero; si libera quando il segnaposto se ne va.
    pub fn try_listen(self: &Arc<Self>) -> Option<ListenerSlot> {
        self.listeners
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| (n < MAX_LISTENERS).then_some(n + 1))
            .ok()
            .map(|_| ListenerSlot { audio: Arc::clone(self), rx: self.tx.subscribe() })
    }

    /// Un blocco della scheda (mono, `rate` Hz). Senza ascoltatori non fa niente.
    pub fn feed(&self, rate: u32, samples: &[f32]) {
        let mut work = self.work.lock().unwrap_or_else(|p| p.into_inner());
        if self.listeners() == 0 {
            if work.resampler.is_some() {
                *work = Work { resampler: None, pending: Vec::new(), scratch: Vec::new() };
            }
            return;
        }
        let Work { resampler, pending, scratch } = &mut *work;
        let resampler = match resampler {
            Some(r) if r.in_rate() == rate => r,
            slot => slot.insert(Resampler::new(rate)),
        };
        scratch.clear();
        resampler.process(samples, scratch);
        pending.extend_from_slice(scratch);
        while pending.len() >= PACKET_SAMPLES {
            let mut bytes = Vec::with_capacity(PACKET_SAMPLES * 2);
            to_pcm16(&pending[..PACKET_SAMPLES], &mut bytes);
            pending.drain(..PACKET_SAMPLES);
            // nessun ricevitore (appena andato via): il pacchetto si butta
            let _ = self.tx.send(Arc::from(bytes));
        }
    }
}

/// Un posto d'ascolto occupato: il ricevitore dei pacchetti e, alla fine, il posto che torna libero.
pub struct ListenerSlot {
    audio: Arc<RxAudio>,
    rx: broadcast::Receiver<Arc<[u8]>>,
}

impl Drop for ListenerSlot {
    fn drop(&mut self) {
        self.audio.listeners.fetch_sub(1, Ordering::SeqCst);
    }
}

#[utoipa::path(get, path = "/api/v1/audio/rx", responses((status = 101, description = "WebSocket: audio ricevuto, PCM 16 bit mono a 8 kHz, pacchetti binari di 100 ms"), (status = 401, description = "Non autenticato"), (status = 403, description = "Non dalla rete di casa"), (status = 429, description = "Troppi ascoltatori")))]
pub async fn audio_rx(
    State(state): State<AppState>,
    Authed(device): Authed,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    // solo sulla rete di casa: mai attraverso un proxy o un tunnel
    if !crate::routes::is_home_network(peer.ip()) || crate::routes::is_proxied(&headers) {
        return (StatusCode::FORBIDDEN, "lan only").into_response();
    }
    let Some(slot) = state.rx_audio.try_listen() else {
        return (StatusCode::TOO_MANY_REQUESTS, "too many listeners").into_response();
    };
    ws.on_upgrade(move |socket| run(socket, state, device, slot))
}

async fn send(socket: &mut WebSocket, message: Message) -> bool {
    matches!(tokio::time::timeout(SEND_TIMEOUT, socket.send(message)).await, Ok(Ok(())))
}

async fn run(mut socket: WebSocket, state: AppState, device: DeviceId, mut slot: ListenerSlot) {
    let mut stop = state.subscribe_shutdown();
    let mut check = tokio::time::interval(REVOCATION_CHECK);
    if *stop.borrow() {
        return;
    }
    let hello = format!("{{\"rate\":{OUT_RATE},\"format\":\"s16le\"}}");
    if !send(&mut socket, Message::Text(hello.into())).await {
        return;
    }
    loop {
        tokio::select! {
            received = slot.rx.recv() => match received {
                Ok(packet) => if !send(&mut socket, Message::Binary(packet.to_vec().into())).await { return; },
                // in ritardo: i pacchetti vecchi sono gia' buttati, si va avanti dai nuovi
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return,
            },
            incoming = socket.recv() => match incoming {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return,
                Some(Ok(_)) => {}
            },
            _ = stop.changed() => {
                let _ = socket.send(Message::Close(None)).await;
                return;
            }
            _ = check.tick() => {
                if !crate::ws::still_valid(&state, device) {
                    let _ = socket.send(Message::Close(None)).await;
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f32, n: usize, start: usize) -> Vec<f32> {
        (start..start + n).map(|i| 0.5 * (TAU as f32 * hz * i as f32 / rate as f32).sin()).collect()
    }

    #[test]
    fn senza_ascoltatori_non_lavora() {
        let audio = Arc::new(RxAudio::new());
        let mut rx = audio.tx.subscribe();
        audio.feed(48_000, &tone(48_000, 1000.0, 48_000, 0));
        assert!(rx.try_recv().is_err(), "nessun pacchetto senza ascoltatori");
        assert!(audio.work.lock().map(|w| w.resampler.is_none()).unwrap_or(false));
    }

    #[test]
    fn con_un_ascoltatore_arrivano_pacchetti_da_100_ms() {
        let audio = Arc::new(RxAudio::new());
        let Some(mut slot) = audio.try_listen() else { panic!("posto libero") };
        audio.feed(48_000, &tone(48_000, 1000.0, 4_800, 0));
        let packet = slot.rx.try_recv().expect("un pacchetto");
        assert_eq!(packet.len(), PACKET_SAMPLES * 2);
    }

    #[test]
    fn il_cliente_lento_perde_i_vecchi_e_la_coda_non_cresce() {
        let audio = Arc::new(RxAudio::new());
        let Some(mut slot) = audio.try_listen() else { panic!("posto libero") };
        // 3 secondi in blocchi da 10 ms senza leggere
        for k in 0..300 {
            audio.feed(48_000, &tone(48_000, 1000.0, 480, k * 480));
        }
        assert_eq!(audio.tx.len(), QUEUE_PACKETS, "in coda solo gli ultimi pacchetti");
        assert!(matches!(slot.rx.try_recv(), Err(broadcast::error::TryRecvError::Lagged(_))));
        let mut left = 0;
        while slot.rx.try_recv().is_ok() {
            left += 1;
        }
        assert_eq!(left, QUEUE_PACKETS);
    }

    #[test]
    fn ascoltatori_al_massimo_e_posto_liberato() {
        let audio = Arc::new(RxAudio::new());
        let a = audio.try_listen();
        let b = audio.try_listen();
        assert!(a.is_some() && b.is_some());
        assert!(audio.try_listen().is_none(), "oltre il massimo si rifiuta");
        drop(a);
        assert_eq!(audio.listeners(), 1);
        assert!(audio.try_listen().is_some());
        drop(b);
    }

    #[test]
    fn ricampiona_a_8_khz_senza_perdere_il_tono() {
        for rate in [44_100u32, 48_000, 12_000] {
            let mut r = Resampler::new(rate);
            let mut out = Vec::new();
            // a blocchi irregolari: lo stato passa da un blocco all'altro
            let input = tone(rate, 1000.0, rate as usize, 0);
            for piece in input.chunks(333) {
                r.process(piece, &mut out);
            }
            let expected = OUT_RATE as usize;
            assert!(out.len().abs_diff(expected) < 40, "{rate}: {} campioni", out.len());
            // ampiezza conservata entro il 10% (dopo l'avvio del filtro; l'interpolazione lineare toglie qualcosa a 12 kHz)
            let peak = out[100..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!((peak - 0.5).abs() < 0.05, "{rate}: picco {peak}");
            // continuita': nessun salto tra un campione e l'altro oltre quello del tono
            let max_step = out[100..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
            assert!(max_step < 0.45, "{rate}: salto {max_step}");
        }
    }

    #[test]
    fn taglia_sopra_la_meta_della_nuova_frequenza() {
        let mut r = Resampler::new(48_000);
        let mut out = Vec::new();
        r.process(&tone(48_000, 7_000.0, 48_000, 0), &mut out);
        let peak = out[100..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak < 0.05, "7 kHz deve sparire, picco {peak}");
    }

    #[test]
    fn pcm16_satura_e_arrotonda() {
        let mut out = Vec::new();
        to_pcm16(&[0.0, 1.0, -1.0, 2.0, -2.0], &mut out);
        let v: Vec<i16> = out.chunks(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
        assert_eq!(v, vec![0, 32767, -32767, 32767, -32767]);
    }
}
