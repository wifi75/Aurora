# Aurora Alert: analisi e piano

Componente interno OPZIONALE (spento di fabbrica) che fa quello che fa JTAlert, ma dentro Aurora: nessun programma esterno che deve
«riconoscere» il programma di decodifica. Si apre solo in una seconda finestra (`#/finestra/avvisi`), con lo stesso meccanismo delle altre
finestre a parte (nel programma Windows la crea il guscio, `solo_page` in `desktop/src-tauri/src/lib.rs`; nel browser `window.open`).
Stato: struttura e logica pronte, demo grafiche in attesa della scelta del proprietario.

## Cosa c'e' gia' in Aurora (riusato)

- Etichette dei decode calcolate dal motore (`DecodedMessage.tag`): nuovo DXCC, zona CQ, zona ITU, griglia, prefisso, nominativo, ognuno
  anche «sulla banda». Il motore da' UNA etichetta per decodifica (la piu' importante): una stazione nuova sia come DXCC sia come griglia
  risulta solo «nuovo DXCC». Le novita' si calcolano solo con la loro evidenziazione accesa (`highlightFor.ts`, issue #7): scegliendo un
  tipo nelle impostazioni di Aurora Alert si accende da sola.
- Lista dei desiderati (`/api/v1/wishlist`, `wishReason`), con l'avviso ntfy gia' fatto dal core.
- `lotw_last_upload` nel decode (elenco pubblico ARRL), `last_qso`, `country`, `continent`.
- Suoni: banca dei suoni (`soundBank`), voce (`VOICE_ID`, sintesi del sistema), volume e «muto in Tx» degli Avvisi sonori (`ringState`).
- Foto NASA gia' nel repository (`app/public/maps/terra-*.jpg`, Blue Marble Next Generation e Black Marble), terminatore
  (`terminator.ts`), cerchio massimo (`geo.greatCircle`), azimut e distanza.
- Risposta: la finestra degli avvisi non chiama da sola. «Chiama» scrive una richiesta nell'archivio (`aurora.alert.reply`) e la finestra
  principale esegue lo stesso `onReply(id, true)` del doppio clic sull'elenco dei decode (conferme, Abilita Tx, stazione in DX):
  nessuna logica di trasmissione duplicata. Eventuali conferme compaiono nella finestra principale.

## Cosa si aggiunge

- `app/src/lib/auroraAlert.ts`: classificazione (etichetta del motore + desiderati), raccolta per stazione (una riga, si ricorda il
  locatore), scadenza, filtri (tipo, banda, solo CQ, ricerca, ignorati), arrivi nuovi per suono e popup, preferenze (`aurora-alert`),
  apertura della finestra e richiesta di risposta. Prove in `auroraAlert.test.ts`.
- `app/src/lib/alertMap.ts`: proiezione equirettangolare, maschera giorno/notte sfumata (crepuscolo nautico), adattamento 2:1.
- Finestra `pages/AlertWindow.tsx`, mappa `components/AlertMap.tsx` (canvas, animazione con requestAnimationFrame solo con finestra visibile,
  opzione accesa e senza «riduci movimento»), impostazioni `settings/AuroraAlertTab.tsx` (Aspetto e avvisi > Aurora Alert), voce nel menu
  «Pagine» solo con l'opzione accesa.

## Dati che mancano (non inventati: si mostrano solo se ci sono)

- eQSL e Club Log per nominativo: Aurora non li tiene.
- Stato USA / provincia: il motore non lo calcola dai decode.
- Posizione delle stazioni senza locatore: non c'e' una tabella dei centri dei paesi; restano solo in elenco (la mappa lo dice).
- Banda e modo di una decodifica: il decode non li porta; si prende la banda della radio al momento della ricezione.
- Nome, QTH e foto dal nominativo: ci sono le ricerche online (QRZ ecc.), da collegare in una fase successiva.

## Fasi

1. Finestra, elenco, classificazione, filtri, suoni e popup per tipo (spenti di fabbrica), clic = chiama. [codice pronto]
2. Grafica scelta dal proprietario fra le demo (A Terra NASA con impulsi e archi, B Plancia con anelli dei premi, C Radar del fascio).
3. Regole per tipo (solo CQ, solo 73, banda, modo, soglia SNR), voce che dice paese e nominativo, «aggiungi ai desiderati».
4. Ricerca dati dal nominativo (nome, QTH, immagine) con le ricerche online gia' presenti; stato LoTW piu' visibile.
5. Statistiche di sessione e avanzamento dei premi (DXCC, WAZ, griglie; WAS se arriva lo stato USA) con anelli per banda.
6. Telefono: avvisi ntfy per tipo (oggi solo i desiderati); collegamento con la risposta automatica gia' presente nelle Automazioni.

## Fare meglio di JTAlert

- Integrato nel motore: niente UDP, niente programma da riconoscere, si apre anche senza radio collegata.
- Clic = chiamata con le stesse regole e protezioni del doppio clic sull'elenco.
- Avvisi anche sul telefono (ntfy) e risposta automatica dalle Automazioni (gia' esistenti, da collegare per tipo).
- Vista geografica viva: Terra NASA con linea giorno/notte, archi sul cerchio massimo, oppure la vista «dove puntare l'antenna»
  (azimut e distanza dalla propria stazione) che nessun altro programma mostra.
- Gli stessi colori dei decode (Impostazioni > Colori): un solo linguaggio visivo in tutto il programma.

## Demo grafiche

`#/finestra/avvisi?demo=1` (dati finti, nominativi di prova): selettore A/B/C, «+ stazione», «Dati nuovi», arrivi automatici, tema
chiaro/scuro. Da togliere quando la grafica e' scelta.
