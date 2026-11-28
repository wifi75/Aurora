//! L'orologio di Aurora: l'ora del PC piu' lo scarto misurato con NTP, quando l'opzione «Orologio interno corretto» e' accesa.
//!
//! Non tocca l'ora di Windows e non chiede l'amministratore: i periodi FT8/FT4 (e gli altri modi a periodi), la trasmissione, la
//! decodifica e gli orari dei QSO leggono l'ora da qui. Con l'opzione spenta lo scarto vale sempre zero e tutto resta come prima.
//!
//! Lo scarto ha due stadi: quello *atteso* (l'ultima misura buona, scritta dal servizio dell'orologio) e quello *applicato* (quello che
//! [`now_unix_ms`] somma davvero). L'atteso passa all'applicato solo con [`promote`], che il motore chiama fra un periodo e l'altro e che
//! non fa niente mentre una trasmissione e' pianificata o in corso ([`TxHold`]): mai un salto dell'ora a meta' messaggio.

use std::sync::atomic::{AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Oltre questo scarto (in piu' o in meno) Aurora non corregge da sola: l'orologio del PC va sistemato.
pub const LIMIT_MS: i64 = 5_000;
/// Una misura piu' vecchia di cosi' non vale piu': lo scarto torna a zero.
pub const MAX_AGE_MS: u64 = 30 * 60 * 1000;

/// Lo stato della correzione: lo scarto atteso, fino a quando vale, quello applicato, le trasmissioni che ne impediscono il cambio.
pub struct Correction {
    pending_ms: AtomicI64,
    /// Ora del PC (ms Unix) oltre la quale l'atteso non vale piu'; 0 = nessuna misura.
    pending_until_ms: AtomicU64,
    applied_ms: AtomicI64,
    holds: AtomicUsize,
}

impl Default for Correction {
    fn default() -> Self {
        Correction::new()
    }
}

impl Correction {
    pub const fn new() -> Correction {
        Correction { pending_ms: AtomicI64::new(0), pending_until_ms: AtomicU64::new(0), applied_ms: AtomicI64::new(0), holds: AtomicUsize::new(0) }
    }

    /// Una misura buona fatta all'ora del PC `measured_at_ms`: diventa lo scarto atteso. Fuori dal limite di ±5 s non si usa.
    pub fn set_measurement(&self, offset_ms: f64, measured_at_ms: u64) -> bool {
        if !offset_ms.is_finite() || offset_ms.abs() > LIMIT_MS as f64 {
            self.clear_pending();
            return false;
        }
        self.pending_ms.store(offset_ms.round() as i64, Ordering::SeqCst);
        self.pending_until_ms.store(measured_at_ms.saturating_add(MAX_AGE_MS).max(1), Ordering::SeqCst);
        true
    }

    /// Niente piu' scarto atteso (opzione spenta, misura fuori limite): al prossimo cambio fra i periodi si torna a zero.
    pub fn clear_pending(&self) {
        self.pending_ms.store(0, Ordering::SeqCst);
        self.pending_until_ms.store(0, Ordering::SeqCst);
    }

    /// L'ora di Windows e' appena stata spostata dello scarto: azzera tutto subito, cosi' l'ora di Aurora resta continua.
    pub fn reset(&self) {
        self.clear_pending();
        self.applied_ms.store(0, Ordering::SeqCst);
    }

    /// Lo scarto atteso all'ora del PC `raw_ms` (zero se la misura e' scaduta).
    pub fn pending_at(&self, raw_ms: u64) -> i64 {
        let until = self.pending_until_ms.load(Ordering::SeqCst);
        if until == 0 || raw_ms > until { 0 } else { self.pending_ms.load(Ordering::SeqCst) }
    }

    /// La misura c'era ma e' scaduta (piu' vecchia di 30 minuti).
    pub fn is_stale_at(&self, raw_ms: u64) -> bool {
        let until = self.pending_until_ms.load(Ordering::SeqCst);
        until != 0 && raw_ms > until
    }

    /// C'e' una misura (anche scaduta).
    pub fn has_measurement(&self) -> bool {
        self.pending_until_ms.load(Ordering::SeqCst) != 0
    }

    pub fn applied_ms(&self) -> i64 {
        self.applied_ms.load(Ordering::SeqCst)
    }

    /// Fra un periodo e l'altro: l'atteso diventa applicato, se nessuna trasmissione e' pianificata o in corso. Vale `true` se e' cambiato.
    pub fn promote_at(&self, raw_ms: u64) -> bool {
        if self.holds.load(Ordering::SeqCst) > 0 {
            return false;
        }
        let want = self.pending_at(raw_ms);
        self.applied_ms.swap(want, Ordering::SeqCst) != want
    }

    /// L'ora di Aurora corrispondente all'ora del PC `raw_ms`.
    pub fn correct(&self, raw_ms: u64) -> u64 {
        raw_ms.saturating_add_signed(self.applied_ms())
    }

    fn hold(&self) {
        self.holds.fetch_add(1, Ordering::SeqCst);
    }

    fn release(&self) {
        let _ = self.holds.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
    }
}

static CLOCK: Correction = Correction::new();

/// La correzione di tutto il programma.
pub fn global() -> &'static Correction {
    &CLOCK
}

/// L'ora del PC, senza correzione (ms Unix). Serve alle misure NTP, che non devono vedere lo scarto gia' applicato.
pub fn raw_unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// L'ora di Aurora (ms Unix): quella del PC piu' lo scarto applicato (zero con l'opzione spenta).
pub fn now_unix_ms() -> u64 {
    CLOCK.correct(raw_unix_ms())
}

/// L'ora di Aurora come durata dal 1970, con la precisione del PC.
pub fn now() -> Duration {
    apply_offset(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO), CLOCK.applied_ms())
}

