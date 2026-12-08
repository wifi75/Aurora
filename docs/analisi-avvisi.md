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
- Stato USA / provincia VE: dalla fase 3 lo dice il motore (`DecodedMessage.state`, `state_novelty`; vedi «Fase 3»). Resta sconosciuto
  per una stazione USA mai collegata (il nominativo non dice lo stato): servirebbe un archivio nominativo->stato (file FCC o ricerca
  online in cache), non incluso. La ricerca online della scheda (`person.state`) resta il ripiego per la riga della tabella.
- «Nuovo continente»: calcolato in Lorenzo, non nel motore. I continenti collegati vengono dalla scheda DXCC del log
  (`getDxccMatrix`, un paese con almeno un QSO conta per il suo continente); il continente del decode viene dal motore. Se la scheda
  DXCC non risponde l'avviso non scatta (nessun dato inventato). Non per banda: servirebbe la stessa matrice per banda.
- «CQ diretto»: dal testo del CQ (CQ DX da un altro continente, CQ EU/NA/... uguale al proprio continente `status.own_continent`).
  I CQ verso un paese o un prefisso (CQ JA, CQ DL) non contano: servirebbe sapere a quale paese appartiene il destinatario.
- «Nuovo su modo» separato da «su banda»: dipende dall'opzione «per modo» del motore, Lorenzo usa l'etichetta che arriva.
- Banda e modo della singola decodifica: si prende quella della radio al momento della ricezione.
- Foto da QRZ: non mostrata (serve l'abbonamento; la scheda mostra nome e citta').
- DX «raro» oltre al DXCC nuovo: nessuna tabella dei piu' ricercati in Aurora.

## Fuori da questa versione

- Risposta automatica ai CQ degli avvisi: NON fatta. Le Automazioni esistenti restano l'unico modo; regole del progetto: niente
  trasmissione senza operatore, Abilita Tx sempre spento all'avvio, limiti di Auto invariati.
- Regole per tipo anche per banda e modo (oggi c'e' il filtro di banda nella finestra).
- Avvisi dagli spot del cluster (oggi solo dai decode).

## Fase 2 (2026-12-08)

- Elenchi: desiderati #1 = lista dei desiderati di Aurora (motore), #2 e #3 e ignorati in `aurora-lorenzo` (localStorage del PC,
  condiviso tra finestra e impostazioni con l'evento `storage`); dal tasto destro della finestra e dalle impostazioni.
- «Tipi di avviso» nella finestra: interruttore = `rules[k].show`, colore = `colors[k]` (senza, quello dei decode).
- Tabella lavorato/confermato per banda (160 m - 2 m) per nominativo, paese e stato: dal log (`getLogQsos`, tutto il log in memoria
  della finestra, letto una volta ogni 5 minuti). «Confermato» = `confirmed` del QSO; i modi nel suggerimento della casella.
