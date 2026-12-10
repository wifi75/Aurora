# WSJT-X: arresto del Tx quando il DX risponde a un altro, e lo split (#182)

Verifica del 2026-12-10 sul sorgente WSJT-X 3.3.0-beta6 (`D:\MCP-Server\wsjtx-3.3.0-beta6\sorgenti`, l'ultimo con sorgente analizzato su questo PC).

## Cosa fa WSJT-X

- **Nessuna opzione** «Tx halt when called station replies to another»: nessuna stringa, nessuna chiave di configurazione (ricerca di `halt`, `another`, `ReplyOther` in `widgets/` e `Configuration`). L'opzione esiste solo in JTDX (`SeqHaltTxReplyOther`), che non e' il riferimento.
- L'arresto e' fisso, in `DecodedMessageReaction.cpp` (`planAutoSequence`, righe 874-888, motivo «reply from QSO partner appears directed to another caller»). Scatta solo se:
  - Auto Tx attivo, QSO nello stato `Replying` (o `Report` senza Tx1);
  - **non** Hound;
  - la risposta del DX a un altro cade entro `stop_tolerance` dalla **nostra frequenza Tx audio**;
  - il messaggio e' `<altro> <DX> ...` (non CQ, QRZ, DE).
- `stop_tolerance` (`widgets/mainwindow.cpp`): FT8, FT4, Q65, JT4, JT65, JT9, FST4 = **50 Hz** (riga 7602, `auto_sequence (decodedtext, 25, 50)`); JT9/MSK144 veloci = F Tol (riga 6101); un solo ramo (riga 3268) senza limite di distanza.
- **Nessun legame con lo split** (Rig Split / Fake It), con «Hold Tx Freq» o con altri interruttori: conta solo la distanza tra la nostra frequenza Tx e quella della risposta.

## Perche' sembra «legato allo split»

In un pile-up con split si chiama spostati dal DX: la sua risposta a un altro, sulla sua frequenza, cade quasi sempre a piu' di 50 Hz dalla nostra Tx, quindi WSJT-X non si ferma. Chiamando sulla frequenza del DX invece si ferma. E' un effetto della distanza, non di un interruttore.

## Aurora oggi

- `qso-native/src/sequencer.rs` (circa riga 1021): ferma se la risposta e' entro `guard_hz` (FT8 51 Hz, FT4 84 Hz: come WSJT-X) **oppure sempre** con la casella «Ferma il Tx se l'operatore che stai chiamando ha risposto a un altro» (`abandon_if_dx_answers_other`, accesa di fabbrica, come `SeqHaltTxReplyOther` di JTDX).
- Gia' dalla 0.11.354 (#113, richiesta dello stesso Pere): con **Split acceso e la radio davvero in split** (`engine-native/src/tx.rs`, `split_now = switch_on("split") && radio_split_active()`) non si ferma mai, ne' per la casella ne' per la distanza. Prova: `qso-native/tests/scenari.rs` (`dx_answers_someone_else_with_split_keeps_calling`).

## Conclusione

La richiesta di #182 e' gia' il comportamento di Aurora quando la radio e' in split via CAT; WSJT-X non ha questo collegamento. Nessuna modifica al codice. Se Pere vede ancora l'arresto, le cause probabili sono: radio non in split via CAT (solo l'interruttore Split acceso, `radio_split_active` falso) oppure la casella accesa senza split. Alternative possibili, da decidere col proprietario:

1. spegnere la casella: Aurora si comporta come WSJT-X (arresto solo entro ~50 Hz dalla nostra Tx);
2. opzione nuova, spenta di fabbrica, che con il solo interruttore Split (senza split della radio) salta l'arresto.
