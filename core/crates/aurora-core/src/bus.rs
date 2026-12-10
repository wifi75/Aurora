use std::sync::{Arc, Mutex};

use tokio::sync::{broadcast, mpsc};

use crate::{Command, Event, SpectrumRow};

struct Inner {
    events: broadcast::Sender<Event>,
    spectrum: broadcast::Sender<SpectrumRow>,
    cmd_tx: mpsc::Sender<Command>,
    cmd_rx: Mutex<Option<mpsc::Receiver<Command>>>,
}

/// Punto di incontro tra motore e consumatori; si clona a basso costo.
#[derive(Clone)]
pub struct Bus {
    inner: Arc<Inner>,
}

/// Righe della cascata tenute nell'anello del canale. In tokio un valore del `broadcast` si libera appena tutti i ricevitori l'hanno
/// letto: con client veloci l'anello resta quasi vuoto. Il tetto conta solo con un client lento o bloccato, che lascia indietro righe non
/// lette: 512 righe da 6827 canali (15 al secondo) sono 34 s di cascata, circa 3,5 MB al massimo (con 4096 erano circa 28 MB); un client
/// WebSocket fermo viene comunque chiuso dopo 5 s (`remote-api`, `ws.rs`).
pub const SPECTRUM_CAPACITY: usize = 512;

impl Bus {
    pub fn new(capacity: usize) -> Bus {
        let (events, _) = broadcast::channel(capacity);
        let (spectrum, _) = broadcast::channel(capacity.clamp(1, SPECTRUM_CAPACITY));
        let (cmd_tx, cmd_rx) = mpsc::channel(capacity);
        Bus { inner: Arc::new(Inner { events, spectrum, cmd_tx, cmd_rx: Mutex::new(Some(cmd_rx)) }) }
    }

    pub fn events(&self) -> broadcast::Sender<Event> {
        self.inner.events.clone()
    }

    pub fn spectrum(&self) -> broadcast::Sender<SpectrumRow> {
        self.inner.spectrum.clone()
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<Event> {
        self.inner.events.subscribe()
    }

    pub fn subscribe_spectrum(&self) -> broadcast::Receiver<SpectrumRow> {
        self.inner.spectrum.subscribe()
    }

    pub fn commands(&self) -> mpsc::Sender<Command> {
        self.inner.cmd_tx.clone()
    }

    /// Il ricevitore dei comandi e' uno solo: lo prende il motore, una volta.
    pub fn take_command_rx(&self) -> Option<mpsc::Receiver<Command>> {
        self.inner.cmd_rx.lock().ok().and_then(|mut g| g.take())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spectrum_ring_keeps_at_most_spectrum_capacity_rows() {
        let bus = Bus::new(4096);
        let mut rx = bus.subscribe_spectrum();
        let tx = bus.spectrum();
        for seq in 0..(SPECTRUM_CAPACITY as u64 + 10) {
            let _ = tx.send(SpectrumRow { seq, f_min_hz: 0, f_max_hz: 6000, bins: vec![0; 8] });
        }
        // le righe oltre l'anello sono perse: il ricevitore lo sa e riparte dalla piu' vecchia rimasta
        assert!(matches!(rx.try_recv(), Err(broadcast::error::TryRecvError::Lagged(10))));
        assert_eq!(rx.try_recv().map(|r| r.seq).ok(), Some(10));
    }

    #[test]
    fn the_event_ring_keeps_the_requested_capacity() {
        let bus = Bus::new(4096);
        let mut rx = bus.subscribe_events();
        let tx = bus.events();
        for _ in 0..4096 {
            let _ = tx.send(Event::Notice { id: String::new(), detail: String::new() });
        }
        assert!(rx.try_recv().is_ok());
    }
}
