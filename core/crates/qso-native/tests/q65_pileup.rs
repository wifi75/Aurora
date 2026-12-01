//! «Q65 Pileup» per l'EME (attivita' di WSJT-X 3.3: `genStdMsgs` in `widgets/mainwindow.cpp` riga 10119, Tx1 spento alla 8473, CQ senza
//! parola alla 9968; avanzamento in `DecodedMessageReaction.cpp` riga 606): scambio col locatore a 4 caratteri senza rapporto, Tx4 RRR,
//! Tx5 73. Si prova in Q65-60A, nei due ruoli: chi chiama il DX e chi chiama CQ.
//!
//! Il periodo di Q65 e' uno solo per programma: queste prove stanno in un file a parte e lo impostano tutte a 60 s.

use qso_native::*;

fn seq() -> Sequencer {
    qso_native::slot::set_q65(60, 0);
    let mut s = Sequencer::new(Mode::Q65, Station::new("IU3ABC", "IO91wm"), Options::default()).expect("stazione valida");
    let mut c = ContestSeq::new(Activity::Q65Pileup);
    // la chiusura RRR viene dal file di regole (`chiusura = "RRR"`)
    c.rrr = true;
    s.set_contest(Some(c));
    s
}

/// Inizio del periodo `slot` di Q65-60 (in secondi), piu' un soffio.
fn at(slot: u64) -> f64 {
    slot as f64 * 60.0 + 0.4
}

/// Le decodifiche del periodo `slot`, pronte verso la fine del periodo.
fn rx(s: &mut Sequencer, slot: u64, text: &str) {
    s.on_decodes_at(Slot(slot), &[Decoded::new(text, -24, 1000)], Some(at(slot) + 50.0));
}

fn logged(events: &[Event]) -> Vec<QsoRecord> {
    events.iter().filter_map(|e| if let Event::QsoComplete(r) = e { Some(r.clone()) } else { None }).collect()
}

/// Chi chiama il DX: Tx2 col locatore; il DX manda «R + locatore» e si risponde RRR; al suo 73 il QSO va a log con gli scambi, e la
/// trasmissione si ferma (niente CQ automatico come nelle gare).
#[test]
fn chiamando_il_dx_r_locatore_rrr_73() {
    let mut s = seq();
    assert!(s.options().skip_tx1, "si parte da Tx2 (Tx1 spento come in WSJT-X)");
    assert!(s.options().use_rrr, "Tx4 = RRR");
    s.reply_to(Slot(10), &Decoded::new("CQ K1ABC EM12", -24, 1000)).expect("risposta");
    let tx = s.next_tx(Slot(11), at(11)).expect("Tx2");
    assert_eq!((tx.n, tx.text.as_str()), (2, "K1ABC IU3ABC IO91"));
    rx(&mut s, 12, "IU3ABC K1ABC R EM12");
    let tx = s.next_tx(Slot(13), at(13)).expect("Tx4");
    assert_eq!((tx.n, tx.text.as_str()), (4, "K1ABC IU3ABC RRR"));
    assert!(logged(&s.drain_events()).is_empty(), "RRR non mette a log (come WSJT-X)");
    rx(&mut s, 14, "IU3ABC K1ABC 73");
    let mut events = s.drain_events();
    let mut cq = false;
    for slot in [15u64, 17, 19] {
        if let Some(tx) = s.next_tx(Slot(slot), at(slot)) {
            cq |= tx.text.starts_with("CQ ");
        }
        s.on_decodes_at(Slot(slot + 1), &[], Some(at(slot + 1) + 50.0));
        events.extend(s.drain_events());
    }
    let q = logged(&events);
    assert_eq!(q.len(), 1, "{events:?}");
    assert_eq!((q[0].call.as_str(), q[0].grid.as_str()), ("K1ABC", "EM12"));
    assert_eq!((q[0].exch_sent.as_str(), q[0].exch_rcvd.as_str()), ("IO91", "EM12"));
    assert_eq!(q[0].mode, Mode::Q65);
    assert!(!cq, "dopo il QSO EME non parte il CQ da solo");
    assert!(events.iter().any(|e| matches!(e, Event::Stopped(_))), "la trasmissione si ferma come nei QSO normali: {events:?}");
}

/// Chi chiama il DX e riceve il suo locatore: Tx3 «R + locatore»; al suo RRR manda 73 (Tx5) e il QSO va a log.
#[test]
fn chiamando_il_dx_locatore_r_locatore_rrr() {
    let mut s = seq();
    s.reply_to(Slot(10), &Decoded::new("CQ K1ABC EM12", -24, 1000)).expect("risposta");
    assert_eq!(s.next_tx(Slot(11), at(11)).expect("Tx2").text, "K1ABC IU3ABC IO91");
    rx(&mut s, 12, "IU3ABC K1ABC EM12");
    let tx = s.next_tx(Slot(13), at(13)).expect("Tx3");
    assert_eq!((tx.n, tx.text.as_str()), (3, "K1ABC IU3ABC R IO91"));
    rx(&mut s, 14, "IU3ABC K1ABC RRR");
    let tx = s.next_tx(Slot(15), at(15)).expect("Tx5");
    assert_eq!((tx.n, tx.text.as_str()), (5, "K1ABC IU3ABC 73"));
    let q = logged(&s.drain_events());
    assert_eq!(q.len(), 1);
    assert_eq!((q[0].exch_sent.as_str(), q[0].exch_rcvd.as_str(), q[0].grid.as_str()), ("IO91", "EM12", "EM12"));
}

/// Chi chiama CQ: il CQ non ha parola di gara; alla risposta col locatore manda «R + locatore», al RRR il 73 e il QSO va a log.
#[test]
fn chiamando_cq() {
    let mut s = seq();
    s.call_cq(None).expect("CQ");
    let tx = s.next_tx(Slot(10), at(10)).expect("CQ in onda");
    assert_eq!((tx.n, tx.text.as_str()), (6, "CQ IU3ABC IO91"));
    rx(&mut s, 11, "IU3ABC K1ABC EM12");
    let tx = s.next_tx(Slot(12), at(12)).expect("Tx3");
    assert_eq!((tx.n, tx.text.as_str()), (3, "K1ABC IU3ABC R IO91"));
    rx(&mut s, 13, "IU3ABC K1ABC RRR");
    let tx = s.next_tx(Slot(14), at(14)).expect("Tx5");
    assert_eq!(tx.text, "K1ABC IU3ABC 73");
    let q = logged(&s.drain_events());
    assert_eq!(q.len(), 1);
    assert_eq!(q[0].exch_rcvd, "EM12");
}

/// «Gia' lavorato» vale per banda: la stessa stazione sulla stessa banda e' doppia, su un'altra banda no.
#[test]
fn doppio_solo_sulla_stessa_banda() {
    let mut s = seq();
    s.set_worked_scope("6m");
    s.mark_worked("K1ABC");
    assert!(s.is_worked("K1ABC"));
    s.set_worked_scope("2m");
    assert!(!s.is_worked("K1ABC"), "su 2 m il QSO e' nuovo");
}

/// Spenta l'attivita', tutto torna come prima: Tx1 normale e chiusura RR73.
#[test]
fn spenta_torna_tutto_come_prima() {
    let mut s = seq();
    s.set_contest(None);
    assert!(!s.options().skip_tx1);
    assert!(!s.options().use_rrr);
    s.reply_to(Slot(10), &Decoded::new("CQ K1ABC EM12", -24, 1000)).expect("risposta");
    assert_eq!(s.next_tx(Slot(11), at(11)).expect("Tx1").text, "K1ABC IU3ABC IO91");
}
