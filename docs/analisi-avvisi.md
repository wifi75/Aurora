# Lorenzo: la finestra degli avvisi (analisi e stato)

Componente interno FACOLTATIVO (spento di fabbrica) che fa quello che fa JTAlert, ma dentro Aurora: nessun programma esterno che deve
«riconoscere» il programma di decodifica. Si apre solo in una seconda finestra ridimensionabile (`#/finestra/lorenzo`), con lo stesso
meccanismo delle altre finestre a parte (nel programma Windows la crea il guscio, `solo_page` in `desktop/src-tauri/src/lib.rs`; nel browser
`window.open`). Tutte le impostazioni stanno nelle Impostazioni di Aurora (Aspetto e avvisi > Lorenzo), mai nella finestra.
Stato: fatto in locale il 2026-12-08, non pubblicato.

## Struttura (modulo `app/src/lorenzo/`, estraibile)

- `model.ts`: classificazione, raccolta per stazione, scadenza, filtri, arrivi nuovi, regole per tipo (`triggered`), preferenze
  (`aurora-lorenzo` nell'archivio del browser), apertura della finestra, richiesta di risposta. Parla con Aurora solo tramite dati
  (decode, lista dei desiderati) e un evento dell'archivio. Prove `model.test.ts`.
- `geometry.ts`: proiezione equirettangolare, maschera giorno/notte (crepuscolo nautico), adattamento 2:1. Prove `geometry.test.ts`.
- `EarthView.tsx` (Terra NASA: notte con le luci delle citta', impulsi sulle rare, archi sul cerchio massimo con una cometa),
  `RadarView.tsx` (azimut e distanza dalla propria stazione, fascio rotante), `BoardView.tsx` (anelli DXCC/WAZ/ITU da `/api/v1/stats`,
  DXCC per banda, contatori della sessione). Canvas e SVG a mano, nessuna libreria nuova.
- `LorenzoWindow.tsx` (finestra: viste, elenco con filtri, scheda della stazione), `LorenzoPage.tsx` (rotta), `demo.tsx` (dati finti,
  solo da `/?demo=1#/finestra/lorenzo`, non raggiungibile dai menu), `lorenzo.css` (solo variabili del tema e dei decode).
- Fuori dal modulo: voce del menu Pagine (`ModeNav.tsx`), pagina delle impostazioni (`settings/LorenzoTab.tsx`), opzione `lorenzo` in
  `lib/prefs.ts`, ascolto delle richieste di chiamata in `pages/Live.tsx`.

## Cosa riusa

- Etichette dei decode calcolate dal motore (`tag`): nuovo DXCC, zona CQ, zona ITU, griglia, prefisso, nominativo, anche «sulla banda».
  Il motore da' UNA etichetta per decodifica (la piu' importante). Le novita' si calcolano solo con la loro evidenziazione accesa
  (`highlightFor.ts`, issue #7): accendendo «Mostra» per un tipo si accende da sola.
- Lista dei desiderati (`/api/v1/wishlist`, `wishReason`) e il suo indirizzo ntfy; ★ aggiunge il nominativo alla lista.
- `lotw_last_upload`, `last_qso`, `country`, `continent` del decode; `/api/v1/callsign` (QRZ.com, HamQTH: nome, citta', LoTW/eQSL dichiarati);
  `/api/v1/dxcc/{call}` per il centro del paese delle stazioni senza locatore; `/api/v1/stats` per i premi.
- Suoni (`soundBank`), voce registrata con il nominativo compitato (`VOICE_ID`), volume e «muto in Tx» degli Avvisi sonori (`ringState`);
  il nome del paese con la voce del sistema (`speechSynthesis`), facoltativo.
- Foto NASA gia' nel repository (`app/public/maps/terra-*.jpg`), terminatore, cerchio massimo, azimut e distanza.
- Chiamata: «Chiama» (o doppio clic) scrive `aurora.lorenzo.reply` nell'archivio e la finestra principale esegue lo stesso
  `onReply(id, true)` del doppio clic sull'elenco dei decode (conferme, Abilita Tx, stazione in DX): nessuna logica di trasmissione copiata.

## Dati che mancano (non inventati: si mostrano solo se ci sono)

- eQSL e Club Log per nominativo: solo cio' che dichiara QRZ.com/HamQTH nella scheda; nessun elenco eQSL/Club Log in Aurora.
- Stato USA / provincia (quindi niente WAS e niente avviso «nuovo stato»): il motore non lo calcola dai decode.
- «Nuovo continente»: il motore non lo etichetta; il continente si mostra nella scheda.
- «Nuovo su modo» separato da «su banda»: dipende dall'opzione «per modo» del motore, Lorenzo usa l'etichetta che arriva.
- Banda e modo della singola decodifica: si prende quella della radio al momento della ricezione.
- Foto da QRZ: non mostrata (serve l'abbonamento; la scheda mostra nome e citta').
- DX «raro» oltre al DXCC nuovo: nessuna tabella dei piu' ricercati in Aurora.

## Fuori da questa versione

- Avvisi ntfy anche con la finestra chiusa (oggi partono dalla finestra di Lorenzo; per farlo dal motore serve il core).
- Risposta automatica ai CQ degli avvisi: NON fatta. Le Automazioni esistenti restano l'unico modo; regole del progetto: niente
  trasmissione senza operatore, Abilita Tx sempre spento all'avvio, limiti di Auto invariati.
- Regole per tipo anche per banda e modo (oggi c'e' il filtro di banda nella finestra).
- Avvisi dagli spot del cluster (oggi solo dai decode).

## Fare meglio di JTAlert

- Integrato nel motore: niente UDP, niente programma da riconoscere, si apre anche senza radio collegata.
- Clic = chiamata con le stesse regole e protezioni del doppio clic sull'elenco.
- Vista geografica viva (Terra NASA con linea giorno/notte e archi) e la vista «dove puntare l'antenna» (radar del fascio).
- Gli stessi colori dei decode (Impostazioni > Colori), premi dal log nella stessa finestra, notifiche sul telefono.