/// Un'ora del PC spostata di offset_ms (in piu' o in meno).
pub fn apply_offset(raw: Duration, offset_ms: i64) -> Duration {
    if offset_ms >= 0 { raw.saturating_add(Duration::from_millis(offset_ms as u64)) } else { raw.saturating_sub(Duration::from_millis(offset_ms.unsigned_abs())) }
}

/// Un istante dell'orologio del PC (ms Unix) portato sull'ora di Aurora.
pub fn correct(raw_ms: u64) -> u64 {
    CLOCK.correct(raw_ms)
}

/// Fra un periodo e l'altro: applica lo scarto atteso (se nessuna trasmissione e' pianificata o in corso).
pub fn promote() -> bool {
    CLOCK.promote_at(raw_unix_ms())
}

/// Finche' esiste, lo scarto applicato non cambia: si tiene dalla pianificazione di una trasmissione fino alla sua fine.
pub struct TxHold(());

impl TxHold {
    pub fn new() -> TxHold {
        CLOCK.hold();
        TxHold(())
    }
}

impl Default for TxHold {
    fn default() -> Self {
        TxHold::new()
    }
}

impl Drop for TxHold {
    fn drop(&mut self) {
        CLOCK.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 1_700_000_000_000;

    #[test]
    fn at_zero_nothing_changes() {
        let c = Correction::new();
        assert_eq!(c.correct(T0), T0);
        assert!(!c.promote_at(T0));
        assert_eq!(c.correct(T0 + 123), T0 + 123);
    }

    #[test]
    fn the_offset_applies_only_after_promote() {
        let c = Correction::new();
        assert!(c.set_measurement(1049.4, T0));
        assert_eq!(c.correct(T0), T0, "fino al cambio fra i periodi resta lo scarto di prima");
        assert!(c.promote_at(T0 + 10));
        assert_eq!(c.correct(T0), T0 + 1049);
        assert!(c.set_measurement(-300.0, T0 + 20));
        assert!(c.promote_at(T0 + 30));
        assert_eq!(c.correct(T0), T0 - 300);
    }

    #[test]
    fn beyond_five_seconds_it_is_not_used() {
        let c = Correction::new();
        assert!(c.set_measurement(5000.0, T0));
        assert!(!c.set_measurement(5001.0, T0));
        c.promote_at(T0);
        assert_eq!(c.applied_ms(), 0);
        assert!(!c.set_measurement(-7000.0, T0));
        assert!(!c.set_measurement(f64::NAN, T0));
    }

    #[test]
    fn an_old_measurement_falls_back_to_zero() {
        let c = Correction::new();
        c.set_measurement(800.0, T0);
        assert!(c.promote_at(T0 + MAX_AGE_MS));
        assert_eq!(c.applied_ms(), 800, "30 minuti esatti: vale ancora");
        assert!(!c.is_stale_at(T0 + MAX_AGE_MS));
        assert!(c.is_stale_at(T0 + MAX_AGE_MS + 1));
        assert!(c.promote_at(T0 + MAX_AGE_MS + 1));
        assert_eq!(c.applied_ms(), 0);
    }

    #[test]
    fn a_planned_transmission_blocks_the_change() {
        let c = Correction::new();
        c.set_measurement(600.0, T0);
        c.hold();
        assert!(!c.promote_at(T0));
        assert_eq!(c.applied_ms(), 0, "durante la trasmissione l'ora non salta");
        c.release();
        assert!(c.promote_at(T0));
        assert_eq!(c.applied_ms(), 600);
        c.release();
        c.hold();
        c.release();
        assert!(!c.promote_at(T0), "un rilascio di troppo non lascia il contatore storto");
    }

    #[test]
    fn reset_after_correcting_windows_is_immediate() {
        let c = Correction::new();
        c.set_measurement(900.0, T0);
        c.promote_at(T0);
        c.reset();
        assert_eq!(c.applied_ms(), 0);
        assert_eq!(c.pending_at(T0), 0);
    }
}
