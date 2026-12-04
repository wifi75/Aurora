//! Modo JTTY di WSJT-X 3.3.0 (GPL 3): tastiera a tastiera in 4-GFSK a 31,25 baud, trame da 1,888 s. Vedi `docs/analisi-jtty.md`.
//!
//! - [`pack`]: il testo di un messaggio in meno trame possibili (profili di scambio);
//! - [`source`]: gli atomi di 34 bit di una trama (nominativi, scambi tipizzati, testo a cinque caratteri).

pub mod pack;
pub mod source;
