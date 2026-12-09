# WSJT-X 3.3.0-beta13 rispetto ad Aurora

Analisi del 2026-12-09 fatta solo sul testo delle note di rilascio («Changes since v3.3.0-beta11»: New features, Fixes, Performance) e sul codice di Aurora. I sorgenti della beta 13 non sono stati scaricati: dove serve sapere *come* WSJT-X fa una cosa, la voce è segnata «da verificare col sorgente».

Tipi: **A** = logica che Aurora ha riprodotto (decoder, QSO/TX, audio, CAT); **B** = funzione d'interfaccia o strumento; **C** = non pertinente (Qt, macOS, build, pacchetti, DLL di Hamlib).
Lavoro: basso (ore) / medio (1-2 giorni) / alto (più giorni, con prove sui segnali).

## A: candidati di allineamento

| Voce | Tipo | Stato in Aurora | Lavoro | Note |
|---|---|---|---|---|
| qso: limite di ripetizione «Tx until 73» come impostazione | A | Parziale. `qso-native/src/types.rs` `RepeatLimits` ha già quattro contatori regolabili (answer_cq, answer_in_call, sent_r_report, closing), passati da `engine-native/src/tx.rs:155`. Non esiste un contatore separato per la ripetizione di RR73 fino al 73 (in Aurora è solo MSK144/Q65, vedi ripresa.md 2026-11-27). | basso | Capire dal sorgente se il «Tx until 73» di WSJT-X corrisponde a `closing` o è un numero a parte; se è un numero a parte, si aggiunge un campo e una voce in Impostazioni > QSO (spenta/valore di fabbrica come WSJT-X). Rischio basso. |
| qso: Wait and Call resta armato dopo uno stop per QRM | A | Da decidere. `engine-native/src/tx.rs:1514-1580` (`wait_features`) disarma `wait_call` quando scatta e in MSK144 alla risposta diretta; in Aurora non c'è un comando «stop per QRM» con questo nome (nessuna occorrenza di «qrm»). Va capito quale azione di WSJT-X è lo «stop per QRM» (Halt Tx? Stop del Tx dopo la finestra?) e se in Aurora `halt_tx`/il pulsante di stop chiamano `set_switch("wait_call", false)` o azzerano `wait_call_until` (righe 614 e 722 lo azzerano). | basso | Rischio medio: tocca l'automazione del QSO, leggere `docs/logiche-jtdx.md`. Da verificare col sorgente quale evento è il «QRM stop». |
| qso: selezionare un messaggio di chiusura «DE ...» avvia la chiamata | A | Da verificare. `qso-native/src/sequencer.rs:1008` esclude esplicitamente le righe che iniziano con `DE ` dal riprendere il QSO; `classify.rs:164` riconosce `DE K1ABC FN42`. Il doppio clic su `DE K1ABC 73` (o simile) probabilmente non avvia una chiamata. | basso | Serve sapere dal sorgente quali forme «DE CALL ...» fanno partire Tx1 (solo `DE CALL GRID`? anche `DE CALL 73`?). Rischio basso, prova nei test `scenari.rs`. |
| decodes: QRZ direzionale riconosciuto in elenco e nelle risposte | A | Parziale. `qso-native/src/message.rs:82` tratta `QRZ` come `CQ` e `parse_cq` accetta un modificatore («QRZ EU K1ABC»); `classify.rs:57-60` estrae chi chiama anche da `QRZ` con direzione. Da controllare se il filtro dei CQ direzionali (`strict_directional_cq` in `tx.rs:155`) e la colorazione in `app/src/components/DecodeList.tsx` valgono anche per `QRZ <dir>`. | basso | Rischio basso; prova unitaria su `QRZ EU K1ABC JN45` e `QRZ DX K1ABC`. |
| ft8,q65: suffisso diverso da /R o /P = nominativo non standard | A | Già corretto. `ft8/src/ap.rs:157-168` (`is_standard_callsign`) toglie solo /R o /P; `ft8/src/message.rs:461` (`is_standard_call_suffix`) idem. Un `K1ABC/QRP` o `K1ABC/MM` risulta non standard. Da controllare `jt/src/q65.rs` (AP di Q65) se usa le stesse funzioni (11 chiamate trovate nel workspace). | basso | Solo verifica, probabilmente nulla da fare. |
| ft8var: modello AP del CQ per un /P standard; ricostruzione al cambio di locatore del DX; modelli per /P Fox, risposte /P a MyCall non standard; ricerca DX-call negli schemi non standard e hound | A | Parziale. `ft8/src/ap.rs` costruisce il tipo 31 `CQ DXCALL GRID` (righe 19, 362-366) con `his_grid_known`; supporta /P via `pack77`. Non verificato se il contesto AP si ricostruisce quando cambia `hisgrid` a QSO avviato, né i casi /P Fox e MyCall non standard + DX /P. | medio | Sette voci collegate; richiede il confronto riga per riga con `ft8bvar.f90` della beta 13. Rischio medio (AP sbagliato = decodifiche false). Da verificare col sorgente. |
| ft8,q65: non punteggiare/elencare candidati che non sono quello che dichiarano | A | Da verificare. Probabilmente riguarda il controllo che il messaggio decodificato con AP corrisponda davvero al modello (chiamate/locatore). Aurora ha controlli sui falsi (`ft8/src/filters.rs`, `aurora-core/src/filters.rs`). | medio | Senza sorgente non si sa quale controllo sia stato aggiunto. Valore alto (meno falsi). |
| ft8: le etichette in conflitto mantengono l'ordine; `baseCall`/`sameStation` di develop | A | Aurora ha `same_station` in `engine-native/src/features.rs`. Le etichette nominativo sulla cascata sono B. | basso | Solo `sameStation`: confrontare le regole (prefisso/suffisso). |
| q65: sensibilità D ed E su vari Doppler; ricerca larghezza fino al sottomodo F; mode_q65=32 → F; lista larghezze completa a offset zero; spettri non lisciati a q3/q012 con ripiego su quelli lisciati; modelli di fading oltre hidx 63; EsNoMetric limitata alla finestra | A | Mancante. `jt/src/q65.rs:55` ammette solo `submode <= 4` (A-E): **Q65 F non esiste**; `ibwa = [1,3,8,8,8]` (riga 889). Fading in `jt/src/q65fading.rs`. | alto | Molte modifiche numeriche del decodificatore EME; serve il sorgente e file di prova. Rischio medio-alto. Valore solo per EME/microonde. |
| q65: acquisizione del sincronismo larga a due scale (`q65_ccf_22`) | A | Mancante (stessa area). | medio | Come sopra. |
| wspr: frequenza nel fading raffinata con accordo fra segmenti | A | Parziale: `jt/src/wspr/rx.rs:385-399` ha il fading della beta 11, non il raffinamento della frequenza. | medio | Da verificare col sorgente. |
| wspr: nominativi normalizzati prima dell'impacchettamento | A | Da verificare in `jt/src/wspr` (impacchettamento TX): maiuscole/spazi/«/» prima di `pack`. | basso | Rischio basso. |
| wspr: WAV decodificati alla frequenza registrata; tag WAV con il dial; frequenza 0 = nessuna; repliche fuori da WSPRnet | A | Mancante: Aurora non scrive né legge il dial nei WAV (nessun tag BWF trovato). Il punto «repliche mai inviate a WSPRnet» va controllato in `reporting` se Aurora decodifica WAV in WSPR. | medio | L'unica parte importante è «non inviare a WSPRnet le decodifiche dei file». |
| wspr (prestazioni): risposte convoluzionali riusate nel Fano, magnitudini riusate, chiavi OSD impacchettate | A | Non presente. | medio | Solo velocità; non urgente. |
| rig: split frequenza e modo chiesti insieme via Hamlib | A | Da verificare in `rig-control/src/hamlib_rig.rs` (split in righe 156-256): se manda `I` (frequenza split) e `X` (modo split) separati. Alcune radio rifiutano il modo split da solo. | basso | Rischio medio (CAT), prova solo con radio vera. |
| rig: richieste di frequenza TX conservate durante il PTT fisico; VFO B osservato separato dal comando TX | A | Parziale: `hamlib_rig.rs:250-256` ha i ruoli dei VFO (come `HamlibVfoRoleState` 3.2) e lo split DX. | medio | Da verificare col sorgente. |
| tci: riprova di conferme lente di VFO e split, verifica prima di trasmettere; split differito se la SDR si spegne | A | Parziale: `rig-control/src/tci.rs:619-848` ha `confirm`, `confirm_vfo`, `apply_split_confirmed` con timeout, ma nessuna riprova. | basso | Valore per #118 (Greg). Rischio basso-medio. |
| config/frequency/transceiver: trasmettere sull'ultima frequenza TX accettata; richiesta differita conservata; modo del QSY tenuto mentre l'Rx è differito; mappature applicate solo da risultati accettati; conflitti giudicati nell'ordine osservato | A | Da verificare. Aurora non ha la stessa architettura «Configuration/Transceiver» con richieste differite; le scritture sono in `hamlib_rig.rs`/`schedule.rs`. Ricordare la regola «Aurora non impone lo stato alla radio». | medio | Prima capire quale difetto risolvevano (QSY che perde il modo?). |
| rig: letture dei misuratori al primo polling stabile; passo 100 Hz per HRD e Commander; OmniRig conserva i cambi di dial appena dopo l'avvio; stato della radio Dummy salvato solo dopo apertura riuscita; notifiche di stop dopo errori | A | Da verificare in `meters.rs`, `hrd.rs`, `omnirig.rs`. Il caso OmniRig all'avvio è simile alla regola «all'avvio legge». | basso | Piccoli. |
| cat: niente aggiornamenti JTTY se il contesto di ricezione non cambia | A | Aurora ha JTTY (`jt/src/jtty`). Probabilmente irrilevante. | basso | |
| audio: tasso del rilevatore dai descrittori del flusso; audio di rete Hamlib (sessioni duplex, RX/TX, ritmo, recupero, anticipo TX) | A/B | Mancante: Aurora non usa l'audio di rete di Hamlib (ha l'audio TCI e `cat4om_audio.rs`). | alto | Funzione nuova, non correzione. Da valutare solo se richiesta. |
| widegraph: griglia dello spettro inattivo mantenuta al ridimensionamento | A/B | Da guardare a schermo nella cascata dell'app (`app/src`): se ridimensionando senza audio la griglia sparisce. | basso | |
| filters: visibilità della stazione solo con mittente risolto | A | Da verificare in `aurora-core/src/filters.rs`. | basso | |
| decode: modo di ricezione passato all'analisi dei campi | A | Da verificare: Aurora analizza i messaggi senza il modo in `classify.rs`/`message.rs`. | basso | Probabilmente utile per JT65/Q65 vs FT8. |
| jtty: etichette del nominativo per WAV e «DE CALL», mittente di una riga con due nominativi, nome dopo DE | A | Da verificare in `jt/src/jtty`. | basso | |

