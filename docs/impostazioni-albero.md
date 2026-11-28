# Impostazioni: l'albero delle pagine

Struttura in `app/src/lib/settingsTree.ts`, cosa disegna ogni pagina in `app/src/pages/SettingsWindow.tsx`. Regola: ogni pagina raccoglie
solo opzioni dello stesso tema. Gli id non si cambiano; una pagina tolta lascia il suo id in `LEGACY_IDS`.

- **Stazione**: Dati personali (`personal`), Radio (`radio`), Profili (`profiles`), Audio (`audio`), WinKeyer (`winkeyer`), Rotore (`rotator`), SDR (`sdr`), Orologio (`clock`)
- **Modi**
  - Comune a tutti i modi: Frequenze (`freq`), Registrazione dei QSO (`qso`), CQ automatico (`autocq`)
  - FT8 · FT4: Decodifica (`ft8decode`), Sequenza (`sequence`, con «Comandi e avvio»), Macro (`macros`), Automazioni (`automation`), Filtri della lista (`messages`), CQ e novita' (`cqnews`), CQ speciali (`specialcq`), Attivatore POTA (`potaact`), Contest (`contest`)
  - JT65 · JT9 · FST4 (`jt`)
  - VHF · EME: Modi VHF (`vhf`), Contest (`contestvhf`)
  - WSPR (`wspr`)
  - PSK · RTTY · CW: RX/TX (`digi`), Macro (`digimacros`), Scansione (`digiscan`), Cluster (`digicluster`)
  - SSTV: RX (`sstv`), TX (`sstvtx`), Immagini (`sstvimages`)
  - WEFAX (`wefaxfreq`)
  - Satelliti: Orbite (`satorbits`), Mappa (`satmap`), Doppler (`satradio`), Rotore e inseguimento (`sattrack`)
- **Log, cluster e servizi**: Log (`logbooks`), File (`files`), Segnalazioni (`reporting`), DX Cluster (`cluster`), Servizi online (`online`), Desiderati (`wishlist`), DXCC (`dxcc`)
- **Aspetto e avvisi**: Aspetto (`aspetto`, con «Lista e unita'» ed Effetti a tema in fondo), Evidenziazioni e colori (`colors`, con «Filtro del log»), Avvisi (`alerts`), Cascata (`waterfall`), Finestre (`windows`, con «Finestre della pagina FT8»), Bande (`bands`)
- **Accesso e assistenza**: Telefono (`phone`), Agente (`agent`), Aggiornamenti (`updates`), Assistenza (`support`)
- In fondo: Guida (`guide`), Novita' (`news`), Informazioni (`info`)

Vecchi id (`LEGACY_IDS`): `general` → `personal`, `filters` → `messages`, `modewefax` → `wefaxfreq`.