- Storia: QSO del log con il nominativo; decode dall'archivio storico del motore (`getHistory`, ultimi 7 giorni, 30 righe).
- Ore UTC per voce e suoni (24 caselle) e «Fuori dalla stazione»: `soundAllowed`, prova automatica in `model2.test.ts`.
  Popup e telefono non sono toccati dalla fascia oraria (scelta: chi e' via vuole proprio quelli).
- Pannelli 1-4: avvisi, tutti, locali (stesso continente), DX, da collegare (DXCC, desiderati, continente). Con «tutti/locali/DX»
  Lorenzo tiene anche le stazioni senza avviso (`keepAll`), che non suonano mai.
- ATNO: la scheda di un nuovo DXCC respira piano (`lor-atno`), ferma con «riduci movimento» e con le animazioni spente.
- Parole chiave: ricerca senza maiuscole nel testo del decode.

## Fase 3 (2026-12-08): stati USA, province canadesi, telefono dal programma

- Fonte dello stato (core, `engine-jtdx::worked`): `STATE` dei QSO del log (ADIF importati e log interno, colonna `state`; solo codici
  validi per il paese, uno sbagliato non si usa), Alaska e Hawaii dal paese, provincia canadese dalla cifra del prefisso (politica dei
  nominativi di ISED Canada, tabella in `dxcc::region` con prove). Uno stato USA si sa solo se la stazione e' gia' nel log con `STATE`.
- Stati collegati e confermati per banda nello stesso `WorkedLog` di DXCC e zone: `state_novelty` = `new_state`/`new_state_band` (niente
  novita' con il log vuoto); `GET /stats` aggiunge `was_*`, `ve_*` e `bands[].was` (campi nuovi, retrocompatibili, in `docs/api.md`).
- Lorenzo: tipi «nuovo stato/provincia» e «nuovo stato sulla banda», anelli WAS e province VE nella plancia, stato sulla scheda e nella
  tabella per banda (prima quello del motore, poi la ricerca online).
- Telefono a finestra chiusa (`aurora/src/lorenzo_phone.rs`): il programma legge le regole di Lorenzo da `ui-settings.json` (la stessa
  preferenza `aurora-lorenzo` che l'interfaccia salva sul server) e manda ntfy per i tipi con «Telefono». Spento di fabbrica: servono
  Lorenzo acceso e «Telefono anche a finestra chiusa»; allora la finestra non manda le sue (niente doppioni). Una stazione al piu' ogni
  10 minuti. Non dal programma: «desiderato» #1 (lo manda gia' la lista dei desiderati) e «nuovo continente» (serve la scheda DXCC per
  continente). Le ore UTC e «Fuori dalla stazione» non toccano il telefono, come nella finestra.
- Il motore di prova (sim) da' `own_continent` e uno stato finto a VE3XX e K1ABC, per provare pannelli e avvisi a schermo.

## Fase 4 (2026-12-08): pareggio con JTAlert

- Band Activity: dai dati che Aurora ha gia', senza servizi nuovi. Decode dell'ultima ora dall'archivio storico (`GET /history`, period
  1h, 500 righe) e spot del cluster dell'ultima mezz'ora (`GET /dx-cluster/spots`): stazioni diverse per banda (`bandActivity`), le tre
  piu' attive nel suggerimento. PSK Reporter in Aurora dice chi riceve la propria stazione, non l'attivita' della banda: non usato qui.
  Nessuna attivita' «mondiale» per banda (come il servizio di JTAlert) senza una sorgente nuova.
- Indici solari: la sorgente c'e' (servizio «Sole» delle Impostazioni > Online, `GET /online/solar`); spento, la barra lo dice.
- DT: tolleranza `dtMax` (1 s di fabbrica, 0,1-5 s) nelle Impostazioni; DT evidenziato sulla scheda e conteggio/media nella barra.
- Popup: prima era solo la notifica del sistema. Ora (scelta accesa di fabbrica, ma la regola «Popup» per tipo resta spenta) una
  finestrella `#/finestra/lorenzopop` con gli ultimi 8 arrivi, che si sposta e si ridimensiona; nel programma Windows sta sempre davanti
  (`always_on_top` nel guscio). Non c'e' un interruttore «fissa/sgancia» dalla pagina: servirebbe un comando del guscio.
- Tasti rapidi: Chiama, Ignora sempre, Desiderati #1, Nascondi, Cambia vista; configurabili (un tasto, Esc = di fabbrica); niente con
  Ctrl/Alt/Meta e niente mentre si scrive in un campo.
- Testo libero dalla scheda: riusa `POST /commands/free-text` con `send=false`, cioe' mette il testo nel campo del testo libero (Tx5);
  la trasmissione resta all'operatore dalla finestra principale. Nessuna logica di trasmissione nuova. Macro con `{call}`, controllate
  sulle regole del motore (13 caratteri).
- «Riepilogo avvisi»: avvisi della sessione per tipo, un clic filtra l'elenco su quel tipo.
- La finestra di Lorenzo nel guscio e' senza cornice: aggiunta la barra da trascinare (`data-tauri-drag-region`) e il tasto ×.

## Fare meglio di JTAlert

- Integrato nel motore: niente UDP, niente programma da riconoscere, si apre anche senza radio collegata.
- Clic = chiamata con le stesse regole e protezioni del doppio clic sull'elenco.
- Vista geografica viva (Terra NASA con linea giorno/notte e archi) e la vista «dove puntare l'antenna» (radar del fascio).
- Gli stessi colori dei decode (Impostazioni > Colori), premi dal log nella stessa finestra, notifiche sul telefono.