## B: interfaccia e strumenti

| Voce | Tipo | Stato in Aurora | Lavoro | Note |
|---|---|---|---|---|
| heard-by (spot LiveCQ e altrui, solo banda in uso, Clear, riconnessione casuale, locatori a 10 caratteri, ecc.) | B | Non c'è la finestra; Aurora ha PSK Reporter con azimut (0.11.399) come equivalente parziale. | medio | |
| livecqview (finestra, Most Recent, Only wanted, clic seleziona, dB/dT, Hide my call, periodi Q65/JT65, sked) | B | Nessun equivalente LiveCQ. | alto | |
| tools: previsione del rumore Sole/Luna per parabole sopra 1 GHz | B | Nessun equivalente (Aurora ha dati Luna/EME? da controllare in `mode-sat`). | medio | |
| temi (scuro, daltonici rosso-verde, Night Red, selettore, contrasto) | B | Aurora ha tema chiaro/scuro; manca un tema per daltonici e «rosso notte». | medio | Idea utile per EME/notte. |
| rules (predicati sui fatti delle stazioni, azioni, evidenziazioni ancorate) | B | Aurora ha filtri e liste dei voluti, non un motore di regole. | alto | |
| logbook/lotw: istantanee della storia lavorati e attività LoTW | B | Aurora ha logbook e `online-info/src/lotw.rs`. | — | Interni, nulla da fare. |
| update: controllo automatico delle release su GitHub | B | Già presente (`crates/updater`). | — | |
| ft8: etichette dei nominativi sulla cascata FT8/FT4 (centrate, clic che non cambia DX, solo quelle in Band Activity) | B | Da controllare se la cascata di Aurora le ha; altrimenti idea. | medio | |
| settings: preset colori, altezza elenco, ordine della tastiera, colori del test di connessione | B | Interfaccia Qt. | — | |
| settings: file delle impostazioni leggibile solo dal proprietario | B | Da valutare per il file di configurazione di Aurora (contiene password di cluster/LoTW?). | basso | Sicurezza. |
| download: cty.dat in HTTPS, limite di dimensione, redirect solo http(s), completamento dopo il salvataggio | B | Da verificare dove Aurora scarica `cty.dat` (`crates/dxcc`). | basso | Sicurezza, consigliato. |
| otp: URL del verificatore http(s) valido, IPv6 tra parentesi | B | Aurora ha OTP (`OtpSettings` in `features.rs`): controllare la validazione dell'URL. | basso | |
| gui: dialoghi Log QSO e errori della radio figli della finestra principale | B | Analogo al difetto ricorrente «finestre sempre davanti». | — | |

