//! «Non decodificare a radio scollegata» (voce `NoDecodeWithoutRadio`, spenta di fabbrica): con la radio spenta ma la scheda audio ancora
//! accesa (lo USB Audio CODEC della radio) il rumore produce ogni tanto un falso messaggio. Con l'opzione accesa, un CAT configurato (non
//! «Nessuna») e scollegato senza interruzioni da almeno due periodi, i periodi non si decodificano; alla riconnessione si riparte subito.
//!
//! Tocca solo la decodifica: trasmissione, sequenza dei QSO, cascata e spettro restano come sono, e alla radio non si scrive niente.
//! Lo stato del CAT lo porta qui il programma (`aurora`), che lo legge dal gestore del CAT; il motore non lo chiede alla radio.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Lo stato del CAT visto dal motore e l'esito dell'ultima decisione (per l'indicazione all'operatore).
#[derive(Debug, Default)]
pub struct RadioGate {
    /// Un CAT e' configurato (sistema diverso da «Nessuna»).
    configured: AtomicBool,
    /// Da quando (ms dal 1970) il CAT risulta scollegato senza interruzioni; 0 = collegato (o mai visto scollegato).
    down_since_ms: AtomicU64,
    /// L'ultima decisione: i periodi non si stanno decodificando perche' la radio non e' collegata.
    paused: AtomicBool,
}

/// La decisione, senza stato: si salta la decodifica solo con l'opzione accesa, un CAT configurato e scollegato da almeno due periodi
/// (isteresi: un errore passeggero di lettura non ferma niente). `down_since_ms` 0 = collegato.
pub fn should_skip(option_on: bool, cat_configured: bool, down_since_ms: u64, now_ms: u64, period_ms: u64) -> bool {
    option_on && cat_configured && down_since_ms > 0 && now_ms.saturating_sub(down_since_ms) >= period_ms.saturating_mul(2)
}

impl RadioGate {
    /// Una lettura del CAT: `configured` falso con il sistema «Nessuna»; `connected` vero solo con il collegamento riuscito.
    pub fn observe(&self, configured: bool, connected: bool, now_ms: u64) {
        self.configured.store(configured, Ordering::Relaxed);
        if !configured || connected {
            self.down_since_ms.store(0, Ordering::Relaxed);
        } else {
            // si tiene il primo istante della caduta: le letture che seguono non lo spostano
            let _ = self.down_since_ms.compare_exchange(0, now_ms.max(1), Ordering::Relaxed, Ordering::Relaxed);
        }
    }

    /// Decide per il periodo che sta per decodificarsi e ricorda l'esito per l'indicazione all'operatore.
    pub fn decide(&self, option_on: bool, now_ms: u64, period_ms: u64) -> bool {
        let skip = should_skip(option_on, self.configured.load(Ordering::Relaxed), self.down_since_ms.load(Ordering::Relaxed), now_ms, period_ms);
        self.paused.store(skip, Ordering::Relaxed);
        skip
    }

    /// L'esito dell'ultima decisione, cosi' com'e' (per scrivere nel registro i cambi).
    pub fn last_decision(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    /// Se la decodifica e' ferma per la radio scollegata (lo stato lo mostra nell'interfaccia). Con l'opzione spenta o la radio tornata vale
    /// falso dalla decisione successiva; senza CAT configurato vale falso subito.
    pub fn paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed) && self.configured.load(Ordering::Relaxed) && self.down_since_ms.load(Ordering::Relaxed) > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FT8: u64 = 15_000;

    #[test]
    fn option_off_always_decodes() {
        assert!(!should_skip(false, true, 1_000, 1_000 + 10 * FT8, FT8));
        let gate = RadioGate::default();
        gate.observe(true, false, 1_000);
        assert!(!gate.decide(false, 1_000 + 10 * FT8, FT8));
        assert!(!gate.paused());
    }

    #[test]
    fn without_a_configured_cat_it_decodes() {
        let gate = RadioGate::default();
        gate.observe(false, false, 1_000);
        assert!(!gate.decide(true, 1_000 + 10 * FT8, FT8));
        assert!(!should_skip(true, false, 1_000, 1_000 + 10 * FT8, FT8));
    }

    #[test]
    fn a_short_drop_does_not_stop_decoding() {
        let gate = RadioGate::default();
        gate.observe(true, false, 100_000);
        // un periodo e mezzo dopo: ancora si decodifica
        assert!(!gate.decide(true, 100_000 + FT8 + FT8 / 2, FT8));
        // le letture seguenti non spostano l'inizio della caduta
        gate.observe(true, false, 110_000);
        assert!(gate.decide(true, 100_000 + 2 * FT8, FT8));
        assert!(gate.paused());
    }

    #[test]
    fn reconnecting_resumes_at_once() {
        let gate = RadioGate::default();
        gate.observe(true, false, 100_000);
        assert!(gate.decide(true, 100_000 + 3 * FT8, FT8));
        gate.observe(true, true, 100_000 + 3 * FT8 + 1);
        assert!(!gate.paused());
        assert!(!gate.decide(true, 100_000 + 3 * FT8 + 2, FT8));
        // una nuova caduta riparte da zero con l'isteresi
        gate.observe(true, false, 200_000);
        assert!(!gate.decide(true, 200_000 + FT8, FT8));
    }

    #[test]
    fn the_hysteresis_follows_the_period_of_the_mode() {
        // JT65: periodi da un minuto, due minuti di caduta prima di fermarsi
        assert!(!should_skip(true, true, 1, 1 + 119_999, 60_000));
        assert!(should_skip(true, true, 1, 1 + 120_000, 60_000));
    }
}
