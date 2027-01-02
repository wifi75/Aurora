# Aurora — Multimode Ham Radio Station

[![Download](https://img.shields.io/github/downloads/wifi75/Aurora/total?label=Download&color=2ea44f&logo=github)](https://github.com/wifi75/Aurora/releases)
[![Virus free](https://img.shields.io/badge/Virus%20free-0%20detections-2ea44f?logo=virustotal&logoColor=white)](https://www.virustotal.com/gui/file/863f1515768af8a8d025c28edd7cf228e744abaa07862b547093f40dab6a3c17)
![Visite](https://visitor-badge.laobi.icu/badge?page_id=wifi75.Aurora&left_text=Visite&left_color=%23555&right_color=%238e7bff)
[![Donate](https://img.shields.io/badge/Donate-PayPal-00457C?logo=paypal&logoColor=white)](https://www.paypal.com/donate/?hosted_button_id=MY55Q6GDQEH8L)
[![Piattaforma](https://img.shields.io/badge/Piattaforma-Windows%20%7C%20Linux%20%7C%20Raspberry%20Pi%20%7C%20macOS-0078D4?logo=windows&logoColor=white)](https://github.com/wifi75/Aurora/blob/main/docs/linux.md)
[![Linux](https://github.com/wifi75/Aurora/actions/workflows/linux.yml/badge.svg)](https://github.com/wifi75/Aurora/actions/workflows/linux.yml)
[![macOS](https://github.com/wifi75/Aurora/actions/workflows/macos.yml/badge.svg)](https://github.com/wifi75/Aurora/actions/workflows/macos.yml)
[![Windows](https://github.com/wifi75/Aurora/actions/workflows/windows.yml/badge.svg)](https://github.com/wifi75/Aurora/actions/workflows/windows.yml)
[![Rust](https://img.shields.io/badge/Rust-1.100%20%C2%B7%20edition%202024-000000?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Axum](https://img.shields.io/badge/API-Axum%200.8-1A1A1A)](https://github.com/tokio-rs/axum)
[![Tokio](https://img.shields.io/badge/Async-Tokio%201.54-1A1A1A)](https://tokio.rs)
[![SQLite](https://img.shields.io/badge/DB-SQLite-003B57?logo=sqlite&logoColor=white)](https://www.sqlite.org)
[![Tauri](https://img.shields.io/badge/Desktop-Tauri%202-24C8DB?logo=tauri&logoColor=white)](https://tauri.app)
[![React](https://img.shields.io/badge/UI-React%2019-61DAFB?logo=react&logoColor=black)](https://react.dev)
[![TypeScript](https://img.shields.io/badge/TypeScript-7.0-3178C6?logo=typescript&logoColor=white)](https://www.typescriptlang.org)
[![Vite](https://img.shields.io/badge/Build-Vite%208-646CFF?logo=vite&logoColor=white)](https://vite.dev)
[![WebGPU](https://img.shields.io/badge/Waterfall-WebGPU%20%2B%20WebGL2-005A9C)](https://developer.mozilla.org/docs/Web/API/WebGPU_API)
[![Lingue](https://img.shields.io/badge/Lingue-8-FF5C7A)](app/src/i18n)
[![Test](https://img.shields.io/badge/Test-3111%20Rust%20%C2%B7%202528%20UI-3FD6C8)](#sviluppo)
[![SemVer](https://img.shields.io/badge/SemVer-2.0.0-3F4551)](https://semver.org/lang/it/)
[![Keep a Changelog](https://img.shields.io/badge/Changelog-Keep%20a%20Changelog-E05735)](CHANGELOG.md)
[![Manutenzione](https://img.shields.io/badge/Mantenuto-s%C3%AC%20(2026)-brightgreen)](CHANGELOG.md)
[![Licenza](https://img.shields.io/badge/Licenza-GPL--3.0-blue)](LICENSE)

*Dedicated to Aurora, my daughter: the light this program is named after.* ♥

**English** · [Italiano](README.it.md) · [Deutsch](README.de.md) · [Français](README.fr.md) · [Español](README.es.md) · [Português](README.pt.md)

🌐 **[Website](https://aurora.iu3wjq.com)**

📘 **Manual:** [PDF manual (English)](https://aurora.iu3wjq.com/manuals/aurora-manual-en.pdf) · [online guides](https://aurora.iu3wjq.com/en/docs/) · inside Aurora: menu **Guide** (`#/guida`) — also in Italian, German, French, Spanish, Dutch, Russian, Japanese and Chinese on the website.

> 🙏 **Special thanks to ON7KEC (Luc)**: his commitment to thoroughly testing every release, along with his ideas, assistance, tips and debugging efforts, are a great help to bring Aurora where it stands today. See [SOSTENITORI.md](SOSTENITORI.md).

> ### Download Aurora
> [![Download](https://img.shields.io/badge/Download-Aurora--Setup.exe-1E90FF?logo=windows&logoColor=white)](https://github.com/wifi75/Aurora/releases/latest/download/Aurora-Setup.exe) [![Download](https://img.shields.io/badge/Download-Aurora--Linux--x86__64.AppImage-FCC624?logo=linux&logoColor=black)](https://github.com/wifi75/Aurora/releases/latest/download/Aurora-Linux-x86_64.AppImage) [![Download](https://img.shields.io/badge/Download-Aurora--Linux--amd64.deb-A81D33?logo=debian&logoColor=white)](https://github.com/wifi75/Aurora/releases/latest/download/Aurora-Linux-amd64.deb) [![Download](https://img.shields.io/badge/Download-Aurora--macOS.dmg-000000?logo=apple&logoColor=white)](https://github.com/wifi75/Aurora/releases/latest/download/Aurora-macOS.dmg) [![latest](https://img.shields.io/github/v/release/wifi75/Aurora?label=latest)](https://github.com/wifi75/Aurora/releases/latest)
>
> Version 0.11.284 was checked with [VirusTotal](https://www.virustotal.com) (about 70 antivirus engines) and Windows Defender: no antivirus flags it ([report](https://www.virustotal.com/gui/file/863f1515768af8a8d025c28edd7cf228e744abaa07862b547093f40dab6a3c17)).
>
> **[Windows installer (latest version)](https://github.com/wifi75/Aurora/releases/latest/download/Aurora-Setup.exe)** · [Latest release page](https://github.com/wifi75/Aurora/releases/latest)
>
> [![Linux](https://img.shields.io/badge/Guide-Linux-E95420?logo=ubuntu&logoColor=white)](https://github.com/wifi75/Aurora/blob/main/docs/linux.en.md)
>
> 🐧 **[Linux (not tested by the author, no support): AppImage, .deb or one-command build](https://github.com/wifi75/Aurora/blob/main/docs/linux.en.md)**
>
> 🍓 **[Raspberry Pi / ARM 64-bit: Aurora-Linux-aarch64.AppImage and Aurora-Linux-arm64.deb](https://github.com/wifi75/Aurora/blob/main/docs/raspberry.en.md)** — Raspberry Pi 5 recommended with 4 GB or more; Pi 4 is at the limit; 64-bit system required. Not yet tested on a real Raspberry Pi.
>
> 🍎 **[macOS (not tested by the author, no support): Aurora-macOS.dmg for Apple Silicon and Intel](https://github.com/wifi75/Aurora/releases/latest/download/Aurora-macOS.dmg)** — not signed by Apple: on first launch right-click › Open (or `xattr -cr /Applications/Aurora.app`). For CAT install Hamlib with `brew install hamlib`. Updates install from inside the app (“Install and restart”), as on Windows: keep Aurora in Applications, not opened from the .dmg; on the first start after an update macOS may ask for confirmation again, because Aurora is not signed by Apple.

A new kind of multimode ham radio station (FT8, FT4, JT65, JT9, JT4, Q65, MSK144, FST4, FST4W, WSPR, JTTY, PSK31/PSK63/QPSK31, RTTY, CW, Olivia, Contestia, Throb, Amtor FEC, MT63, SSTV and satellites): a striking interface, QSO automation and remote control from your phone. It has its own decode and transmit engine; Aurora is brain, engine and screen.

Design and development: Tiziano Cassone (IU3WJQ)

## Status

Version 1.6.56: own multimode engine (FT8, FT4, JT65 A/B/C, JT9, JT4 A–G, Q65, MSK144, FST4, FST4W, WSPR and JTTY) with receive and transmit, CAT for all radios and a radio display, plus pages for PSK31/PSK63, RTTY, CW, Olivia, Contestia (and SSB for logging and phone contests), SSTV and Satellites.

- **1.6.56**: Automation has a new «Already worked» box, off by default (#255); the period separator row shows time, UTC date and band (#258); in CW the bottom bar has RST, Name, QTH and a «Log» button (#254)
- **1.6.55**: in the period separator row the band now appears next to the time (#258); in FT8/FT4 the same callsign on the same band within 10 minutes is no longer logged twice (#261)
- **1.6.54**: new option “Keep the list when the frequency or band changes” (#258); the RTTY shift and baud lists open upwards (#257); “Callsign” field always visible in CW (#254); new PSK125 mode (#260).
- **1.6.53**: CW by the DTR/RTS line: the speed (+/- keys, `<WPM>` macro) now changes also during the QSO (#254).
- **1.6.52**: no 73 after the RR73 of a Fox line even when the decode finishes late (#254).
- **1.6.51**: the photo of the station in QSO (QRZ.com / HamQTH) can be dragged anywhere and put in a separate window, also on a second screen.
- **1.6.50**: Log page: optional box «PSK31/PSK63 in the MODE field (for EasyLog)» for logging programs that do not read the ADIF submode (#251).
- **1.6.49**: CW through the DTR or RTS line of a COM port (Windows, #250); optional wide RTL-SDR radio spectrum in Satellites (#191); «Open bands» can be hidden (Settings › Appearance and alerts › Windows); no 73 after the RR73 of a Fox line (#254); Add QSO now has the high bands such as 13cm for QO-100 (#253); GridTracker always gets your current locator.
- **1.6.48**: SSTV: the automatic tuning (AFC) now moves only with good sync pulses, so on weak or fading signals it no longer slides up by about +100 Hz during a picture (#244).
- **1.6.47**: window layouts with a name: coloured buttons in the bar and management in Settings (#247, optional); Linux now carries the same Hamlib as Windows, built from the official source, so newer radios like the FTX-1 appear (#246); new option «Write only the radio frequency in the log» (#248, off by default).
- **1.6.46**: Satellites: new Spectrum card with the received audio (#191); macros: `<ACQDELAY:8s>` with the «s» and macro names in any letter case (#245); readable country and distance with the full row tint.
- **1.6.45**: SSTV: on weak signals the automatic tuning (AFC) can no longer drift far from the value measured at the start of the picture (#244).
- **1.6.44**: SSTV: the automatic tuning (AFC) no longer runs away on dark pictures (#244).
- **1.6.43**: SSTV: steadier automatic tuning (AFC) on weak signals (#244).
- **1.6.42**: transverter: a «Transverter in use» switch on each row, so Aurora converts what the radio reads even if the radio is already on the IF (#197).
- **1.6.41**: SSTV: templates now show a preview picture, click one to load it onto the picture ready to send (#243); message lists: a «Small» size for the separator between periods (#240).
- **1.6.40**: SSTV: the radio goes back to the last SSTV frequency used; if the radio's frequency is not known yet when a page opens, the radio is no longer moved (it could jump to the last FT8 band, #242).
- **1.6.39**: message lists: size and colour of the separator between periods; the call-sign pop-up (LoTW, country) now appears right under the call also when the text size is not 100 % (#240); the time label of the waterfall period line stays aligned.
- **1.6.38**: Automations: the caps «replies in a row without a QSO» and «replies per day» are now set in the Automations page; with a contest active the Automations stay off (contests are operated with the operator present); new FT4 Field Day contest rules; thicker period start line in the waterfall; more Windows fonts; installer advice about the antivirus (#239, #240).
- **1.6.37**: rotator, the COM port is no longer busy after a restart because of a leftover rotctld (#237).
- **1.6.36**: redesigned Audio page, with a summary of which card is used for receiving, transmitting and alerts, and a choice of card for the sound alerts; SSTV: after “Tone only” you stay on Transmit (#235).
- **1.6.35**: the update no longer gets stuck with Avast (the small window sits at the top right and is not always on top; SSTV example photos in the “esempi” folder); “protected by the system” texts; Linux guides with the passwords in the keyring.
- **1.6.34**: on Linux the passwords of the services (eQSL, LoTW, Club Log, QRZ…) are now saved in the system keyring (#198); after your RR73/73 Aurora no longer sends the report again (#232); the LoTW access test accepts LoTW's Status Report (#231).
- **1.6.33**: in the contest “File for the sponsor” window, “Save the file” now opens “Save as” in the Windows program and tells you where the Cabrillo, EDI or ADIF was put (#229); from a browser or phone it is downloaded as before.
- **1.6.32**: the Guide now explains how to adapt Aurora to a small screen (laptop): text size from 60% to 160% (Settings › General › Text size, or Ctrl +, Ctrl −, Ctrl 0), the automatic size at start-up, and “Panels shown” to remove the panels you do not use (#228); minor bug fixes (a warning repeated in the log now appears once).
- **1.6.31**: DX Cluster panel: the filter bar is shorter (Band, Mode, “New only” and search); Spotter, “My spots”, “No skimmers” and “Open the mode page” moved to the “DX Cluster options” window, with a note at the top when one is on (#226); minor bug fixes.
- **1.6.30**: the Tx audio warning (outside 200-2700 Hz) now tells where the signal really reaches, so it no longer looks wrong with a Tx at 2673 Hz (#225); minor bug fixes.
- **1.6.29**: SSTV: the 1200 Hz sync peak is clearly visible in the tone histogram, with its own limited scale (“×gain” label), a held peak and a green marker; without sync the noise is not boosted (#218); minor bug fixes.
- **1.6.28**: Transmit panel: red “FOX” label and, on protected frequencies, a warning with a “Turn Fox off” button (#219, #220, #223); a detached window put back in place no longer reopens at every start (#222); SSTV: a noisy but continuous signal no longer closes the picture after 2 s of dirty lines, brightness and contrast start at 115 %, partial pictures stay in their place in “Received” (#218, #221); minor bug fixes.
- **1.6.27**: SSTV: with SSTV listening on, the AUTO input volume adjustment stays still, and with weak signals the picture is no longer abandoned because of a few seconds of fading (#218); minor bug fixes.
- **1.6.26**: SSTV: “Brightness” and “Contrast” sliders for the received picture, under “View” in the left menu, with “Reset brightness”; they only change the view, the saved file stays as it is (#218); minor bug fixes.
- **1.6.25**: Automations: new option “Also answer stations closing a QSO (73 / RR73 as a CQ)”, off by default (#214); Log: ADIF import can update the confirmations of QSOs already present, off by default (#213), and in the Windows program opens the Windows “Open file” window (#200, #213); RTL-SDR: “Automatic gain” is set by Aurora on the IQ samples instead of the chip AGC that saturated (#191); Hamlib Dummy: PTT on RTS/DTR switches again (#216); minor bug fixes.
- **1.6.24**: Automations: a DX answering someone else is released and no longer called again when Enable Tx is switched back on, and in “Answer CQs” switching Enable Tx back on no longer starts a CQ (#200, #214); Auto Hound no longer takes a normal station answering my call from below 1000 Hz for a Fox (#200); RTL-SDR: the “unsupported tuner” error reports the bytes read at the two I2C addresses (#199); minor bug fixes.
- **1.6.23**: new “Log statistics” tab in Statistics (PC only): Year, Band and Mode filters, totals, DXCC countries, confirmed and farthest QSO, QSOs by month, band and mode, DXCC/WAZ/WAS awards, LoTW/QRZ.com/eQSL/paper confirmations and a day × UTC hour heat map; the “QSO logged” sound now always plays from the main window (#209, #210).
- **1.6.22**: FT8: optional “SNR like WSJT-X” (off by default); Log: list of QSOs not imported from an ADIF file (with CSV), total of QSOs next to the title, decode list of 100–1000 lines; right click on the Auto key to choose “Answer CQs” or “Call CQ”; SDR (beta): R828D dongles that are not a Blog V4 lock again, SoapySDR finds the receivers with PothosSDR and no longer closes Aurora; IC-820H: small knob clicks stay; Band activity: readable filters and columns in a narrow window; minor bug fixes.
- **1.6.21**: Automations: new switch “While I call CQ, answer only stations replying to me” (on by default, like WSJT-X), the closing 73 is no longer replaced and a QSO in progress is no longer interrupted; Digital modes: the lit AutoCQ key and Esc (once) turn Auto CQ off; Q65 period bar follows the submode; SDR (beta): clear message when the tuner PLL does not lock, SoapySDR as a second library (Beta, off by default); IC-820H more stable while turning the knob; lower phone waterfall; minor bug fixes.
- **1.6.20**: Automations send the 73 of the closing QSO before answering another CQ; JTTY transmits again; horizontal waterfall for MSK144 (time left to right, frequency vertical, like the WSJT-X fast graph); Tx6 DX/IOTA/POTA buttons can be edited again; more stable transmit Doppler with the IC-820H; RX window moves freely (also next to Band activity); DXCC count follows the country written in the log; adjustable squelch for analog SSTV; phone: listen to the PC's received audio (new, not yet tested on a real phone); minor bug fixes.
- **1.6.19**: Digital modes: the “Transmission interrupted” message now says why (also in the log); more complete support package (last hour of traffic with callsigns hidden, automations and PC memory); minor bug fixes.
- **1.6.18**: SDR (beta) free tuning without a radio (100 kHz to 1.766 GHz) and free frequency with the radio connected (not yet tested with a real dongle); RX window visible again with the Log on the second screen; minor bug fixes.
- **1.6.17**: CAT with Hamlib stable again after a slow radio reply (wrong frequency, split not applied); SDR (beta) lighter (USB dongle search every 20 s); Tx6 CQ modifier: DX, IOTA, POTA by default, aligned buttons; more readable colours; minor bug fixes.
- **1.6.16**: RTL-SDR receiver as BETA (Settings › SDR (beta), off by default, not yet tried with a real dongle: testers welcome); SSTV: new MP73 mode; WSPR: correct country of the sender; Cat4OM: VFO B shown on the radio display (#196); phone: pairing kept when the browser loses the cookie; more readable selected menu item and coloured rows; minor bug fixes.
- **1.6.15**: new option “Compact rows” (Settings › Appearance › List and units, off by default) for lower message lists without separator lines; five new simple Guide pages (first FT8 contact, connecting the radio, first SSTV picture, glossary, seeing and hearing better) and Guide corrections; the <TUNE> macro command text says how it really works; minor bug fixes.
- **1.6.14**: FT8: double click on a DXpedition line “A RR73; B <DX> rpt” calls the DX between < >, as in WSJT-X (#193); Band activity keeps the QSO station’s latest message with “QSO messages only in the RX window” on (#193); new Guide page “My first CW QSO” and simpler macro and CW pages; Log: empty Country column filled from cty.dat; minor bug fixes.
- **1.6.13**: Band activity: the station you are calling no longer disappears from the list (#193); FT8: messages with /R are discarded outside contests, as in WSJT-X (#193); readable text on rows coloured by a connected program; SSTV: tidier picture viewer, "New / Clear all" with confirmation, frequency of the band in use instead of always 20 m, final FSK ID kept in slow modes, 17 new sample pictures; minor bug fixes.
- **1.6.12**: Frequency offset for transverters (Radio settings, off by default); NAVTEX receive-only on the text modes page (#191); FT8: false "CQ CALL/R GRID" decodes discarded as in WSJT-X (#193); SSTV Transmit preview redrawn when coming back from Receive (#189); minor bug fixes.
- **1.6.11**: Lighter waterfall on PCs with few processors: with "Slow PC" on or when the waterfall falls behind it is computed in a lighter way, decoding always gets all the audio (#186); minor bug fixes.
- **1.6.10**: SSTV Transmit tab with the same layout as Receive: large preview, spectrum and waterfall strip below, movable panels and "Reset layout" (#189); Guide updated; minor bug fixes.
- **1.6.9**: Satellites: Doppler no longer moves the radio with the page closed (#190); automatic FM data only on 144.500 (#188); SSTV Transmit tab: "Actual size" button (#189); support package with the Sequence settings (#182); minor bug fixes.
- **1.6.8**: SSTV Transmit tab: "+ Received picture" always takes the latest picture received; larger composition preview on wide screens (#189); minor bug fixes.
- **1.6.7**: RX window only keeps the DX's messages to others, Band activity and phone as in 1.6.5 (#173); messages to us with compound callsigns recognised; Transmit window: "Worked/✔" updated after each QSO, QSL card confirmations without Club Log, steadier LoTW badge (#187); Split Guide corrected; no false "crash" packages on Windows; minor bug fixes.
- **1.6.6**: RX window: the called station's lines addressed to others no longer disappear at our next transmission (#173); Transmit window: the DX "LoTW" badge comes only from the ARRL list and only for the sender (#187); "FM data on FM frequencies": the SSTV calling frequencies 144.500 and 432.500 MHz count as FM (#188); minor bug fixes.
- **1.6.5**: option, off by default, to see in the Transmit window whether the DX uses LoTW and whether it is already worked or confirmed (#187); option, off by default, to keep calling in a pile-up with the Tx/Rx Split switch alone (#182); no more false “crash” packages after an update; lighter on CPU and memory.
- **1.6.4**: with “Split: Rig”, if the radio does not accept split Aurora does not transmit in that period (notice “Transmission cancelled: split not applied”) and tries again the next period; with Hamlib it also checks that the radio is really in split.
- **1.6.3**: click the frequency digits at the top right to type a frequency, mouse wheel on the digit (option, off by default); option, off by default, to put the radio in data USB when switching to a digital mode, with Hamlib and TCI (#173).
- **1.6.2**: RX window keeps its lines (#173); Lorenzo closes when you untick it and hides with the X, reopening at once; “not confirmed = new” pills in the Band activity filter (#183); Band activity no longer empties with split (#185); steady callsign card and optional bearing estimate from the country’s centre (#184); split and TCI verified before transmitting; Wait and Call stays armed after a QRM stop, “DE <call> 73” starts the call, directed QRZ, optional Tx until 73 for MSK144/Q65. Tested with automatic tests, not yet on the air.
- **1.6.1**: Lorenzo opens as soon as you tick it, the Earth zooms out with the wheel, movable window, tidy bar, radar and dashboard in the free area, radar beam always turning; waterfall in compatibility mode (no graphics card) when WebGPU and WebGL2 do not work (#182).
- **1.6.0**: Lorenzo – Ham Radio Alert, an optional alert window (off by default) with NASA Earth, beam radar and awards dashboard, wanted and ignored lists, sound/voice/popup/phone rules per alert type, US states and Canadian provinces, band activity and solar indices; data FM written automatically on FM frequencies (option, #180); the three Tx6 CQ buttons can be edited; the waterfall tries again by itself instead of staying off (#182). Tested with automatic tests, not yet on the air.
- **1.5.9**: SSTV transmit tab shows the spectrum and waterfall of the outgoing signal; “Cleaned” view live while receiving and a more responsive analog tuning graph; reception closes at once when the signal ends; “Save” of the cleaned picture fixed; grid-aligned SSTV boxes and a wider side menu; FM and data FM modes written to the radio (#180); “no radio connected” warning shown once (#179); cluster filter menus visible again; HamDRM output 1.5 dB stronger. Tested with automatic tests, not yet on the air.
- **1.5.8**: optional POTA self-spot for activators; POTA hunting may call again a station that changed park; JTAlert callsign colours and more tolerant UDP requests. Tested with automatic tests, not yet in the field.
- **1.5.7**: digital SSTV (HamDRM) tuning box with spectrum, waterfall and pilot markers; SSTV menu and content centred in wide windows; «Clean» view fixed; thumbnail strips with small arrows; switched-on toggle buttons easier to see; input level AUTO also rises at very low volume.
- **1.5.6**: SSTV page with a single side menu (Transmit | Receive, frequency in kHz, mode, view, send), one status line, 4:3 picture, movable and resizable panels with «Reset layout», listening always on; CI-V address also in hexadecimal (B2, B2h, 0xB2).
- **1.5.5**: SSTV composer with macros, drag-to-reorder layers, hidden layers and the received picture dragged in; clearer SSTV tuning histogram; one-line SSTV transmit bar; digital SSTV (HamDRM) compatible with QSSTV and EasyPal, with reception indicators and advanced options; FT8/FT4 CQ modifier with three quick choices; Digimodes “Enter QSO” with extra fields, Save and Clear; SSTV “Clean” no longer spoils good pictures.
- **1.5.1–1.5.4**: QSL Manager in a separate window (second screen); message cards with a visible, clickable link; digital SSTV only on IARU R1 frequencies; at start-up a donation poster (at most 4 times, never during TX or a QSO, never on the phone). 1.5.3: signed author messages with 20 designs, icon, more buttons and “Don't show again” (in Aurora and the tray); SSTV log with the right frequency; WSPR/FST4W band activity with filters; spot radio mode also with Cat4OM, TCI and OmniRig. 1.5.4: the update card no longer shows “connection is not private” on company networks.
- **SDR RTL-SDR (beta, off by default)**: receive with an RTL-SDR dongle on USB, without a radio or sound card: it becomes an audio input that follows Aurora's frequency and mode and feeds waterfall and decoders. Turn it on in Settings › SDR (beta) › Activation; testers welcome (“Send SDR report” and a GitHub issue).
- **Station**: message list as in JTDX (country with flag, distance, rows coloured by type, called callsign and calls directed at you highlighted), WebGPU/WebGL2 waterfall with draggable Rx/Tx bars, Tx1–Tx6 with the QSO phase, band and mode bar (FT8/FT4) with switching from the page.
- **Caller queue**: right-click on a calling station to queue it (an «IN CODA» tag with its position); once the QSO is logged Aurora answers the first in line; the «Risp. a tutti» switch queues whoever calls you automatically; «Canc DX» stops transmission immediately. Own engine only.
- **Modes**: FT8, FT4, JT65 (sub-modes A/B/C with period averaging, for EME), JT9, JT4 (A–G), Q65, MSK144 (5/10/15/30 s and «Sh» messages), FST4 and FST4W (periods from 15 s to 30 min), WSPR-2 (beacon with Tx percentage), JTTY (keyboard-to-keyboard 4-GFSK at 31.25 baud, 1.888 s frames, with Run / S&P / Chat buttons and F1-F8 macros; callsign labels on the waterfall, a click sets DX Call and optionally the Tx frequency; from WSJT-X 3.3.0) from the selector, plus the PSK31/PSK63/QPSK31, RTTY, CW, Olivia, Contestia, Throb, Amtor FEC, MT63, SSTV, WEFAX (weather charts, receive only) and Satellites pages (tracking, Doppler, rotator); «JT65+JT9» switch to decode them together (after changing mode allow one to two minutes); Fox/Hound (also UltraFOX) with frequency hops and «Filtro» (it decodes only ±60 Hz around Rx, ±290 Hz in Hound, in FT8); SWL mode as in JTDX. Status and parity with JTDX in `docs/2026-10-26-jt65-jt9.md` (documentation in Italian).
- **SSB and phone contests**: SSB mode with a three-column view (log, QSO entry on one row, DX Cluster) and phone contests; a direct band bar with the IARU R1 frequencies.
- **Macros and rotator**: the macro bar has a gear button, Ctrl/Shift rows and a choice of button font; the rotator is smaller and movable, and a click on the compass rose steers it.
- **Contest log**: the log of the contest shows the exchange sent and received (serial, state or section) in two columns chosen with the pencil; the first-run guide no longer shows station warnings while you are still filling it in.
- **Support package**: the package Aurora sends to whoever develops it now carries the commands sent to the radio with the answers, the radio settings and status, the PC, the audio, the window, the latest page errors and a summary of the log (always without personal data); on Icom radios without a data mode in Hamlib (IC-756PRO) Aurora no longer takes the radio out of USB-D.
- **Icom IC-756PRO**: with Hamlib the radio no longer ends up on VFO B after restarting Aurora (the VFO B is not read any more when the radio does not say which VFO it is on).
- **QSO and commands**: the PTT no longer switches on and off at the end of a QSO when the last message of the DX is decoded late (a transmission that has started is let finish, as in WSJT-X), and the buttons of the Commands window show their whole bottom border.
- **Logger32**: the Guide explains the UDP map (port 2237), how to open it and how to diagnose it.
- **RTTY**: the «Diddle while waiting» choice (on by default): the RX/TX button at the bottom puts the station on the air even with an empty box and sends the diddle like MMTTY and fldigi; it is switched off in the settings.
- **CW over TCI**: new CW output «TCI (radio CWX)», with the TCI command `cw_macros` (Flex, ExpertSDR).
- **WSPR and FST4W**: beacon with power, «Tx Pct» and optional upload of the spots to WSPRnet, off by default. Everything is in Settings › Modes › WSPR · FST4W; the decode options of WSJT-X are in Settings › Modes › FT8 · FT4 › Decoding (and in the JT65 · JT9 · FST4 and VHF · EME pages).
- **JTDX-style controls**: AutoSeq, 1 QSO, Risp B4, Bypassa, Salta Tx1, Periodo Tx, AutoTX, Abilita Tx, Tx/Rx Split, Tx/Rx frequencies with copy, Canc DX; double-clicking a message sets the DX, chooses the message to start with and turns Abilita Tx on, so Aurora calls it in the right period (option «Double click: answer the station» in Settings › Modes › FT8 · FT4 › Messages and filters; with it off a double click only selects). AutoTX: turning it on also turns Abilita Tx on, and when a QSO ends the CQ starts again by itself only if it is on.
- **Transmission**: CQ, free message, Tx frequency, vertical Pwr level, STOP TX always active (discreet at rest, full while transmitting); the Esc key does the same (it switches the Automations and Abilita Tx off; AutoTX and AutoSeq stay as they are). It has no option: it is always enabled (STOP TX, the caps and the automations switched off by default remain).
- **Automations**: replies to CQs with something new; they start switched off and in dry-run mode, with caps, dead-man and STOP.
- **Settings by topic**: a tree with five families (Station, Modes, «Log, cluster and services», Look and alerts, Access and support) plus the About page, with pages such as Radio (CAT and PTT), Waterfall, Sequence, Log and services and Connected programs; search across every item, errors shown next to the field.
- **Eight languages** (Italian, English, German, French, Spanish, Portuguese, Dutch, Russian) and a tooltip on every control.
- **Help and statistics**: short in-app help in seven languages; Statistics page with awards, QSOs per band and missing countries; your own transmitted messages appear as `Tx` rows.
- **DX Cluster, clock, log**: DX Cluster window (public or your own telnet servers; if they are all down, spots from the web via DX Summit or HamQTH; double-click = the radio goes to the spot frequency; Split DX: with «UP 5», «5UP» or «QSX» in the comment a double-click puts the radio in split on VFO B; Mode column also for CW and SSB, from the IARU Region 1 band plan when the comment does not say), NTP client with clock indicator, read-only Log4OM2 Log window.
- **Station tools**: input audio level with slider and AUTO on the Windows recording volume, history of received messages (30 days, searchable), cluster spots on the waterfall, automatic diagnostics (clock, audio, callsign), Propagation page with PSK Reporter and hamqsl.com (**on from the factory, can be switched off**) and the DX Map (below).
- **DX Map** (GridTracker-style): 15 backgrounds, automatic night map, greyline with twilight, Sun and Moon, fading on-air stations colored by status, animated arc lines, worked and confirmed squares by band and mode, click for square, distance, country and CQ/ITU zones, propagation heat map from PSK Reporter with lines to who receives you, customizable «Who calls whom» lines, on-air squares QSX/CQ/CQDX/QRZ with legend; detachable to another screen.
- **Radio**: radio display at the top with the extended display (second VFO, meters, PRE/ATT, AGC, NB/NR/notch, gains, RIT/XIT), every item can be switched on in Settings › Station › Radio (CAT and PTT); the waterfall follows the radio's filter width read over CAT; an orphaned rigctld shuts itself down; on Windows “Restore Hamlib” downloads rigctld again if the antivirus removes it.
- **DXpeditions**: NG3K calendar (Online services, off by default) next to the CQs: on the air, heard now, upcoming and history; next to the country the QSL route (LoTW, OQRS, manager).
- **Settings**: tree of families and pages with search, «?» with an explanation on every item, About page (version, author, licence, links). They open only on the PC where Aurora runs (program window or localhost), not from a phone or another device connected to the IP address.
- **Phone**: PWA on the same network, with the Station page in tabs and finger-sized buttons (screens up to 640 px); pairing with a code (duration decided by you) or code-free access for testing.
- **Logs and integrations**: direct upload to Wavelog/Cloudlog, ClubLog, QRZ.com and LoTW (TQSL); UDP integrations with multicast and per-program options, N1MM XML; ADIF export page with «Save as».
- **From WSJT-X 3**: a7/a8 decoding and multithread FT8, Wait and Reply/Call, band hopping, full duplex, Fox verification (OTP), Tx block over UDP, stop on high SWR, unencodable messages blocked, WSJT-X 3 filters, Hamlib 4.7.2.
- **OmniRig and Cat4OM**: OmniRig is driven directly via COM like WSJT-X (no PowerShell, no «access denied», faster PTT); native Cat4OM lets Aurora and Log4OM control the same radio at the same time (group and port found automatically from the 17300 management port, like Decodium) (Settings › Station › Radio (CAT and PTT)); Rig/Fake It split also with OmniRig and TCI; adjustable Tx delay (0-0.5 s); if the COM port is busy, Aurora says which program holds it.
- **Decoders aligned with WSJT-X 3.3**: FT8 (Rx-frequency priority, OSD 4 for QSO replies, a priori for /P and compound callsigns), FT4 (WSJT-X candidate search), Q65 (averaging with the QSO list, drift correction) JT65/JT9 (WSJT-X thresholds, Rx window), MSK144, FST4/FST4W and WSPR.
- **JTTY** (from WSJT-X 3.3.0): keyboard-to-keyboard chat in 4-GFSK at 31.25 baud with 1.888 s frames, under the digital modes, with Run / S&P / Chat buttons and F1-F8 macros. CQ and «CALL:» callsigns appear as labels on the waterfall; a click sets DX Call and, if you choose, the Tx frequency. To be tested on air against WSJT-X 3.3.0; the receiver is simplified.
- **Aligned with WSJT-X 3.3.0 beta 11**: WSPR (more reliable OSD and a fifth weak-signal recovery step), TCI (more robust split handling) and Q65 EME with Cabrillo from the ADIF log.
- **«Open bands»**: PSK Reporter in real time over an encrypted connection (TLS, on by default, can be turned off in Settings › Online services), an azimuth column for each row, automatic reconnection if the server goes silent, and credit to PSK Reporter with a link to pskreporter.info.
- **Installer in seven languages** (Italian, English, German, French, Spanish, Portuguese, Dutch); the interface is in eight languages: Dutch and Russian are first versions, under review.
- **Display and cluster**: Yaesu FT-2000 and Icom IC-7610 style radio displays; NG3K DXpeditions highlighted in the DX Cluster in a colour of your choice; live waterfall preview in the settings; always-on crash diagnostics.
- **Contest (beta)**: dedicated page with 23 FT8/FT4 and VHF contests (rules and yearly dates) plus a «Personalizzato» one that you set up yourself, contest sequencing as in WSJT-X, live dupes, points, multipliers and projected score, category and operators, log with Cabrillo, EDI and ADIF.
- **Text-mode contests (RTTY, PSK, CW)**: 90 contests still held, each a readable `.contest` file with its rules (`[Score]`, plus a sandboxed `[Script]` for special cases) and its macros; live score, dupes, missing multipliers and the value of a callsign as you type it; import and export a contest (.zip) to share it. Macro commands such as `<PREVNRS>` and `<QSOBEFORETIME>` come from the contest log; Aurora never starts external programs (`<EXEC:...>` is removed). A daily automatic backup of settings, log, macros and contests is kept in `copie-automatiche` (last 28).
- **UltraFOX**: Aurora's own Rust implementation with the AQP-127 polar code (implementation by Tiziano Cassone IU3WJQ; tables and algorithm by Nico Palermo IV3NWV, used with his permission), compatible with WSJT-X SuperFox (transmit and receive). Experimental.

What is missing: `docs/mancante.md`. Results of the tests with JTDX: `docs/fase0-rapporto.md` (documentation in Italian).

## Installation (Windows)

The easiest way: the installer `Aurora_X.Y.Z_x64-setup.exe` (tray application, start with Windows and signed updates). How to install, where the data lives and how to make a release: `docs/installer-windows.md` (documentation in Italian).

**Requirements** (indicative, being verified): Windows 10 or 11, 64-bit. Minimum for FT8 and single-channel CW: 2-core processor and 4 GB of memory. Recommended for BIGScan (whole-band decoding) and CW with the 1000 Hz wide filter on a busy band: 4 cores and 8 GB. Measured on a recent desktop processor, the CW decoders use about 2% of one core and BIGScan with 30 CW stations about 14% (`docs/prestazioni-cw.md`); on slow PCs or PCs that get hot, Power saving reduces BIGScan by itself (Guide, “Slow PC or one that gets hot”).

## Quick start (Windows)

```
.\scripts\avvia-sviluppo.ps1 -Motore
```

This starts the core (port 8787) and the interface (port 5173) in a single Windows Terminal tab; with `-Motore` it uses Aurora's own engine on the sound card (`-Audio "USB Audio"` to pick it). Open the page **from the PC's IP address** (for example `http://192.168.1.225:8787`), not from `localhost`: it is the same address the phone uses.

To get the waterfall too, set `AURORA_AUDIO_DEVICE` (part of the audio input name, for example `USB Audio`): without it the waterfall stays empty.

To serve the built interface from the core (without the development server): `cd app && npm run build`, then start Aurora with `AURORA_UI_DIR=app\dist` and `AURORA_BIND=0.0.0.0:8787`.

### Connecting a phone

```
.\scripts\associa-telefono.ps1 -Porta 8787
```

It shows an 8-digit code and a QR; the code is valid for the time you decide in Settings › Access and support › Smartphone (default 10 minutes), is single-use and locks after five wrong attempts. No password: access is per paired device and is revoked from the list.

During tests you can switch on **code-free access** (Settings › Access and support › Smartphone, or `AURORA_OPEN_ACCESS=1`): it only applies to those on your home network, never to the internet or proxies, and can be switched off from the PC at any time.

### CAT: the radio for every model

In Settings › Station › Radio (CAT and PTT) you choose how to control the radio (frequency, mode, PTT, split): **Hamlib** through `rigctld` (over 300 models, the default) OmniRig (directly via COM) or the native Cat4OM; also TCI, FT-991 Link and Ham Radio Deluxe (HRD Rig Control). Named profiles, radio detection and real-time status. User guide and tests with a real radio in `docs/cat-radio.md` (documentation in Italian).

## Configuration

Environment variables (full list in `.env.example`): `AURORA_BIND`, `AURORA_DATA_DIR`, `AURORA_UI_DIR`, `AURORA_ENGINE` (`native` / `sim`), `AURORA_UDP_LISTEN`, `AURORA_UDP_FORWARD`, `AURORA_AUDIO_DEVICE`, `AURORA_HISTORY_DAYS`, `AURORA_CTY_PATH`, `AURORA_WORKED_ADIF`, `AURORA_RIG` (`none`, `omnirig`, `hamlib`), `AURORA_RIGCTLD`, `AURORA_EXPORT_UDP`, `AURORA_EXPORT_FILE`, `AURORA_TX_POWER`, `AURORA_PAIR_TTL_SECS`, `AURORA_OPEN_ACCESS`, `AURORA_TRUST_LOCAL`, `AURORA_AUTO_*`.
Display preferences (colours, filters, language, bands, macros) are kept in the browser; frequencies, schedule, automation rules, code duration and radio (`radio.json`: model, port, profiles) are kept in `data/`.

## Structure

```
core/crates/   aurora-core  udp-bridge  udp-hub  engine-jtdx  engine-sim
               dxcc (cty.dat)  audio-spectrum  logbook  qso-engine  qso-export
               rig-control  auth  remote-api  aurora
app/src/       pages  components  settings  lib  i18n  render  state  api
scripts/       avvia-sviluppo.ps1  associa-telefono.ps1
docs/          specification, plans, reports, API, mancante.md (in Italian)
```

## Documentation (in Italian)

- Specification: `docs/2026-10-24-aurora-design.md` · API: `docs/api.md` · UDP streams: `docs/udp-flussi.md`
- Plans: `docs/2026-10-24-aurora-piano*.md` · Reports: `docs/fase0-rapporto.md`, `docs/piano2-rapporto.md`, `docs/piano3-rapporto.md`, `docs/piano4-rapporto.md`
- What is missing: `docs/mancante.md` · Project memory: `memory.md` · History: `CHANGELOG.md`

<a id="sviluppo"></a>

## Development

```
cd core && cargo test --workspace      # 1686 core tests
cd app && npm install && npm test      # 839 interface tests
cd app && npm run build                # production build (tsc + vite)
cd core && cargo clippy --workspace --all-targets
```

On the PC where Aurora is running, run the core tests with `--target-dir target/testrun` (otherwise Windows locks `aurora.exe`).

## Support Aurora

Aurora is free and will stay free. If you find it useful and want to help its development, you can donate with PayPal:

[![Donate with PayPal](https://img.shields.io/badge/Donate_with-PayPal-00457C?style=for-the-badge&logo=paypal&logoColor=white)](https://www.paypal.com/donate/?hosted_button_id=MY55Q6GDQEH8L)

A heartfelt thank you to everyone who has already donated: your support matters. Supporters who wish so are thanked in [SOSTENITORI.md](SOSTENITORI.md).

## Code signing policy

Free code signing provided by [SignPath.io](https://signpath.io), certificate by [SignPath Foundation](https://signpath.org) (application submitted; until it is approved the Windows installer is not Authenticode-signed). Updates installed from inside Aurora are always verified with Aurora's own minisign key.

- Committers and reviewers: [Tiziano Cassone (wifi75)](https://github.com/wifi75)
- Approvers: [Tiziano Cassone (wifi75)](https://github.com/wifi75)
- Privacy policy: [docs/privacy.md](docs/privacy.md) (in Italian). Aurora sends anonymous error reports and an activity signal (about every 40 minutes while Aurora is open, with a use level) to its own service on Cloudflare; the error reports and the full statistics can be turned off in Settings › Access and support, while a minimal anonymous heartbeat (random installation code, version and use level, no callsign) is always sent to count the live installations. Nothing else is sent unless the user enables a service (log upload, cluster, spots).

## License

Aurora is free software, released under the **GNU General Public License version 3** (`GPL-3.0-only`: the own engine contains algorithms from JTDX and WSJT-X, released under GPL 3): full text in [`LICENSE`](LICENSE). Copyright (C) 2026 Tiziano Cassone (IU3WJQ). Third-party libraries and their notices are in [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md) and [`docs/licenze-terze-parti.md`](docs/licenze-terze-parti.md) (documentation in Italian).

If you use Aurora's code or tables in a project of yours, I kindly ask you to let me know by opening an issue on GitHub and to credit the author, Tiziano Cassone IU3WJQ.

Anyone who redistributes Aurora, even modified, must do so under the same licence and make the source available. The third-party libraries included in the interface (`leaflet` for the map, BSD-2-Clause licence, `world-atlas` and `topojson-client`, ISC licence; the map background tiles are from Esri and National Geographic, with their attribution on the map, and the other dependencies listed in `app/package.json` and `core/Cargo.toml`) keep their own licences.

Earth maps: NASA Earth Observatory (Blue Marble Next Generation, Black Marble), NASA images free to use with credit to the source; political map drawn by Aurora from Natural Earth data (public domain). See [`docs/mappe.md`](docs/mappe.md) (in Italian).

**Trademarks.** Aurora is an independent free software project by Tiziano Cassone IU3WJQ. It is not affiliated with, endorsed by or connected to FlexRadio Systems. FlexRadio™, SmartSDR™ and AURORA™ (the name of FlexRadio's transceiver series) are trademarks of their owners and are cited only to identify their products.