## C: non pertinenti

Qt 6.8 e Qt 6 (dumpcpp, moc, AppImage, RPM, ARMHF), macOS (font macOS 27, installer, guardia di piattaforma), DLL di Hamlib (rollback, aggiornamenti serializzati, versione, cache, dipendenze statiche, protezione da aggiornamenti incompatibili, configurazione privata fuori dai log), Echo/FreqCal/simulatori/FFTW (memoria di lavoro), avvisi GCC 16, logbook (riferimenti pendenti, copie), CALL3 file, QMAP file-open, TCI con Qt 6 e lettura dei frame WebSocket senza allineamento (Aurora usa un'altra libreria, nulla da fare), barra di stato compatta, impostazioni TCI volume, ADIF a larghezza fissa e frequenze di lavoro (prestazioni Qt).

## Cosa non si è potuto verificare senza il sorgente

- Che cosa sia esattamente lo «stop per QRM» e quali forme di «DE ...» avviino la chiamata.
- Se «Tx until 73» è un contatore nuovo o il vecchio contatore di chiusura reso visibile.
- Il criterio con cui ora si scartano i candidati «che non sono quello che dicono» (FT8/Q65).
- Il dettaglio dei modelli AP per /P (Fox, hound, MyCall non standard) e il momento della ricostruzione al cambio di locatore.
- Tutte le modifiche numeriche di Q65 (larghezze, fading oltre 63, EsNo, sincronismo a due scale) e il raffinamento della frequenza WSPR.
- Il formato dei comandi Hamlib usati per «split frequenza e modo insieme» e i tempi delle riprove TCI.
