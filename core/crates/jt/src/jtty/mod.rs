//! Modo JTTY di WSJT-X 3.3.0 (GPL 3): tastiera a tastiera in 4-GFSK a 31,25 baud, trame da 1,888 s. Vedi `docs/analisi-jtty.md`.
//!
//! - [`source`]: gli atomi di 34 bit di una trama (nominativi, scambi tipizzati, testo a cinque caratteri);
//! - [`pack`]: il testo di un messaggio in meno trame possibili (profili di scambio);
//! - [`fec`]: CRC a 12 bit, codice tail-biting e toni di una trama, decodifica a lista;
//! - [`rx`]: ricezione (sincronismo, correlazioni, decodifica);
//! - [`wave`]: onda 4-GFSK di una sequenza di trame.

pub mod fec;
pub mod pack;
pub mod rx;
pub mod source;
pub mod wave;
