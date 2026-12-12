# Rilascio di una versione

L'elenco dei compiti da chiudere a ogni versione e' in `TASK.md`; qui i comandi.

1. Alzare la versione in `core/Cargo.toml`, `desktop/src-tauri/Cargo.toml`, `desktop/src-tauri/tauri.conf.json`, `desktop/package.json`, `app/package.json` e nei lock, nei README (riga dello stato), riga 3 di `memory.md` e `docs/mancante.md`.
2. Le voci di `## Non rilasciato` del CHANGELOG diventano la sezione della versione. Novita' in `app/src/lib/novita.ts`: titolo e testo nelle sei lingue, data e ora UTC; restano le ultime 40 (una prova controlla che la prima sia della versione di `app/package.json`).
3. **Nel commit della versione ci devono essere TUTTI i file del punto 1, `desktop/` compreso** (controllare con `git status` che non resti niente di modificato prima del tag: Linux e macOS si compilano dal tag e senza i file di `desktop/` escono con la versione vecchia; successo con la 0.11.363, rimediato spostando il tag e ripubblicando la release). Compilazione: `cargo check --workspace` (core e `desktop/src-tauri`), `cd app && npx tsc --noEmit`. Commit e push.
4. **Windows sul PC** (dal 2026-11-12, chiave privata in `%USERPROFILE%\.aurora-signing\aurora.key`, senza password): `.\scripts
ilascio-windows.ps1`
   compila interfaccia e programma con Hamlib e `cty.dat`, firma gli aggiornamenti e mette in `dist-release\` l'installatore `Aurora_X.Y.Z_x64-setup.exe`,
   il suo `.sig` e `SHA256SUMS.txt`. Prima si controlla che la chiave sia quella giusta: la sua `aurora.key.pub` deve essere uguale a
   `desktop/updater.pub` (lo script controlla che `updater.pub` e `tauri.conf.json` coincidano). Se la chiave si perde, le copie installate
   non accettano piu' gli aggiornamenti: tenerne una copia di sicurezza fuori dal PC.
5. Tag `vX.Y.Z`, push del tag e `gh release create vX.Y.Z --title "Aurora X.Y.Z" --notes-file ...` **con i file** di `dist-release\` piu' una copia
   dell'installatore chiamata `Aurora-Setup.exe` (il nome fisso dei collegamenti del sito). Con installatore e `.sig` gia' allegati la release
   puo' essere subito l'ultima.
   - **Windows** (`.github/workflows/windows.yml`): il lavoro `pc` vede installatore e `.sig` gia' allegati e salta la compilazione.
     Senza (release creata vuota) compila come prima con la chiave nei segreti (`AURORA_TIMBRO_AGGIORNAMENTI_AURORA_KEY`).
   - **Linux** e **macOS**: allegano AppImage, `.deb`, `.dmg` e i loro `SHA256SUMS` (gratuiti: il repository e' pubblico).
   Controllare dopo 10-15 minuti che Linux e macOS siano verdi.
   **Note multilingua**: le leggono da tutto il mondo. In cima la sezione del CHANGELOG in inglese, poi un blocco
   `<details><summary>🇮🇹 Italiano</summary>` … `</details>` per italiano, tedesco, francese, spagnolo, portoghese e olandese.
   **Riga «bug minori»** (dal 2026-11-28): in ogni sezione, in inglese e in ciascun blocco `<details>`, l'ultima voce e' sempre «Minor bug fixes and small improvements.» (it «Correzioni di bug minori e piccoli miglioramenti.», de «Kleinere Fehlerbehebungen und kleine Verbesserungen.», fr «Corrections de bugs mineurs et petites améliorations.», es «Correcciones de errores menores y pequeñas mejoras.», pt «Correções de erros menores e pequenas melhorias.», nl «Kleine bugfixes en kleine verbeteringen.»): raccoglie le cose piccole che non si descrivono, cosi' le note restano corte.
   **Riga fissa in fondo, sempre** (per dare un link in ingresso al sito da ogni release), in inglese, dopo l'ultimo blocco `</details>` e una riga vuota:
   `Official site, manuals and downloads: https://aurora.iu3wjq.com`
6. Ora vera nelle Novita' (`gh release view vX.Y.Z --json publishedAt`), commit e push; pagina web con `scripts/pubblica-sito.ps1`.
7. File dei paesi: i lavori di GitHub (e `rilascio-windows.ps1` sul PC) scaricano da soli `cty.dat` da country-files.com in `desktop/src-tauri/cty/` e si fermano se non ci riescono.
8. Linux: niente da fare. Alla pubblicazione della release GitHub Actions (`Linux`) allega da sola `Aurora-Linux-x86_64.AppImage`, `Aurora-Linux-amd64.deb` e `SHA256SUMS-linux.txt`; si controlla solo che il lavoro sia verde.

## Rilascio veloce (dal 2026-12-01)

Il rilascio della 0.11.385 ha richiesto ore perche' ogni sera si cancellavano `core/target` e `desktop/src-tauri/target` e ogni installatore ripartiva da zero (Tauri, Hamlib e tutto il resto). Il disco C: aveva 150 GB liberi e D: 300 GB: il motivo della pulizia giornaliera (il 2026-11-21 C: era a 16 MB) era la cache incrementale e gli eseguibili di prova di `core/target`, non la compilazione dell'installatore.

- **Cartelle di compilazione fisse su D:**, mai cancellate dopo ogni rilascio: `CARGO_TARGET_DIR=D:\build\target-core` per i controlli e le prove del core e `CARGO_TARGET_DIR=D:\build\target-desktop` per l'installatore (lo script `rilascio-windows.ps1` rispetta `CARGO_TARGET_DIR`). Cosi' la prossima versione ricompila solo quello che e' cambiato: pochi minuti, non ore.
- **Niente cache incrementale nelle prove**: `CARGO_INCREMENTAL=0` per `cargo check`/`cargo test` (la cache incrementale e' la parte che gonfia la cartella). Se `D:\build\target-core` supera 60 GB si fa `cargo clean` solo li'; la pulizia giornaliera di `core/target` e `desktop/src-tauri/target` nel progetto resta (devono restare vuote).
- **Il gate ricompila solo cio' che e' cambiato**: i crate da provare sono quelli toccati dal diff dall'ultimo tag (`git diff vX.Y.Z..HEAD --stat`, piu' i crate che dipendono da quelli), tutti in un solo comando `cargo test -p a -p b -p c -- --test-threads=1` (un solo grafo di compilazione, non undici comandi in fila). Prove a un thread e `-j 1` per gli agenti; l'installatore con lo script a piena potenza solo quando non gira altro.
- **Un solo cargo alla volta**: gli agenti non compilano in parallelo all'installatore.

## Velocita' della compilazione

- `D:\progetti` e `D:\build` sono esclusi da Windows Defender (impostazione permanente fatta dal proprietario). Senza esclusione la compilazione si bloccava in attesa del disco.
- Durante la compilazione dell'installatore non devono girare altre compilazioni (agenti, prove): si mettono in pausa. Si compila con 9 processi (`jobs = 9` in `~/.cargo/config.toml`): con 18 la memoria finiva e Aurora aperta si chiudeva (`memory allocation ... failed`, 2026-11-08).
- Prima di `git checkout` del commit nella cartella di compilazione `D:\build\Aurora-0.11.1` si annullano i file rigenerati (`git checkout -- .`, es. `Cargo.lock`) e si controlla che `HEAD` sia il commit giusto: un checkout fallito ricompila la versione vecchia.
