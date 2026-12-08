//! L'agente di Aurora nel tray: lo stesso programma avviato con `--agente`, senza finestra e senza motore. Resta vicino all'orologio
//! anche con Aurora chiusa, apre Aurora con un clic e mostra in basso a destra la «cartolina» (con il suono) per le versioni nuove
//! e per i messaggi dell'autore. Controlla all'avvio e poi ogni ora. Con Aurora aperta non ripete gli avvisi: li mostra gia' Aurora.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, PhysicalPosition, RunEvent, WebviewUrl, WebviewWindowBuilder};

const REPO_API: &str = "https://api.github.com/repos/wifi75/Aurora/releases/latest";
const MESSAGES: &str = "https://aurora-rapporti.tizianocassone.workers.dev/v1/messaggi";
/// Gli stessi messaggi dal sito di Aurora (si prova per primo): raggiungibile anche dove `workers.dev` e' bloccato (Cina).
const MESSAGES_PORTAL: &str = "https://aurora.iu3wjq.com/rapporti/v1/messaggi";
const EVERY: Duration = Duration::from_secs(60 * 60);
const VERSION: &str = env!("CARGO_PKG_VERSION");

static CHECKING: AtomicBool = AtomicBool::new(false);

/// Le scelte della pagina «Agente nel tray» (Impostazioni), salvate da Aurora in `ui-settings.json`.
#[derive(serde::Deserialize, Clone)]
#[serde(default)]
pub struct Prefs {
    pub enabled: bool,
    show: std::collections::HashMap<String, String>,
    seconds: u32,
    #[serde(rename = "quietOn")]
    quiet_on: bool,
    #[serde(rename = "quietFrom")]
    quiet_from: String,
    #[serde(rename = "quietTo")]
    quiet_to: String,
}

impl Default for Prefs {
    fn default() -> Self {
        let show = [("news", "popup"), ("prop", "icon"), ("dxped", "popup"), ("daily", "off")].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Prefs { enabled: true, show, seconds: 10, quiet_on: false, quiet_from: "22:00".into(), quiet_to: "07:00".into() }
    }
}

impl Prefs {
    fn how(&self, kind: &str) -> &str {
        self.show.get(kind).map(String::as_str).unwrap_or("popup")
    }
    /// Adesso e' «non disturbare» (gli aggiornamenti e i messaggi dell'autore compaiono comunque).
    fn quiet(&self) -> bool {
        if !self.quiet_on {
            return false;
        }
        let now = local_minutes();
        let (Some(a), Some(b)) = (hhmm(&self.quiet_from), hhmm(&self.quiet_to)) else { return false };
        if a <= b { now >= a && now < b } else { now >= a || now < b }
    }
}

fn hhmm(t: &str) -> Option<u32> {
    let (h, m) = t.split_once(':')?;
    Some(h.trim().parse::<u32>().ok()? * 60 + m.trim().parse::<u32>().ok()?)
}

/// Minuti dalla mezzanotte, ora del PC.
fn local_minutes() -> u32 {
    #[cfg(windows)]
    {
        let mut t = unsafe { std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>() };
        unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
        u32::from(t.wHour) * 60 + u32::from(t.wMinute)
    }
    #[cfg(not(windows))]
    {
        0
    }
}

/// Le scelte attuali (di fabbrica se la pagina non e' mai stata toccata).
pub fn prefs() -> Prefs {
    let Some(base) = std::env::var_os("APPDATA") else { return Prefs::default() };
    let file = PathBuf::from(base).join("Aurora").join("ui-settings.json");
    let Ok(text) = std::fs::read_to_string(file) else { return Prefs::default() };
    let Ok(all) = serde_json::from_str::<serde_json::Value>(&text) else { return Prefs::default() };
    all.get("desktop")
        .and_then(|d| d.get("aurora-agente"))
        .and_then(|v| v.as_str())
        .and_then(|t| serde_json::from_str::<Prefs>(t).ok())
        .unwrap_or_default()
}

/// `true` se il percorso del programma di una voce di `NotifyIconSettings` e' Aurora (come il `-like '*aurora-desktop.exe'` di prima).
#[cfg_attr(not(windows), allow(dead_code))]
fn is_aurora_icon(path: &str) -> bool {
    path.to_lowercase().ends_with("aurora-desktop.exe")
}

/// Promuove l'icona di Aurora accanto all'orologio (chiave `NotifyIconSettings` di Windows 11, solo per questo utente): `IsPromoted`=1
/// nelle sottochiavi il cui `ExecutablePath` e' Aurora. Direttamente nel registro: prima passava da PowerShell nascosto, che gli antivirus
/// segnalano.
fn promote_icon() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW};
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let root_name = wide(r"Control Panel\NotifyIconSettings");
        let (path_value, promoted) = (wide("ExecutablePath"), wide("IsPromoted"));
        let mut root: HKEY = std::ptr::null_mut();
        // SAFETY: stringhe UTF-16 terminate da zero, buffer con la loro lunghezza; la chiave si chiude in fondo
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, root_name.as_ptr(), 0, KEY_READ | windows_sys::Win32::System::Registry::KEY_SET_VALUE, &mut root) != ERROR_SUCCESS {
                return;
            }
            let mut sub = Vec::new();
            for index in 0u32.. {
                let mut name = [0u16; 256];
                let mut len = name.len() as u32;
                if RegEnumKeyExW(root, index, name.as_mut_ptr(), &mut len, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) != ERROR_SUCCESS {
                    break;
                }
                sub.push(name[..len as usize].iter().copied().chain(std::iter::once(0)).collect::<Vec<u16>>());
            }
            for key in sub {
                let mut buffer = [0u16; 1024];
                let mut size = (buffer.len() * 2) as u32;
                if RegGetValueW(root, key.as_ptr(), path_value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buffer.as_mut_ptr().cast(), &mut size) != ERROR_SUCCESS {
                    continue;
                }
                let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
                if is_aurora_icon(&String::from_utf16_lossy(&buffer[..end])) {
                    let one: u32 = 1;
                    let _ = RegSetKeyValueW(root, key.as_ptr(), promoted.as_ptr(), REG_DWORD, (&one as *const u32).cast(), 4);
                }
            }
            RegCloseKey(root);
        }
    }
}

/// Avvia l'agente (non torna finche' non si sceglie «Esci»). Se un altro agente e' gia' acceso, esce subito.
pub fn run() {
    if !single_instance() {
        return;
    }
    let app = tauri::Builder::default()
        .setup(|app| {
            build_tray(app.handle())?;
            // AURORA_AGENTE_PROVA=1 mostra una cartolina di prova; con il nome di un tema (natale, anno, pasqua, aggiorna, servizio) la mostra con quel tema
            let prova = std::env::var("AURORA_AGENTE_PROVA").unwrap_or_default();
            if prova == "1" || matches!(prova.as_str(), "natale" | "anno" | "pasqua" | "aggiorna" | "servizio") {
                let h = app.handle().clone();
                let theme = if prova == "1" { String::new() } else { prova };
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(3));
                    show_card(&h, Card { kind: "Prova", title: "Cartolina di prova".into(), text: "Se la vedi, la cartolina funziona.".into(), main: "OK", main_action: "close", update: theme.is_empty(), theme });
                });
            }
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(20));
                let mut minutes = 0u64;
                loop {
                    // spento dalla pagina «Agente nel tray»: si toglie dall'avvio con Windows ed esce
                    if !prefs().enabled {
                        crate::set_agent_autostart(false);
                        crate::crash::exiting();
                        handle.exit(0);
                        return;
                    }
                    if minutes % (EVERY.as_secs() / 60) == 0 {
                        check(&handle, false);
                    }
                    minutes += 1;
                    std::thread::sleep(Duration::from_secs(60));
                }
            });
            // l'icona sempre in vista accanto all'orologio (Windows 11 la mette nella freccetta «^» finche' non la si promuove)
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_secs(8));
                promote_icon();
            });
            Ok(())
        })
        .build(tauri::generate_context!());
    let Ok(app) = app else { return };
    // chiudendo la cartolina il programma non esce: resta l'icona nel tray
    app.run(|_, event| {
        if let RunEvent::ExitRequested { api, code: None, .. } = event {
            api.prevent_exit();
        }
    });
}

/// Un solo agente per utente: un mutex con nome di Windows.
fn single_instance() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
        use windows_sys::Win32::System::Threading::CreateMutexW;
        let name: Vec<u16> = "Local\\AuroraAgente\0".encode_utf16().collect();
        // il mutex resta aperto per tutta la vita del processo (si chiude da solo all'uscita)
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return true;
        }
        unsafe { GetLastError() != ERROR_ALREADY_EXISTS }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// La lingua dei testi dell'agente: 0 it, 1 en, 2 de, 3 fr, 4 es, 5 pt. Quella scelta in Aurora (`aurora-lang` in `ui-settings.json`),
/// altrimenti quella di Windows, altrimenti l'inglese. Si rilegge a ogni cartolina, cosi' un cambio di lingua in Aurora vale subito.
fn lang() -> usize {
    lang_index(&lang_code())
}

/// Il codice della lingua da usare (`it`, `en`, `de`, `fr`, `es`, `pt`, `nl`, `ru`): quella scelta in Aurora, poi quella del sistema, poi `en`.
pub(crate) fn lang_code() -> String {
    let chosen = ui_lang_code();
    let code = if chosen.is_empty() { system_lang() } else { chosen };
    if ["it", "en", "de", "fr", "es", "pt", "nl", "ru"].contains(&code.as_str()) { code } else { "en".to_string() }
}

/// La lingua del sistema in due lettere (`it-IT` → `it`); vuota se non si sa.
fn system_lang() -> String {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
        let mut buf = [0u16; 85];
        // SAFETY: il buffer e' lungo quanto dichiarato (LOCALE_NAME_MAX_LENGTH = 85) e vive per tutta la chiamata.
        let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if n > 1 {
            let name = String::from_utf16_lossy(&buf[..(n as usize - 1)]);
            return name.split(['-', '_']).next().unwrap_or("").to_lowercase();
        }
        String::new()
    }
    #[cfg(not(windows))]
    {
        std::env::var("LC_ALL").or_else(|_| std::env::var("LANG")).unwrap_or_default().split(['_', '.', '-']).next().unwrap_or("").to_lowercase()
    }
}

/// Il codice della lingua scelta in Aurora (`it`, `en`, ..., anche `nl`); vuoto se non c'e' una scelta salvata.
pub(crate) fn ui_lang_code() -> String {
    let Some(base) = std::env::var_os("APPDATA") else { return String::new() };
    std::fs::read_to_string(PathBuf::from(base).join("Aurora").join("ui-settings.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("desktop")?.get("aurora-lang")?.as_str().map(|s| s.trim().trim_matches('"').to_string()))
        .unwrap_or_default()
}

/// Come `ui_lang`, ma con le otto lingue di Aurora (0 it, 1 en, 2 de, 3 fr, 4 es, 5 pt, 6 nl, 7 ru): per i messaggi di Windows che hanno anche l'olandese e il russo.
pub(crate) fn ui_lang8() -> usize {
    ["it", "en", "de", "fr", "es", "pt", "nl", "ru"].iter().position(|c| *c == lang_code()).unwrap_or(1)
}

fn lang_index(code: &str) -> usize {
    // una lingua che i testi dell'agente non hanno (anche l'olandese) vale l'inglese
    ["it", "en", "de", "fr", "es", "pt"].iter().position(|c| *c == code).unwrap_or(1)
}

/// I testi dell'agente nelle sei lingue di Aurora (it, en, de, fr, es, pt). `{v}` e' il valore da mettere dentro.
fn tr_in(lang: usize, key: &str) -> &'static str {
    let row: [&'static str; 6] = match key {
        "open" => ["Apri Aurora", "Open Aurora", "Aurora öffnen", "Ouvrir Aurora", "Abrir Aurora", "Abrir o Aurora"],
        "check" => ["Cerca aggiornamenti", "Check for updates", "Nach Updates suchen", "Rechercher des mises à jour", "Buscar actualizaciones", "Procurar atualizações"],
        "quit" => ["Esci dall'agente", "Quit the agent", "Agent beenden", "Quitter l'agent", "Salir del agente", "Sair do agente"],
        "err_tx" => ["Aurora sta trasmettendo: riprova a fine trasmissione.", "Aurora is transmitting: try again when the transmission ends.", "Aurora sendet gerade: nach dem Senden erneut versuchen.", "Aurora est en émission : réessaie à la fin de l'émission.", "Aurora está transmitiendo: inténtalo al terminar la transmisión.", "O Aurora está a transmitir: tenta de novo no fim da transmissão."],
        "err_local" => ["L'aggiornamento si avvia solo dal PC dove gira Aurora.", "The update can only be started on the PC where Aurora runs.", "Das Update startet nur auf dem PC, auf dem Aurora läuft.", "La mise à jour ne démarre que sur le PC où tourne Aurora.", "La actualización solo se inicia en el PC donde funciona Aurora.", "A atualização só arranca no PC onde corre o Aurora."],
        "err_noinstall" => ["Questa Aurora non sa installare gli aggiornamenti da sola.", "This Aurora cannot install updates by itself.", "Diese Aurora kann Updates nicht selbst installieren.", "Cette Aurora ne sait pas installer les mises à jour toute seule.", "Esta Aurora no sabe instalar las actualizaciones sola.", "Este Aurora não sabe instalar as atualizações sozinho."],
        "err_status" => ["Aurora ha risposto {v}", "Aurora answered {v}", "Aurora hat {v} geantwortet", "Aurora a répondu {v}", "Aurora ha respondido {v}", "O Aurora respondeu {v}"],
        "err_noresp" => ["Aurora non risponde.", "Aurora does not answer.", "Aurora antwortet nicht.", "Aurora ne répond pas.", "Aurora no responde.", "O Aurora não responde."],
        "k_update" => ["Aggiornamento", "Update", "Update", "Mise à jour", "Actualización", "Atualização"],
        "upd_ready" => ["Aurora {v} è pronta", "Aurora {v} is ready", "Aurora {v} ist bereit", "Aurora {v} est prête", "Aurora {v} está lista", "O Aurora {v} está pronto"],
        "upd_now" => ["Aggiorna ora", "Update now", "Jetzt aktualisieren", "Mettre à jour", "Actualizar ahora", "Atualizar agora"],
        "k_updates" => ["Aggiornamenti", "Updates", "Updates", "Mises à jour", "Actualizaciones", "Atualizações"],
        "uptodate" => ["Aurora è aggiornata ({v})", "Aurora is up to date ({v})", "Aurora ist aktuell ({v})", "Aurora est à jour ({v})", "Aurora está actualizada ({v})", "O Aurora está atualizado ({v})"],
        "uptodate_t" => ["Hai già l'ultima versione.", "You already have the latest version.", "Du hast schon die neueste Version.", "Tu as déjà la dernière version.", "Ya tienes la última versión.", "Já tens a última versão."],
        "fail" => ["Controllo non riuscito", "Check failed", "Prüfung fehlgeschlagen", "Vérification impossible", "Comprobación fallida", "Verificação falhou"],
        "fail_t" => ["GitHub in questo momento non risponde. Riprova tra qualche minuto: Aurora controlla comunque da sola.", "GitHub is not answering right now. Try again in a few minutes: Aurora checks by itself anyway.", "GitHub antwortet gerade nicht. In ein paar Minuten erneut versuchen: Aurora prüft ohnehin selbst.", "GitHub ne répond pas pour le moment. Réessaie dans quelques minutes : Aurora vérifie de toute façon toute seule.", "GitHub no responde en este momento. Inténtalo en unos minutos: Aurora comprueba sola de todos modos.", "O GitHub não responde neste momento. Tenta daqui a uns minutos: o Aurora verifica sozinho de qualquer forma."],
        "open_btn" => ["Apri", "Open", "Öffnen", "Ouvrir", "Abrir", "Abrir"],
        "never" => ["Non mostrare più", "Don't show again", "Nicht mehr zeigen", "Ne plus afficher", "No mostrar más", "Não mostrar mais"],
        "k_prop" => ["Propagazione", "Propagation", "Ausbreitung", "Propagation", "Propagación", "Propagação"],
        "storm" => ["Tempesta geomagnetica (K {v})", "Geomagnetic storm (K {v})", "Geomagnetischer Sturm (K {v})", "Tempête géomagnétique (K {v})", "Tormenta geomagnética (K {v})", "Tempestade geomagnética (K {v})"],
        "storm_t" => ["Le bande HF sono disturbate: meglio le bande basse e i segnali forti.", "The HF bands are disturbed: better the low bands and strong signals.", "Die KW-Bänder sind gestört: besser die unteren Bänder und starke Signale.", "Les bandes HF sont perturbées : mieux vaut les bandes basses et les signaux forts.", "Las bandas HF están perturbadas: mejor las bandas bajas y las señales fuertes.", "As bandas HF estão perturbadas: melhor as bandas baixas e os sinais fortes."],
        "ten" => ["12 e 10 metri aperti", "12 and 10 metres open", "12 und 10 Meter offen", "12 et 10 mètres ouverts", "12 y 10 metros abiertos", "12 e 10 metros abertos"],
        "ten_t" => ["Le condizioni di oggi danno buone le bande alte di giorno.", "Today's conditions give good high bands during the day.", "Die heutigen Bedingungen sind tagsüber gut für die hohen Bänder.", "Les conditions du jour sont bonnes sur les bandes hautes en journée.", "Las condiciones de hoy dan buenas las bandas altas de día.", "As condições de hoje dão boas as bandas altas de dia."],
        "dxped" => ["Domani parte {v}", "{v} starts tomorrow", "Morgen startet {v}", "{v} démarre demain", "Mañana empieza {v}", "Amanhã começa {v}"],
        "k_daily" => ["Riepilogo", "Summary", "Zusammenfassung", "Résumé", "Resumen", "Resumo"],
        "daily" => ["Ieri: {v} QSO", "Yesterday: {v} QSOs", "Gestern: {v} QSOs", "Hier : {v} QSO", "Ayer: {v} QSO", "Ontem: {v} QSO"],
        "daily_t" => ["{v} paesi diversi. Buoni DX anche oggi!", "{v} different countries. Good DX today too!", "{v} verschiedene Länder. Auch heute gutes DX!", "{v} pays différents. Bons DX aujourd'hui aussi !", "{v} países distintos. ¡Buenos DX también hoy!", "{v} países diferentes. Bons DX também hoje!"],
        "close" => ["Chiudi", "Close", "Schließen", "Fermer", "Cerrar", "Fechar"],
        "retry" => ["Riprova", "Retry", "Erneut", "Réessayer", "Reintentar", "Tentar de novo"],
        "start" => ["Avvio…", "Starting…", "Start…", "Démarrage…", "Inicio…", "Início…"],
        "s1" => ["Scarico", "Download", "Download", "Téléchargement", "Descarga", "Transferência"],
        "s2" => ["Controllo", "Check", "Prüfung", "Contrôle", "Control", "Verificação"],
        "s3" => ["Installo", "Install", "Installation", "Installation", "Instalación", "Instalação"],
        "s4" => ["Riavvio", "Restart", "Neustart", "Redémarrage", "Reinicio", "Reinício"],
        "left" => ["mancano {v} s", "{v} s left", "noch {v} s", "encore {v} s", "faltan {v} s", "faltam {v} s"],
        "p_opening" => ["Apro Aurora…", "Opening Aurora…", "Aurora wird geöffnet…", "J'ouvre Aurora…", "Abriendo Aurora…", "A abrir o Aurora…"],
        "p_preparing" => ["Preparo lo scaricamento…", "Preparing the download…", "Download wird vorbereitet…", "Je prépare le téléchargement…", "Preparando la descarga…", "A preparar a transferência…"],
        "p_downloading" => ["Scarico la versione nuova…", "Downloading the new version…", "Neue Version wird geladen…", "Je télécharge la nouvelle version…", "Descargando la versión nueva…", "A transferir a versão nova…"],
        "p_verifying" => ["Controllo la firma del pacchetto…", "Checking the package signature…", "Signatur des Pakets wird geprüft…", "Je vérifie la signature du paquet…", "Comprobando la firma del paquete…", "A verificar a assinatura do pacote…"],
        "p_ready" => ["Pacchetto pronto e firmato: avvio l'installazione…", "Package ready and signed: starting the installation…", "Paket bereit und signiert: Installation startet…", "Paquet prêt et signé : je lance l'installation…", "Paquete listo y firmado: iniciando la instalación…", "Pacote pronto e assinado: a iniciar a instalação…"],
        "u_title" => ["Aggiornamento di Aurora", "Updating Aurora", "Aurora wird aktualisiert", "Mise à jour d'Aurora", "Actualizando Aurora", "A atualizar o Aurora"],
        "u_close" => ["Chiudo Aurora…", "Closing Aurora…", "Aurora wird geschlossen…", "Fermeture d'Aurora…", "Cerrando Aurora…", "A fechar o Aurora…"],
        "u_install" => ["Installo la versione nuova…", "Installing the new version…", "Die neue Version wird installiert…", "Installation de la nouvelle version…", "Instalando la nueva versión…", "A instalar a nova versão…"],
        "u_reopen" => ["Riapro Aurora…", "Reopening Aurora…", "Aurora wird wieder geöffnet…", "Réouverture d'Aurora…", "Reabriendo Aurora…", "A reabrir o Aurora…"],
        "u_note" => ["Non spegnere il PC: Aurora si riapre da sola fra poco.", "Don't turn off the PC: Aurora reopens by itself shortly.", "PC nicht ausschalten: Aurora öffnet sich gleich von selbst wieder.", "N'éteignez pas le PC : Aurora se rouvre toute seule dans un instant.", "No apagues el PC: Aurora se vuelve a abrir sola en breve.", "Não desligue o PC: o Aurora volta a abrir-se sozinho daqui a pouco."],
        "u_start" => ["Avvio Aurora… la prima volta dopo un aggiornamento può richiedere fino a un minuto.", "Starting Aurora… the first time after an update it can take up to a minute.", "Aurora startet… das erste Mal nach einem Update kann es bis zu einer Minute dauern.", "Démarrage d'Aurora… la première fois après une mise à jour, cela peut prendre jusqu'à une minute.", "Iniciando Aurora… la primera vez tras una actualización puede tardar hasta un minuto.", "A iniciar o Aurora… a primeira vez depois de uma atualização pode demorar até um minuto."],
        "u_done" => ["Aurora aggiornata", "Aurora updated", "Aurora aktualisiert", "Aurora mise à jour", "Aurora actualizado", "Aurora atualizado"],
        "u_done_body" => ["Ora usi la versione {v}.", "You are now on version {v}.", "Du nutzt jetzt Version {v}.", "Vous utilisez maintenant la version {v}.", "Ahora usas la versión {v}.", "Agora usa a versão {v}."],
        "p_installing" => ["Aurora si chiude per installare l'aggiornamento e si riapre alla fine.", "Aurora closes to install the update and reopens when it is done.", "Aurora schließt sich, um das Update zu installieren, und öffnet sich danach wieder.", "Aurora se ferme pour installer la mise à jour et se rouvre à la fin.", "Aurora se cierra para instalar la actualización y se vuelve a abrir al terminar.", "O Aurora fecha-se para instalar a atualização e volta a abrir no fim."],
        "p_restart" => ["Aurora si sta riavviando…", "Aurora is restarting…", "Aurora startet neu…", "Aurora redémarre…", "Aurora se está reiniciando…", "O Aurora está a reiniciar…"],
        "p_failed" => ["Aggiornamento non riuscito.", "Update failed.", "Update fehlgeschlagen.", "Mise à jour impossible.", "La actualización ha fallado.", "A atualização falhou."],
        _ => return "",
    };
    row[lang.min(5)]
}


/// I testi dell'agente in russo (il russo non e' tra le sei lingue fisse delle tabelle sopra: `tr` lo cerca qui prima). Vuoto = nessun testo russo.
fn tr_ru(key: &str) -> &'static str {
    match key {
        "open" => "Открыть Aurora",
        "check" => "Проверить обновления",
        "quit" => "Выйти из агента",
        "err_tx" => "Aurora передаёт: повторите по окончании передачи.",
        "err_local" => "Обновление запускается только на ПК, где работает Aurora.",
        "err_noinstall" => "Эта Aurora не умеет устанавливать обновления сама.",
        "err_status" => "Aurora ответила {v}",
        "err_noresp" => "Aurora не отвечает.",
        "k_update" => "Обновление",
        "upd_ready" => "Aurora {v} готова",
        "upd_now" => "Обновить сейчас",
        "k_updates" => "Обновления",
        "uptodate" => "Aurora обновлена ({v})",
        "uptodate_t" => "У вас уже последняя версия.",
        "fail" => "Проверка не удалась",
        "fail_t" => "GitHub сейчас не отвечает. Повторите через несколько минут: Aurora всё равно проверяет сама.",
        "open_btn" => "Открыть",
        "never" => "Больше не показывать",
        "k_prop" => "Прохождение",
        "storm" => "Геомагнитная буря (K {v})",
        "storm_t" => "КВ-диапазоны возмущены: лучше низкие диапазоны и сильные сигналы.",
        "ten" => "Открыты 12 и 10 метров",
        "ten_t" => "Сегодняшние условия дают хорошие высокие диапазоны днём.",
        "dxped" => "Завтра стартует {v}",
        "k_daily" => "Итоги",
        "daily" => "Вчера: {v} QSO",
        "daily_t" => "{v} разных стран. Хорошего DX и сегодня!",
        "close" => "Закрыть",
        "retry" => "Повторить",
        "start" => "Запуск…",
        "s1" => "Загрузка",
        "s2" => "Проверка",
        "s3" => "Установка",
        "s4" => "Перезапуск",
        "left" => "осталось {v} с",
        "p_opening" => "Открываю Aurora…",
        "p_preparing" => "Готовлю загрузку…",
        "p_downloading" => "Загружаю новую версию…",
        "p_verifying" => "Проверяю подпись пакета…",
        "p_ready" => "Пакет готов и подписан: запускаю установку…",
        "u_title" => "Обновление Aurora",
        "u_close" => "Закрываю Aurora…",
        "u_install" => "Устанавливаю новую версию…",
        "u_reopen" => "Снова открываю Aurora…",
        "u_note" => "Не выключайте ПК: Aurora скоро откроется сама.",
        "u_start" => "Запуск Aurora… в первый раз после обновления это может занять до минуты.",
        "u_done" => "Aurora обновлена",
        "u_done_body" => "Теперь у вас версия {v}.",
        "p_installing" => "Aurora закроется для установки обновления и откроется снова по окончании.",
        "p_restart" => "Aurora перезапускается…",
        "p_failed" => "Обновление не удалось.",
        _ => "",
    }
}

/// Come `tr_in`, ma con il russo se e' la lingua scelta.
fn tr_for(lang: usize, key: &str) -> &'static str {
    if lang_code() == "ru" {
        let ru = tr_ru(key);
        if !ru.is_empty() {
            return ru;
        }
    }
    tr_in(lang, key)
}

fn tr(key: &str) -> &'static str {
    tr_for(lang(), key)
}

/// I testi della finestrina e della notifica dell'aggiornamento (copia di aiuto e Aurora riaperta), nella lingua scelta.
pub(crate) fn update_text(key: &str) -> &'static str {
    tr(key)
}

/// Un testo con il suo valore (`{v}`).
fn trv(key: &str, value: impl std::fmt::Display) -> String {
    tr(key).replace("{v}", &value.to_string())
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", tr("open"), true, None::<&str>)?;
    let check_now = MenuItem::with_id(app, "check", tr("check"), true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", tr("quit"), true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &check_now, &sep, &quit])?;
    let mut tray = TrayIconBuilder::with_id("aurora-agente").tooltip("Aurora").menu(&menu).show_menu_on_left_click(false);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(|app, event| match event.id().as_ref() {
        "open" => open_aurora(),
        "check" => {
            let app = app.clone();
            std::thread::spawn(move || check(&app, true));
        }
        "quit" => {
            crate::crash::exiting();
            app.exit(0)
        }
        _ => {}
    })
    .on_tray_icon_event(|_, event| {
        // clic sinistro sull'icona: apre Aurora
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
            open_aurora();
        }
    })
    .build(app)?;
    Ok(())
}

/// C'e' gia' un «Aggiorna ora» in corso (un secondo clic su «Riprova» non ne avvia un altro).
static UPDATING: AtomicBool = AtomicBool::new(false);

/// Manda alla cartolina lo stato dell'aggiornamento (la funzione `upd` della pagina).
fn card_state(app: &AppHandle, state: &serde_json::Value) -> bool {
    let Some(w) = app.get_webview_window("cartolina") else { return false };
    let _ = w.eval(format!("window.upd&&upd({state})"));
    true
}

/// Il motivo di un «Aggiorna ora» rifiutato da Aurora, in parole (la risposta ha `error` e a volte `message`).
fn install_refusal(status: u16, body: &serde_json::Value) -> String {
    let code = body.get("error").and_then(|v| v.as_str()).unwrap_or("");
    if let Some(m) = body.get("message").and_then(|v| v.as_str()).filter(|m| !m.is_empty()) {
        return m.to_string();
    }
    match code {
        "transmitting" => tr("err_tx").into(),
        "local_only" => tr("err_local").into(),
        "install_unavailable" => tr("err_noinstall").into(),
        _ => trv("err_status", format!("{status}{}", if code.is_empty() { String::new() } else { format!(" ({code})") })),
    }
}

/// «Aggiorna ora» dalla cartolina. Con Aurora aperta l'installazione la fa lei (che rifiuta durante una trasmissione); con Aurora chiusa
/// la fa l'agente stesso, **senza aprire Aurora**: prima l'agente apriva Aurora solo per farle installare l'aggiornamento, e Aurora si
/// apriva, si richiudeva per installare e si riapriva (difetto del 2026-11-13). La cartolina resta aperta con la barra, i MB, la
/// velocita', il tempo e i passi Scarico → Controllo → Installo → Riavvio; in errore mostra il motivo e «Riprova».
fn install_update(app: AppHandle) {
    if UPDATING.swap(true, Ordering::SeqCst) {
        return;
    }
    if aurora_open() {
        install_through_aurora(&app);
    } else {
        install_here(&app);
    }
    UPDATING.store(false, Ordering::SeqCst);
}

/// La cartella dei dati di Aurora, come la sceglie il programma: `AURORA_DATA_DIR`, altrimenti `%APPDATA%\Aurora`.
#[cfg(windows)]
fn data_dir() -> Option<PathBuf> {
    std::env::var_os("AURORA_DATA_DIR").map(PathBuf::from).or_else(|| std::env::var_os("APPDATA").map(|b| PathBuf::from(b).join("Aurora")))
}

/// Aggiornamento con Aurora chiusa, fatto dall'agente: scarica il pacchetto e ne controlla la firma (lo stesso servizio e la stessa chiave di
/// Aurora, con l'avanzamento nella cartolina), poi lancia lo script che installa e che a installazione riuscita riapre Aurora una volta
/// sola (Aurora riaccende anche l'agente). L'agente si chiude subito dopo: l'installatore deve poter sostituire il programma.
#[cfg(windows)]
fn install_here(app: &AppHandle) {
    let Some(dir) = data_dir() else {
        card_state(app, &serde_json::json!({ "phase": "error", "error": tr("p_failed") }));
        return;
    };
    let service = updater::UpdateService::open(&dir.join("update.json"), VERSION);
    card_state(app, &serde_json::json!({ "phase": "idle" }));
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::sync::Arc::clone(&service);
    std::thread::spawn(move || {
        let _ = tx.send(crate::installer::prepare_package(&worker));
    });
    // la cartolina chiusa a meta' non ferma niente: «Aggiorna ora» e' stato premuto, si va avanti
    let prepared = loop {
        match rx.recv_timeout(Duration::from_millis(300)) {
            Ok(result) => break result,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                card_state(app, &serde_json::json!(service.stage()));
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break Err(tr("p_failed").to_string()),
        }
    };
    let prepared = match prepared {
        Ok(p) => p,
        Err(e) => {
            agent_log(&format!("aggiornamento non riuscito: {e}"));
            card_state(app, &serde_json::json!({ "phase": "error", "error": e }));
            return;
        }
    };
    // Aurora aperta nel frattempo: installa lei (controlla che non si stia trasmettendo e trova il pacchetto pronto sul disco)
    if aurora_open() {
        install_through_aurora(app);
        return;
    }
    if !crate::installer::claim_install() {
        return;
    }
    service.set_installing();
    card_state(app, &serde_json::json!(service.stage()));
    // il tempo di leggere «Aurora si chiude per installare l'aggiornamento»
    std::thread::sleep(Duration::from_millis(1500));
    match crate::installer::launch_update_script(&prepared.path) {
        Ok(()) => {
            agent_log(&format!("aggiornamento {} avviato dall'agente con Aurora chiusa", prepared.version));
            crate::crash::exiting();
            app.exit(0);
        }
        Err(e) => {
            crate::installer::release_install();
            agent_log(&format!("aggiornamento non riuscito: {e}"));
            card_state(app, &serde_json::json!({ "phase": "error", "error": e }));
        }
    }
}

/// Fuori da Windows l'agente non sa installare: apre Aurora e le chiede l'aggiornamento.
#[cfg(not(windows))]
fn install_here(app: &AppHandle) {
    card_state(app, &serde_json::json!({ "phase": "starting" }));
    open_aurora();
    for _ in 0..60 {
        std::thread::sleep(Duration::from_secs(1));
        if aurora_open() {
            break;
        }
    }
    install_through_aurora(app);
}

/// L'aggiornamento chiesto ad Aurora aperta (`POST /api/v1/update/install`), con lo stato da `GET /api/v1/update` ogni ~300 ms.
fn install_through_aurora(app: &AppHandle) {
    let app = app.clone();
    // il segno per Aurora: l'aggiornamento parte dal tray, niente locandina nella finestra (c'e' gia' questa cartolina)
    if let Some(base) = std::env::var_os("APPDATA") {
        let _ = std::fs::write(PathBuf::from(base).join("Aurora").join(updater::TRAY_MARK), b"1");
    }
    // la richiesta di installazione resta aperta per tutto lo scaricamento (se il pacchetto non era gia' pronto): a parte, con molta pazienza
    let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
    std::thread::spawn(move || {
        let response = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30 * 60)))
            .http_status_as_error(false)
            .build()
            .new_agent()
            .post("http://127.0.0.1:8787/api/v1/update/install")
            .send_empty();
        let outcome = match response {
            Ok(r) if r.status().as_u16() == 200 => Ok(()),
            Ok(mut r) => {
                let status = r.status().as_u16();
                let body = r.body_mut().read_json::<serde_json::Value>().unwrap_or_default();
                Err(install_refusal(status, &body))
            }
            Err(e) => Err(format!("{} ({e})", tr("err_noresp"))),
        };
        let _ = tx.send(outcome);
    });
    let poll = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(2))).build().new_agent();
    let mut answer: Option<Result<(), String>> = None;
    let mut misses = 0u32;
    loop {
        if answer.is_none()
            && let Ok(a) = rx.try_recv()
        {
            answer = Some(a);
        }
        let stage = poll.get("http://127.0.0.1:8787/api/v1/update").call().ok().and_then(|mut r| r.body_mut().read_json::<serde_json::Value>().ok()).map(|v| v["stage"].clone());
        let shown = match (&answer, stage) {
            // Aurora ha rifiutato o lo scaricamento non e' riuscito: il motivo e «Riprova»
            (Some(Err(e)), stage) => {
                let reason = stage.as_ref().filter(|s| s["phase"] == "error").and_then(|s| s["error"].as_str().map(str::to_string)).unwrap_or_else(|| e.clone());
                agent_log(&format!("aggiornamento non riuscito: {reason}"));
                card_state(&app, &serde_json::json!({ "phase": "error", "error": reason }));
                break;
            }
            (_, Some(mut s)) => {
                misses = 0;
                // un errore di un giro precedente, finche' Aurora non ha risposto a questa richiesta: si sta ripartendo
                if answer.is_none() && s["phase"] == "error" {
                    s = serde_json::json!({ "phase": "idle", "version": s["version"] });
                }
                card_state(&app, &s)
            }
            // Aurora non risponde piu' dopo aver avviato l'installatore: si sta riavviando
            (Some(Ok(())), None) => {
                misses += 1;
                // di norma l'agente viene chiuso dall'installatore prima: se resta acceso, dopo un minuto si smette di guardare
                if misses > 200 {
                    break;
                }
                card_state(&app, &serde_json::json!({ "phase": "restart" }))
            }
            (None, None) => {
                misses += 1;
                if misses > 20 {
                    card_state(&app, &serde_json::json!({ "phase": "error", "error": tr("err_noresp") }));
                    break;
                }
                true
            }
        };
        if !shown {
            // cartolina chiusa: l'installazione va avanti da sola in Aurora
            break;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    match &answer {
        Some(Ok(())) => agent_log("aggiornamento avviato da Aurora"),
        Some(Err(_)) => {}
        None => agent_log("cartolina dell'aggiornamento chiusa prima della fine"),
    }
}

/// Apre Aurora (se e' gia' aperta, il programma porta davanti la sua finestra).
fn open_aurora() {
    allow_foreground();
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).spawn();
    }
}

/// L'agente ha appena ricevuto il clic (tray o cartolina): solo lui puo' cedere il primo piano. Senza, Windows non lascia ad Aurora
/// portare davanti la sua finestra (la finestra dell'aggiornamento finiva sotto a tutto, 2026-11-08).
fn allow_foreground() {
    #[cfg(windows)]
    {
        // ASFW_ANY: qualunque processo, cioe' Aurora che stiamo per svegliare
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX) };
    }
}

fn agent_file() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("Aurora").join("agente.json"))
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Seen {
    #[serde(default)]
    versions: Vec<String>,
    #[serde(default)]
    messages: Vec<String>,
}

fn load_seen() -> Seen {
    agent_file().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_seen(seen: &Seen) {
    if let (Some(p), Ok(text)) = (agent_file(), serde_json::to_string(seen)) {
        let _ = std::fs::write(p, text);
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).build().into()
}

/// Aurora e' aperta su questo PC (risponde il suo servizio locale).
fn aurora_open() -> bool {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(2)))
        .build()
        .new_agent()
        .get("http://127.0.0.1:8787/api/v1/health")
        .call()
        .is_ok()
}

fn get_text(url: &str) -> Option<String> {
    let mut response = agent().get(url).header("User-Agent", "Aurora-agente").call().ok()?;
    response.body_mut().read_to_string().ok()
}

/// La data UTC fra `days` giorni, come `AAAA-MM-GG`.
fn utc_day(days: i64) -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) + days * 86_400;
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// QSO di ieri (UTC) nel log di Aurora e quanti paesi diversi.
fn yesterday_summary() -> Option<(usize, usize)> {
    let base = std::env::var_os("APPDATA")?;
    let text = std::fs::read_to_string(PathBuf::from(base).join("Aurora").join("aurora_log.adi")).ok()?;
    let day = utc_day(-1).replace('-', "");
    let lower = text.to_lowercase();
    let mut n = 0;
    let mut countries = std::collections::HashSet::new();
    for rec in lower.split("<eor>") {
        if !rec.contains(&format!("<qso_date:8>{day}")) {
            continue;
        }
        n += 1;
        if let Some(i) = rec.find("<country:") {
            let rest = &rec[i + 9..];
            if let Some((len, body)) = rest.split_once('>') {
                let len: usize = len.split(':').next().and_then(|l| l.parse().ok()).unwrap_or(0);
                countries.insert(body.chars().take(len).collect::<String>());
            }
        }
    }
    (n > 0).then_some((n, countries.len()))
}

/// Le DXpedition di paesi non ancora lavorati, salvate da Aurora (pannello DXpedition) nelle impostazioni. `None` se l'elenco manca
/// o e' vecchio di oltre 7 giorni: allora si avvisa per tutte.
fn missing_dxpeds() -> Option<Vec<String>> {
    let base = std::env::var_os("APPDATA")?;
    let text = std::fs::read_to_string(PathBuf::from(base).join("Aurora").join("ui-settings.json")).ok()?;
    let all: serde_json::Value = serde_json::from_str(&text).ok()?;
    let raw = all.get("desktop")?.get("aurora-dxped-mancanti")?.as_str()?;
    let v: serde_json::Value = serde_json::from_str(raw).ok()?;
    let at = v.get("at")?.as_u64()?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64;
    if now.saturating_sub(at) > 7 * 86_400_000 {
        return None;
    }
    Some(v.get("calls")?.as_array()?.iter().filter_map(|c| c.as_str().map(str::to_string)).collect())
}

fn get_json(url: &str) -> Option<serde_json::Value> {
    let mut response = agent().get(url).header("User-Agent", "Aurora-agente").header("Accept", "application/json").call().ok()?;
    response.body_mut().read_json::<serde_json::Value>().ok()
}

/// L'ultima release: prima l'API di GitHub (con le note); se risponde con un errore (limite di richieste per indirizzo, 60 all'ora senza
/// accesso e spesso condiviso in una rete aziendale, filtri di rete, 5xx) si prova la pagina «latest», che non ha quel limite, e se ne legge
/// il numero dal reindirizzamento. Senza note: la cartolina mostra comunque «Aurora X e' pronta». Il motivo dell'errore va nel registro.
fn latest_release() -> Option<serde_json::Value> {
    match agent().get(REPO_API).header("User-Agent", "Aurora-agente").header("Accept", "application/json").call() {
        Ok(mut response) => match response.body_mut().read_json::<serde_json::Value>() {
            Ok(v) => return Some(v),
            Err(e) => agent_log(&format!("controllo degli aggiornamenti: risposta dell'API illeggibile: {e}")),
        },
        Err(e) => agent_log(&format!("controllo degli aggiornamenti: l'API di GitHub risponde con un errore: {e}")),
    }
    let tag = latest_tag_from_redirect()?;
    agent_log(&format!("controllo degli aggiornamenti: numero letto dalla pagina latest ({tag})"));
    Some(serde_json::json!({ "tag_name": tag, "body": "" }))
}

/// Il numero dell'ultima release dal reindirizzamento di `releases/latest` (`.../releases/tag/v0.11.328`).
fn latest_tag_from_redirect() -> Option<String> {
    let a: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .build()
        .into();
    let response = a.get("https://github.com/wifi75/Aurora/releases/latest").header("User-Agent", "Aurora-agente").call().ok()?;
    let location = response.headers().get("location")?.to_str().ok()?.to_string();
    tag_from_location(&location)
}

/// «https://github.com/wifi75/Aurora/releases/tag/v0.11.328» -> «v0.11.328» (solo caratteri da numero di versione).
fn tag_from_location(location: &str) -> Option<String> {
    let rest = location.split("/releases/tag/").nth(1)?;
    let tag: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_').collect();
    (tag.trim_start_matches('v').chars().next().is_some_and(|c| c.is_ascii_digit())).then_some(tag)
}

/// Il controllo: versione nuova (sempre, scelta del proprietario) e messaggi dell'autore. `asked`: dal menu, mostra anche «aggiornata».
fn check(app: &AppHandle, asked: bool) {
    // la cartolina della versione nuova non si dimentica: compare a ogni avvio del tray (primo controllo riuscito) e poi ogni 6 ore finche' Aurora non e' aggiornata
    static LAST_SHOWN: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    if CHECKING.swap(true, Ordering::SeqCst) {
        return;
    }
    let mut seen = load_seen();
    let open = aurora_open();
    let mut shown = false;
    if let Some(release) = latest_release() {
        let tag = release.get("tag_name").and_then(|v| v.as_str()).unwrap_or("").trim_start_matches('v').to_string();
        if !tag.is_empty() && updater::is_newer(&tag, VERSION) && (asked || (!open && (!seen.versions.contains(&tag) || LAST_SHOWN.lock().map(|l| l.is_none_or(|at| at.elapsed() >= Duration::from_secs(6 * 3600))).unwrap_or(true)))) {
            if let Ok(mut l) = LAST_SHOWN.lock() {
                *l = Some(std::time::Instant::now());
            }
            // le note nella lingua di Aurora o del PC (inglese se manca): prima arrivava sempre l'inglese in cima
            let notes = updater::notes_for_lang(release.get("body").and_then(|v| v.as_str()).unwrap_or(""), &lang_code());
            let summary: String = notes
                .lines()
                .map(|l| l.trim().trim_start_matches(['-', '*', ' ']).replace("**", ""))
                .filter(|l| l.len() > 3)
                .take(3)
                .collect::<Vec<_>>()
                .join(" · ");
            show_card(app, Card { kind: tr("k_update"), title: trv("upd_ready", &tag), text: summary, main: tr("upd_now"), main_action: "update", update: true, theme: String::new() });
            seen.versions.push(tag);
            shown = true;
        } else if asked {
            show_card(app, Card { kind: tr("k_updates"), title: trv("uptodate", VERSION), text: tr("uptodate_t").into(), main: "OK", main_action: "close", update: false, theme: String::new() });
            shown = true;
        }
    }
    else if asked {
        // GitHub non risponde (l'8/11/2026 dava 504 anche all'API): dal menu si chiede un controllo, quindi si risponde sempre, anche con un errore
        agent_log("controllo degli aggiornamenti non riuscito: GitHub non risponde");
        show_card(app, Card { kind: tr("k_updates"), title: tr("fail").into(), text: tr("fail_t").into(), main: "OK", main_action: "close", update: false, theme: String::new() });
        shown = true;
    }
    let l8 = LANGS8[ui_lang8().min(7)];
    if !shown && !open && let Some(list) = get_json(&format!("{MESSAGES_PORTAL}?v={VERSION}&l={l8}")).or_else(|| get_json(&format!("{MESSAGES}?v={VERSION}&l={l8}"))) {
        // il primo messaggio non ancora visto che passa i controlli: firma dell'autore (dalla 1.5.3), lingua, messaggi vecchi solo se di prima
        let hidden = hidden_series();
        let next = list.get("messaggi").and_then(|m| m.as_array()).and_then(|a| {
            a.iter().find_map(|m| {
                let id = m.get("id").and_then(|i| i.as_str())?;
                if seen.messages.iter().any(|s| s == id) {
                    return None;
                }
                message_card(m, l8, MESSAGES_KEY).filter(|c| c.series.is_empty() || !hidden.contains(&c.series)).map(|c| (id.to_string(), c))
            })
        });
        if let Some((id, c)) = next {
            // il collegamento prima della cartolina: la cartolina lo mostra (nome del sito) sotto il testo
            LINK.lock().map(|mut l| *l = c.link.clone()).ok();
            LAYOUT.lock().map(|mut l| *l = Some((c.size, c.centre))).ok();
            EXTRA.lock().map(|mut e| *e = (c.series.clone(), c.icon.clone())).ok();
            show_card(app, Card {
                kind: if c.festive { "✦ IU3WJQ" } else { "IU3WJQ" },
                title: c.title,
                text: c.text,
                main: if c.link.is_empty() { "OK" } else { tr("open_btn") },
                main_action: if c.link.is_empty() { "close" } else { "link" },
                update: false,
                theme: c.theme,
            });
            report_seen(&id);
            seen.messages.push(id);
        }
    }
    // gli avvisi che si possono scegliere: popup, solo icona (nel suggerimento dell'icona) o spenti; mai durante «non disturbare»
    let p = prefs();
    if !open && !p.quiet() {
        let mut icon_notes: Vec<String> = Vec::new();
        let mut cards: Vec<Card> = Vec::new();
        let today = utc_day(0);
        let mut want = |kind: &str, key: String, card: Card, seen: &mut Seen| {
            if seen.messages.iter().any(|s| *s == key) {
                return;
            }
            match p.how(kind) {
                "popup" => cards.push(card),
                "icon" => icon_notes.push(card.title.clone()),
                _ => return,
            }
            seen.messages.push(key);
        };
        // propagazione (hamqsl.com): tempesta geomagnetica e 12-10 m aperti di giorno, una volta al giorno
        if let Some(sol) = get_text(online_info::solar::URL).and_then(|b| online_info::solar::parse(&b)) {
            if let Some(k) = sol.k_index.filter(|k| *k >= 5) {
                want("prop", format!("prop-{today}-k"), Card { kind: tr("k_prop"), title: trv("storm", k), text: tr("storm_t").into(), main: "OK", main_action: "close", update: false, theme: String::new() }, &mut seen);
            }
            if sol.bands.iter().any(|b| b.name.contains("12m-10m") && b.time == "day" && b.condition == "Good") {
                want("prop", format!("prop-{today}-10m"), Card { kind: tr("k_prop"), title: tr("ten").into(), text: tr("ten_t").into(), main: tr("open"), main_action: "open", update: false, theme: String::new() }, &mut seen);
            }
        }
        // DXpedition che partono domani (NG3K)
        let tomorrow = utc_day(1);
        if let Some(html) = get_text(online_info::dxped::URL) {
            let missing = missing_dxpeds();
            for d in online_info::dxped::parse(&html)
                .into_iter()
                .filter(|d| d.start == tomorrow)
                .filter(|d| missing.as_ref().is_none_or(|m| m.iter().any(|c| c.eq_ignore_ascii_case(&d.call))))
                .take(3)
            {
                want("dxped", format!("dxped-{}-{}", d.call, d.start), Card { kind: "DXpedition", title: trv("dxped", format!("{} · {}", d.call, d.country)), text: d.info.chars().take(160).collect(), main: tr("open"), main_action: "open", update: false, theme: String::new() }, &mut seen);
            }
        }
        // riepilogo di ieri (dal log di Aurora), dopo le 8 del mattino
        if local_minutes() >= 8 * 60 && let Some((n, countries)) = yesterday_summary() {
            want("daily", format!("daily-{today}"), Card { kind: tr("k_daily"), title: trv("daily", n), text: trv("daily_t", countries), main: tr("open"), main_action: "open", update: false, theme: String::new() }, &mut seen);
        }
        if !icon_notes.is_empty() {
            let note = format!("Aurora · {}", icon_notes.join(" · "));
            let app2 = app.clone();
            let _ = app.run_on_main_thread(move || {
                if let Some(tray) = app2.tray_by_id("aurora-agente") {
                    let _ = tray.set_tooltip(Some(note.chars().take(120).collect::<String>()));
                }
            });
        }
        // una cartolina alla volta, distanziate
        if !cards.is_empty() {
            let app2 = app.clone();
            let gap = Duration::from_millis(u64::from(p.seconds.clamp(3, 60)) * 1000 + 3000);
            std::thread::spawn(move || {
                if shown {
                    std::thread::sleep(gap);
                }
                for (i, c) in cards.into_iter().enumerate() {
                    if i > 0 {
                        std::thread::sleep(gap);
                    }
                    show_card(&app2, c);
                }
            });
        }
    }
    seen.versions.sort();
    seen.versions.dedup();
    let keep = seen.messages.len().saturating_sub(200);
    seen.messages.drain(..keep);
    save_seen(&seen);
    CHECKING.store(false, Ordering::SeqCst);
}

static LINK: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
/// Misura (larghezza, altezza) e «al centro dello schermo» del prossimo messaggio dell'autore; vuoto: la cartolina di sempre.
/// Serie della cartolina aperta, per il pulsante «Non mostrare piu'».
static NEVER: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
static LAYOUT: std::sync::Mutex<Option<((f64, f64), bool)>> = std::sync::Mutex::new(None);

/// Chiave pubblica Ed25519 dei messaggi dell'autore (la privata resta sul suo PC): uguale a MESSAGES_PUBLIC_KEY di Aurora.
const MESSAGES_KEY: &str = "034fb6f92a41efe0f8e49b12651e0d9b3441e1a77b346583fb7fd0fb35434ca9";
/// I messaggi senza firma valgono solo se creati prima di questa data (quelli vecchi ancora in corso).
const UNSIGNED_UNTIL: &str = "2026-12-08T00:00:00";
/// Le serie nascoste con «Non mostrare piu'»: le stesse di Aurora (`aurora-messaggi-serie-nascoste` in `ui-settings.json`).
const NEVER_KEY: &str = "aurora-messaggi-serie-nascoste";
/// Serie e icona della cartolina del prossimo messaggio dell'autore.
static EXTRA: std::sync::Mutex<(String, String)> = std::sync::Mutex::new((String::new(), String::new()));

fn ui_settings_file() -> Option<PathBuf> {
    std::env::var_os("AURORA_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(|b| PathBuf::from(b).join("Aurora")))
        .map(|d| d.join("ui-settings.json"))
}

fn series_in(all: &serde_json::Value) -> Vec<String> {
    all.get("desktop")
        .and_then(|d| d.get(NEVER_KEY))
        .and_then(|v| v.as_str())
        .and_then(|t| serde_json::from_str::<Vec<String>>(t).ok())
        .unwrap_or_default()
}

fn hidden_series() -> Vec<String> {
    ui_settings_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .map(|v| series_in(&v))
        .unwrap_or_default()
}

/// Aggiunge la serie a quelle nascoste (solo con Aurora chiusa: aperta, il motore tiene il file in memoria e lo riscriverebbe).
fn with_series(mut all: serde_json::Value, series: &str) -> serde_json::Value {
    let mut list = series_in(&all);
    if !list.iter().any(|s| s == series) {
        list.push(series.to_string());
    }
    let keep = list.len().saturating_sub(100);
    list.drain(..keep);
    if !all.is_object() {
        all = serde_json::json!({});
    }
    if !all.get("desktop").is_some_and(|d| d.is_object()) {
        all["desktop"] = serde_json::json!({});
    }
    all["desktop"][NEVER_KEY] = serde_json::Value::String(serde_json::to_string(&list).unwrap_or_else(|_| "[]".into()));
    all
}

fn hide_series(series: &str) {
    if series.is_empty() || aurora_open() {
        return;
    }
    let Some(file) = ui_settings_file() else { return };
    let all = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).unwrap_or_else(|| serde_json::json!({}));
    let tmp = file.with_extension("json.tmp");
    if std::fs::write(&tmp, with_series(all, series).to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &file);
    }
}

/// Le stesse regole di Aurora: un'emoji corta oppure un'immagine https dal sito di Aurora o da GitHub.
fn valid_icon(v: &str) -> bool {
    if v.is_empty() {
        return false;
    }
    if v.chars().count() <= 4 && !v.chars().any(|c| matches!(c, '<' | '>' | '"' | '\'' | '&') || c.is_whitespace()) && !v.to_ascii_lowercase().starts_with("http") {
        return true;
    }
    let Some(rest) = v.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    matches!(host, "aurora.iu3wjq.com" | "raw.githubusercontent.com" | "github.com" | "user-images.githubusercontent.com" | "avatars.githubusercontent.com")
        && !v.chars().any(|c| matches!(c, '<' | '>' | '"' | '\'') || c.is_whitespace())
}

const LANGS8: [&str; 8] = ["it", "en", "de", "fr", "es", "pt", "nl", "ru"];
const STYLES: [&str; 19] = [
    "natale", "anno", "pasqua", "aggiorna", "servizio", "donazioni", "contest", "compleanno", "novita", "grazie", "urgente", "meteo", "estate", "notte", "minimal",
    "vintage", "boreale", "evento", "sondaggio",
];

/// Un messaggio dell'autore pronto per la cartolina.
#[derive(Debug, PartialEq)]
struct MessageCard {
    title: String,
    text: String,
    link: String,
    theme: String,
    festive: bool,
    centre: bool,
    size: (f64, f64),
    /// Un'emoji o un'immagine https (solo dal sito di Aurora o da GitHub); vuoto: il logo.
    icon: String,
    /// «Non mostrare piu'»: serie del messaggio (vuoto: senza il pulsante).
    series: String,
}

fn hex_bytes(s: &str) -> Option<Vec<u8>> {
    if s.is_empty() || !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| s.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok())).collect()
}

/// La firma Ed25519 `sig_hex` vale per il testo esatto `text` con la chiave `key_hex`?
fn signature_ok(text: &str, sig_hex: &str, key_hex: &str) -> bool {
    let (Some(sig), Some(key)) = (hex_bytes(sig_hex), hex_bytes(key_hex)) else { return false };
    if sig.len() != 64 || key.len() != 32 {
        return false;
    }
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key).verify(text.as_bytes(), &sig).is_ok()
}

/// Il testo nella lingua chiesta, altrimenti inglese, altrimenti italiano.
fn in_lang(v: Option<&serde_json::Value>, lang: &str) -> String {
    let pick = |l: &str| v.and_then(|t| t.get(l)).and_then(|s| s.as_str()).map(str::trim).filter(|s| !s.is_empty());
    pick(lang).or_else(|| pick("en")).or_else(|| pick("it")).unwrap_or("").to_string()
}

fn langs(v: Option<&serde_json::Value>) -> Vec<String> {
    v.and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

/// Dal messaggio del servizio alla cartolina: i messaggi firmati (formato 2) solo con la firma giusta e per questa lingua; quelli
/// senza firma solo se creati prima della 1.5.3. `None`: da non mostrare.
fn message_card(m: &serde_json::Value, lang: &str, key: &str) -> Option<MessageCard> {
    let s = |k: &str| m.get(k).and_then(|v| v.as_str()).unwrap_or("");
    let (signed, sig) = (s("firmato"), s("firma"));
    if !signed.is_empty() || !sig.is_empty() {
        if !signature_ok(signed, sig, key) {
            return None;
        }
        let f: serde_json::Value = serde_json::from_str(signed).ok()?;
        if f.get("v").and_then(|v| v.as_i64()) != Some(2) {
            return None;
        }
        let (yes, no) = (langs(f.get("lingue")), langs(f.get("escludi")));
        if (!yes.is_empty() && !yes.iter().any(|l| l == lang)) || no.iter().any(|l| l == lang) {
            return None;
        }
        let g = |k: &str| f.get(k).and_then(|v| v.as_str()).unwrap_or("");
        let link = f
            .get("pulsanti")
            .and_then(|p| p.as_array())
            .and_then(|p| p.first())
            .and_then(|b| b.get("link"))
            .and_then(|l| l.as_str())
            .filter(|l| l.starts_with("https://"))
            .unwrap_or("")
            .to_string();
        let num = |k: &str, d: f64| f.get(k).and_then(|v| v.as_f64()).unwrap_or(d);
        let size = match g("misura") {
            "piccola" => (340.0, 210.0),
            "grande" => (480.0, 330.0),
            "libera" => (num("larghezza", 390.0).clamp(300.0, 640.0), num("altezza", 250.0).clamp(180.0, 520.0)),
            _ => (390.0, 250.0),
        };
        return Some(MessageCard {
            title: in_lang(f.get("titolo"), lang),
            text: in_lang(f.get("testo"), lang),
            link,
            theme: STYLES.iter().find(|t| **t == g("stile")).map(|t| t.to_string()).unwrap_or_default(),
            festive: f.get("festa").and_then(|v| v.as_bool()) == Some(true),
            centre: g("posizione") == "centro",
            size,
            icon: if valid_icon(g("icona")) { g("icona").to_string() } else { String::new() },
            series: g("serie").chars().take(40).collect(),
        });
    }
    let created = s("creato");
    if created.is_empty() || created >= UNSIGNED_UNTIL {
        return None;
    }
    let link = s("link");
    Some(MessageCard {
        title: in_lang(m.get("titolo"), lang),
        text: in_lang(m.get("testo"), lang),
        link: if link.starts_with("https://") { link.to_string() } else { String::new() },
        theme: STYLES[..5].iter().find(|t| **t == s("stile")).map(|t| t.to_string()).unwrap_or_default(),
        festive: s("tema") == "festa",
        centre: false,
        size: (0.0, 0.0),
        icon: String::new(),
        series: String::new(),
    })
}

struct Card {
    kind: &'static str,
    title: String,
    text: String,
    main: &'static str,
    /// `open` apre Aurora, `link` apre il collegamento del messaggio, `close` chiude e basta.
    main_action: &'static str,
    update: bool,
    /// Tema grafico dei messaggi dell'autore: natale, anno, pasqua, aggiorna, servizio (vuoto = normale).
    theme: String,
}

/// «Ho mostrato la cartolina del messaggio `id`»: con il codice anonimo dell'installazione del motore (`rapporti-installazione.txt`), solo se
/// il conteggio delle installazioni attive e' acceso (`count_active` in `rapporti.json`, acceso se il file non c'e'). Serve solo a contare.
fn report_seen(id: &str) {
    let Some(base) = std::env::var_os("APPDATA").map(|b| PathBuf::from(b).join("Aurora")) else { return };
    let acceso = std::fs::read_to_string(base.join("rapporti.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("count_active").and_then(|b| b.as_bool()))
        .unwrap_or(true);
    let inst = std::fs::read_to_string(base.join("rapporti-installazione.txt")).unwrap_or_default().trim().to_string();
    if !acceso || inst.len() != 36 || id.is_empty() {
        return;
    }
    let urls = [format!("{MESSAGES_PORTAL}/{id}/visto"), format!("{MESSAGES}/{id}/visto")];
    std::thread::spawn(move || {
        // il sito di Aurora per primo, poi il Worker: vale il primo che risponde bene
        let mut stato = 0;
        for url in &urls {
            stato = agent()
                .post(url)
                .header("X-Aurora-Key", "aurora-rapporti-v1")
                .header("User-Agent", "Aurora-agente")
                .send_json(serde_json::json!({ "installazione": inst }))
                .map(|x| x.status().as_u16())
                .unwrap_or(0);
            if (200..300).contains(&stato) {
                break;
            }
        }
        agent_log(&format!("visto inviato: {stato}"));
    });
}

/// Registro dell'agente (non ha la console): `%TEMP%\aurora-agente.log`.
fn agent_log(line: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join("aurora-agente.log")) {
        let _ = writeln!(f, "{line}");
    }
}

fn agent_webview_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Aurora").join("agente-webview")
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[allow(dead_code)]
fn percent(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// I testi della barra dell'aggiornamento nella cartolina, nella lingua di Aurora.
fn card_texts() -> serde_json::Value {
    let l = lang();
    serde_json::json!({
        "steps": [tr_for(l, "s1"), tr_for(l, "s2"), tr_for(l, "s3"), tr_for(l, "s4")],
        "left": tr_for(l, "left"),
        "opening": tr_for(l, "p_opening"),
        "preparing": tr_for(l, "p_preparing"),
        "downloading": tr_for(l, "p_downloading"),
        "verifying": tr_for(l, "p_verifying"),
        "ready": tr_for(l, "p_ready"),
        "installing": tr_for(l, "p_installing"),
        "restart": tr_for(l, "p_restart"),
        "failed": tr_for(l, "p_failed"),
    })
}

/// Il nome del sito di un collegamento, da mostrare nella cartolina (solo indirizzi web veri; altrimenti vuoto).
fn link_host(url: &str) -> String {
    if !crate::links::is_external_web(url) || url.to_ascii_lowercase().starts_with("mailto:") {
        return String::new();
    }
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or("");
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

/// La cartolina sopra l'orologio: finestra senza cornice, sempre davanti, si chiude da sola dopo 20 s (non col mouse sopra).
fn show_card(app: &AppHandle, card: Card) {
    let host = if card.main_action == "link" { LINK.lock().map(|l| link_host(&l)).unwrap_or_default() } else { String::new() };
    let link_row = if host.is_empty() { String::new() } else { format!("<a class=\"lk\" href=\"#\" onclick=\"go('link');return false\">&#8599; {}</a>", esc(&host)) };
    // serie e icona valgono solo per la cartolina del messaggio appena scelto
    let (series, icon) = EXTRA.lock().map(|mut e| std::mem::take(&mut *e)).unwrap_or_default();
    let never = if series.is_empty() { String::new() } else { format!("<button class=\"n q\" onclick=\"go('never')\">{}</button>", esc(tr("never"))) };
    let logo = if icon.is_empty() {
        "<div class=\"l\"></div>".to_string()
    } else if icon.starts_with("https://") {
        format!("<img class=\"ic\" src=\"{}\" alt=\"\" referrerpolicy=\"no-referrer\">", esc(&icon))
    } else {
        format!("<span class=\"ic e\">{}</span>", esc(&icon))
    };
    if !series.is_empty() {
        NEVER.lock().map(|mut n| *n = series).ok();
    }
    let html = CARD_HTML
        .replace("<div class=\"l\"></div>", &logo)
        .replace("{NEVER}", &never)
        .replace("{LINKROW}", &link_row)
        .replace("{KIND}", &esc(card.kind))
        .replace("{TITLE}", &esc(&card.title))
        .replace("{TEXT}", &esc(&card.text))
        .replace("{MAIN}", &esc(card.main))
        .replace("{ACTION}", card.main_action)
        .replace("{UPDATE}", if card.update { "1" } else { "0" })
        .replace("{THEME}", if card.theme.is_empty() { "" } else { &card.theme })
        .replace("{L_CLOSE}", &esc(tr("close")))
        .replace("{L_RETRY}", &esc(tr("retry")))
        .replace("{L_START}", &esc(tr("start")))
        .replace("{L_JSON}", &card_texts().to_string().replace('<', "\\u003c"))
        .replace("{SECONDS}", &(prefs().seconds.clamp(3, 60) * 1000).to_string());
    // la cartolina come file nella cartella temporanea: un indirizzo `data:` non sempre si apre come pagina principale
    let file = std::env::temp_dir().join("aurora-cartolina.html");
    if std::fs::write(&file, &html).is_err() {
        return;
    }
    let Ok(url) = tauri::Url::from_file_path(&file) else { return };
    agent_log("cartolina richiesta");
    let hat = card.theme == "natale";
    let has_link = !host.is_empty();
    let tall = card.update;
    // misura e posizione del messaggio dell'autore (valgono una volta sola)
    let layout = LAYOUT.lock().ok().and_then(|mut l| l.take()).filter(|((w, _), _)| *w > 0.0);
    let app2 = app.clone();
    let r = app.run_on_main_thread(move || {
        agent_log("cartolina: thread principale");
        if let Some(old) = app2.get_webview_window("cartolina") {
            let _ = old.close();
        }
        // la cartolina dell'aggiornamento un po' piu' alta: dopo «Aggiorna ora» ci stanno barra, dati e passi
        // i passi Scarico › Controllo › Installo › Riavvio non si vedono piu' (la cartolina si chiudeva prima che si accendessero): basta l'altezza normale
        // con il collegamento (riga del sito sotto il testo) un po' piu' alta, cosi' testo, collegamento e pulsanti ci stanno senza tagli
        let extra = if has_link { 30.0 } else { 0.0 };
        let (w, h) = if let Some(((w, h), _)) = layout { (w, h) } else if hat { (430.0, 272.0 + extra) } else if tall { (390.0, 236.0) } else { (390.0, 246.0 + extra) };
        let built = WebviewWindowBuilder::new(&app2, "cartolina", WebviewUrl::External(url))
            .title("Aurora")
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .focused(false)
            .shadow(false)
            .inner_size(w, h)
            .visible(false)
            .additional_browser_args("--autoplay-policy=no-user-gesture-required --disable-logging --log-level=3")
            // una cartella del motore web tutta sua: con Aurora aperta (stessa cartella, impostazioni diverse) WebView2 rifiutava la finestra
            .data_directory(agent_webview_dir())
            .on_navigation({
                let app = app2.clone();
                move |u| {
                    // comandi della cartolina: schema proprio (aurora-update://x/), cosi' non si risolve mai un nome di rete (in una rete aziendale «aurora-update» dava l'errore del certificato); si accetta anche il vecchio https://aurora-update/
                    let what = if u.scheme().starts_with("aurora-") { u.scheme() } else { u.host_str().unwrap_or("") };
                    if !what.starts_with("aurora-") {
                        return true;
                    }
                    let app = app.clone();
                    let what = what.to_string();
                    let _ = app.clone().run_on_main_thread(move || {
                        match what.as_str() {
                            "aurora-open" => open_aurora(),
                            "aurora-update" => {
                                // la cartolina resta aperta e mostra l'avanzamento (la pagina e' gia' passata alla barra)
                                allow_foreground();
                                let app = app.clone();
                                std::thread::spawn(move || install_update(app));
                                return;
                            }
                            "aurora-never" => {
                                let series = NEVER.lock().map(|mut n| std::mem::take(&mut *n)).unwrap_or_default();
                                std::thread::spawn(move || hide_series(&series));
                            }
                            "aurora-link" => {
                                if let Ok(l) = LINK.lock()
                                    && !l.is_empty()
                                {
                                    crate::links::open_in_browser(&l);
                                }
                            }
                            _ => {}
                        }
                        if let Some(w) = app.get_webview_window("cartolina") {
                            let _ = w.close();
                        }
                    });
                    false
                }
            })
            .build();
        let window = match built {
            Ok(w) => w,
            Err(e) => {
                agent_log(&format!("cartolina non aperta: {e}"));
                return;
            }
        };
        // in basso a destra dello schermo principale, sopra la barra delle applicazioni
        if let Ok(Some(m)) = window.primary_monitor() {
            let scale = m.scale_factor();
            let size = m.size();
            let pos = m.position();
            let centre = layout.is_some_and(|(_, c)| c);
            let (x, y) = if centre {
                (pos.x + (size.width as i32 - (w * scale) as i32) / 2, pos.y + (size.height as i32 - (h * scale) as i32) / 2)
            } else {
                (pos.x + size.width as i32 - ((w + 16.0) * scale) as i32, pos.y + size.height as i32 - ((h + 56.0) * scale) as i32)
            };
            let _ = window.set_position(PhysicalPosition::new(x, y));
        }
        let shown = window.show();
        agent_log(&format!("cartolina mostrata: {shown:?}"));
    });
    if let Err(e) = r {
        agent_log(&format!("thread principale non raggiunto: {e}"));
    }
}

const CARD_HTML: &str = r#"<!doctype html><html><head><meta charset="utf-8"><style>
html,body{margin:0;background:transparent;font:13px system-ui,sans-serif;color:#e6edf3;overflow:hidden}
.c{position:absolute;inset:6px;border-radius:14px;overflow:hidden;background:#0b1220;border:1px solid #2cf5a4;box-shadow:0 10px 30px rgb(0 0 0/.5);animation:in .34s cubic-bezier(.2,.9,.3,1.15) both}
.b{display:flex;align-items:center;gap:12px;padding:12px 14px;background:radial-gradient(circle at 18% 50%,#14304f,#0b1626 70%);border-bottom:1px solid #1e2c44}
.l{width:40px;height:40px;border-radius:50%;border:3px solid #2cf5a4;box-shadow:0 0 14px rgb(44 245 164/.5);animation:spin 3s linear infinite;border-right-color:#8e7bff;border-bottom-color:#27a0f5}
.k b{display:block;font:700 17px ui-monospace,monospace;letter-spacing:.32em;background:linear-gradient(100deg,#2cf5a4,#27a0f5 55%,#8e7bff);-webkit-background-clip:text;background-clip:text;color:transparent}
.k span{font-size:11px;letter-spacing:.12em;text-transform:uppercase;color:#8fa0b5}
.x{position:absolute;top:8px;right:10px;border:0;background:none;color:#8fa0b5;font-size:18px;cursor:pointer}
.d{padding:10px 16px 12px}h3{margin:0 0 5px;font-size:15.5px;line-height:1.25;overflow-wrap:anywhere;padding-right:4px}p{margin:0;font-size:12.5px;line-height:1.45;color:#c3cdd8;max-height:56px;overflow-y:auto;overflow-wrap:anywhere;white-space:pre-line;scrollbar-width:thin;scrollbar-color:#2a3850 transparent}.lk{display:inline-block;max-width:100%;margin-top:7px;padding:2px 9px;border-radius:99px;border:1px solid #2a3850;color:#7fd8ff;font-size:12px;font-weight:600;text-decoration:none;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;box-sizing:border-box}.lk:hover{border-color:#7fd8ff;text-decoration:underline}
.a{display:flex;justify-content:flex-end;gap:8px;margin-top:10px}button.n{height:28px;padding:0 14px;border-radius:8px;border:1px solid #2a3850;background:none;color:#dbe6f2;font-weight:600;cursor:pointer}
button.m{flex:1;height:32px;background:#2cf5a4;border-color:#2cf5a4;color:#04342c}.t{position:absolute;left:0;bottom:0;height:3px;background:linear-gradient(90deg,#2cf5a4,#27a0f5);width:100%}
@keyframes in{from{opacity:0;transform:translateY(24px) scale(.97)}to{opacity:1;transform:none}}.ic{flex:none;width:40px;height:40px;border-radius:50%;object-fit:cover;animation:bob 3.2s ease-in-out infinite}.ic.e{display:grid;place-items:center;font-size:30px;line-height:1}@keyframes bob{50%{transform:translateY(-2px)}}button.q{border-color:transparent;color:#8fa0b5;margin-right:auto;padding:0 6px;font-weight:500}@media (prefers-reduced-motion:reduce){.c,.ic,.l,.dc:before{animation:none!important}}.compleanno{border-color:#ff7ac8;box-shadow:0 18px 50px rgb(0 0 0/.55),0 0 24px rgb(255 122 200/.35)}.compleanno .b{background:linear-gradient(120deg,#5b1d4f,#2a1240 60%,#1b1a4a)}.compleanno .dc:before{background-image:radial-gradient(3px 6px at 10% 30%,#ffd166 50%,transparent 51%),radial-gradient(3px 6px at 25% 75%,#06d6a0 50%,transparent 51%),radial-gradient(3px 6px at 45% 20%,#ff7ac8 50%,transparent 51%),radial-gradient(3px 6px at 62% 70%,#4cc9f0 50%,transparent 51%),radial-gradient(3px 6px at 80% 35%,#ffd166 50%,transparent 51%);animation:agent-snow 4s linear infinite}.compleanno .dc:after{content:'\1F382'}.compleanno .k b{background:linear-gradient(100deg,#ffd166,#ff7ac8 55%,#4cc9f0);-webkit-background-clip:text;background-clip:text}.compleanno button.m{background:#ff7ac8;border-color:#ff7ac8;color:#3a0a2c}.compleanno h3{text-align:center}.compleanno p{text-align:center}.novita{border-color:#8e7bff;box-shadow:0 18px 50px rgb(0 0 0/.55),0 0 24px rgb(142 123 255/.35)}.novita .b{background:linear-gradient(135deg,#1d1450,#0b1630 70%)}.novita .dc:after{content:'NEW';font:800 13px/1 system-ui,sans-serif;letter-spacing:.12em;color:#160f3a;background:#c9b6ff;padding:5px 9px;border-radius:99px;filter:none}.novita .k b{background:linear-gradient(100deg,#c9b6ff,#8e7bff 50%,#4cc9f0);-webkit-background-clip:text;background-clip:text}.novita h3{color:#e4dcff}.novita button.m{background:#8e7bff;border-color:#8e7bff;color:#ffffff}.grazie{border-color:#e8c063;background:#17130a}.grazie .b{background:radial-gradient(circle at 18% 50%,#5c4415,#241a08 72%)}.grazie .dc:after{content:'\1F64F'}.grazie .k b{background:linear-gradient(100deg,#fff1c1,#e8c063 60%,#c99a3a);-webkit-background-clip:text;background-clip:text}.grazie h3{color:#fff1c1;font-style:italic}.grazie p{color:#e8dcc0}.grazie button.m{background:#e8c063;border-color:#e8c063;color:#2a1d04}.urgente{border:1px solid #ff4d5e;border-left:6px solid #ff4d5e;box-shadow:0 18px 50px rgb(0 0 0/.55),0 0 26px rgb(255 77 94/.45)}.urgente .b{background:#3a0b12}.urgente .dc:after{content:'\26A0\FE0F';animation:agent-twinkle .9s ease-in-out infinite alternate}.urgente .k b{background:linear-gradient(100deg,#ffb3ba,#ff4d5e);-webkit-background-clip:text;background-clip:text}.urgente h3{color:#ffd0d4;text-transform:uppercase;letter-spacing:.04em}.urgente button.m{background:#ff4d5e;border-color:#ff4d5e;color:#ffffff}.meteo{border-color:#ffb547}.meteo .b{background:linear-gradient(90deg,#5a2a05,#3a2a40 55%,#0c2a4a)}.meteo .dc:before{background:repeating-radial-gradient(circle at 92% 50%,rgb(255 181 71/.18) 0 6px,transparent 6px 14px)}.meteo .dc:after{content:'\2600\FE0F'}.meteo .k b{background:linear-gradient(100deg,#ffd27a,#ffb547 45%,#4cc9f0);-webkit-background-clip:text;background-clip:text}.meteo button.m{background:#ffb547;border-color:#ffb547;color:#2a1600}.estate{border-color:#2ed3c6;background:#071d22}.estate .b{background:linear-gradient(180deg,#0e6f86 0%,#0a4a5c 60%,#c9a46a 60% 63%,#0a4a5c 63%)}.estate .dc:after{content:'\1F334'}.estate .k b{background:linear-gradient(100deg,#fff0c2,#2ed3c6);-webkit-background-clip:text;background-clip:text}.estate button.m{background:#2ed3c6;border-color:#2ed3c6;color:#04262a}.notte{border-color:#3b4a7a;background:#03050c}.notte .b{background:#03050c;border-bottom-color:#141b33}.notte .dc:before{background-image:radial-gradient(1px 1px at 10% 20%,#fff 50%,transparent 51%),radial-gradient(1px 1px at 30% 80%,#cfd8ff 50%,transparent 51%),radial-gradient(1.5px 1.5px at 50% 30%,#fff 50%,transparent 51%),radial-gradient(1px 1px at 70% 70%,#cfd8ff 50%,transparent 51%),radial-gradient(1px 1px at 86% 25%,#fff 50%,transparent 51%);animation:agent-twinkle 3s ease-in-out infinite alternate}.notte .dc:after{content:'\1F319'}.notte .k b{background:linear-gradient(100deg,#cfd8ff,#8e9bd6);-webkit-background-clip:text;background-clip:text}.notte p{color:#b9c2dc}.notte button.m{background:#3b4a7a;border-color:#5a6aa0;color:#ffffff}.minimal{border-color:#3a4658;background:#10151c;box-shadow:0 12px 30px rgb(0 0 0/.45)}.minimal .b{background:transparent;border-bottom:0;padding-bottom:0}.minimal .l{display:none}.minimal .k b{font-size:.8rem;background:none;-webkit-background-clip:border-box;background-clip:border-box;color:#8fa0b5}.minimal h3{font-size:1.3rem;color:#ffffff}.minimal button.m{background:#e6edf3;border-color:#e6edf3;color:#10151c}.vintage{border:2px solid #b8894a;background:#22170e;border-radius:18px}.vintage .b{background:repeating-linear-gradient(90deg,#4a2f18 0 6px,#3d2613 6px 12px);border-bottom:2px solid #b8894a}.vintage .dc:after{content:'';width:30px;height:30px;border-radius:50%;background:radial-gradient(circle at 50% 30%,#e9c88a,#8a5a26 70%);box-shadow:0 0 0 3px #3d2613,0 0 0 5px #b8894a,0 2px 6px rgb(0 0 0/.6)}.vintage .k b{font-family:Georgia,serif;letter-spacing:.2em;background:linear-gradient(100deg,#f5dca8,#d9a85a);-webkit-background-clip:text;background-clip:text}.vintage h3{font-family:Georgia,serif;color:#f5dca8}.vintage p{color:#e2cfa8}.vintage button.m{background:#d9a85a;border-color:#d9a85a;color:#2a1a08;border-radius:99px}.vintage button.n{border-radius:99px;border-color:#6b4a26;color:#f5dca8}.boreale{border-color:#4cf5b0;background:#071420}.boreale .b{background:linear-gradient(110deg,#0b3a3a,#1d5a46 30%,#3a2a6a 65%,#0b1630);background-size:200% 100%;animation:agent-aurora 8s ease-in-out infinite alternate}.boreale .dc:after{content:'\2728'}.boreale .k b{background:linear-gradient(100deg,#7dffcf,#4cf5b0 40%,#b48cff);-webkit-background-clip:text;background-clip:text}.boreale button.m{background:linear-gradient(90deg,#4cf5b0,#b48cff);border-color:#4cf5b0;color:#071420}.evento{border-color:#f5d547;background:#141206}.evento .b{background:#2b2606;border-bottom:2px dashed #f5d547}.evento .dc:after{content:'\1F4C5'}.evento .k b{background:linear-gradient(100deg,#fff3a6,#f5d547);-webkit-background-clip:text;background-clip:text}.evento h3{color:#fff3a6}.evento button.m{background:#f5d547;border-color:#f5d547;color:#2a2400}.sondaggio{border-color:#4cc9f0}.sondaggio .b{background:radial-gradient(circle at 18% 50%,#0d3b52,#081b2a 72%)}.sondaggio .dc:after{content:'\1F5F3\FE0F'}.sondaggio .k b{background:linear-gradient(100deg,#bdeeff,#4cc9f0);-webkit-background-clip:text;background-clip:text}.sondaggio .a{flex-direction:column;align-items:stretch}.sondaggio button.n{width:100%}.sondaggio button.m{background:#4cc9f0;border-color:#4cc9f0;color:#04222e;flex:none}.sondaggio .a{gap:4px;margin-top:6px}.sondaggio button.q{margin-right:0}.donazioni{border-color:#34c172;box-shadow:0 18px 50px rgb(0 0 0/.55),0 0 26px rgb(52 193 114/.35)}.donazioni .b{background:radial-gradient(circle at 18% 50%,#0f5132,#06231a 72%)}.donazioni .dc:after{content:'\1F49A'}.donazioni button.m{background:#15803d;border-color:#15803d;color:#ffffff}.contest{border-color:#27a0f5;box-shadow:0 18px 50px rgb(0 0 0/.55),0 0 26px rgb(39 160 245/.35)}.contest .b{background:repeating-linear-gradient(90deg,#0b2a4a 0 18px,#0a2340 18px 36px)}.contest .dc:after{content:'\1F3C6'}.contest button.m{background:#27a0f5;border-color:#27a0f5;color:#04223a}@keyframes agent-aurora{from{background-position:0 0}to{background-position:100% 0}}@keyframes agent-snow{from{background-position:0 -60px}to{background-position:0 60px}}@keyframes agent-twinkle{from{opacity:.35}to{opacity:1}}@keyframes spin{to{transform:rotate(360deg)}}
.b{position:relative;isolation:isolate}.b>*:not(.dc):not(.x){position:relative;z-index:1}.x{z-index:2}.dc{position:absolute;inset:0;z-index:0;pointer-events:none;overflow:hidden}.dc:before{content:'';position:absolute;inset:0}.dc:after{position:absolute;right:46px;top:50%;transform:translateY(-50%);font-size:32px;line-height:1;filter:drop-shadow(0 2px 6px rgb(0 0 0/.45))}.natale{border-color:#e8c063;overflow:visible;top:46px;left:44px}.natale .b{background:radial-gradient(circle at 18% 50%,#8a1626,#3a0b14 72%);border-radius:13px 13px 0 0}.natale .dc:before{background-image:radial-gradient(2px 2px at 12% 20%,#fff 50%,transparent 51%),radial-gradient(1.5px 1.5px at 30% 70%,#fff 50%,transparent 51%),radial-gradient(2px 2px at 55% 35%,#fff 50%,transparent 51%),radial-gradient(1.5px 1.5px at 72% 80%,#fff 50%,transparent 51%),radial-gradient(2px 2px at 88% 25%,#fff 50%,transparent 51%);animation:snow 6s linear infinite;opacity:.85}.natale .dc:after{content:'🎄'}.natale .k b{background:linear-gradient(100deg,#ffe08a,#fff4d6 50%,#e8c063);-webkit-background-clip:text;background-clip:text}.natale button.m{background:#e8c063;border-color:#e8c063;color:#3a0b14}.natale .t{background:linear-gradient(90deg,#d6303f,#e8c063);border-radius:0 0 0 13px}.natale:before{content:'';position:absolute;z-index:3;left:-35px;top:-45px;width:70px;height:58px;transform:rotate(-45deg);pointer-events:none;filter:drop-shadow(0 4px 6px rgb(0 0 0/.45));background:no-repeat center/contain url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 120 100'%3E%3Cdefs%3E%3ClinearGradient id='r' x1='0' y1='0' x2='1' y2='1'%3E%3Cstop offset='0' stop-color='%23ff4d5e'/%3E%3Cstop offset='1' stop-color='%23b3121f'/%3E%3C/linearGradient%3E%3C/defs%3E%3Cpath d='M14 78 C26 40 52 14 82 10 C98 8 108 18 104 30 C100 22 90 20 80 26 C66 36 64 60 66 78 Z' fill='url(%23r)'/%3E%3Cpath d='M18 60 C30 44 46 34 60 32' stroke='%23ffffff' stroke-opacity='.18' stroke-width='5' fill='none' stroke-linecap='round'/%3E%3Crect x='6' y='70' width='70' height='20' rx='10' fill='%23f7f7f2'/%3E%3Cpath d='M12 76 h58' stroke='%23d9d9d0' stroke-width='3' stroke-linecap='round' stroke-dasharray='2 6'/%3E%3Ccircle cx='106' cy='32' r='11' fill='%23f7f7f2'/%3E%3Ccircle cx='103' cy='29' r='4' fill='%23ffffff'/%3E%3C/svg%3E")}.anno{border-color:#b48cff}.anno .b{background:radial-gradient(circle at 18% 50%,#2b1a5e,#0a0820 72%)}.anno .dc:before{background-image:radial-gradient(2px 2px at 15% 30%,#ffd76a 50%,transparent 51%),radial-gradient(2.5px 2.5px at 38% 65%,#fff 50%,transparent 51%),radial-gradient(2px 2px at 60% 22%,#c9a8ff 50%,transparent 51%),radial-gradient(2px 2px at 78% 70%,#ffd76a 50%,transparent 51%);animation:tw 1.8s ease-in-out infinite alternate}.anno .dc:after{content:'🥂'}.anno .k b{background:linear-gradient(100deg,#ffd76a,#c9a8ff 55%,#8e7bff);-webkit-background-clip:text;background-clip:text}.anno button.m{background:#ffd76a;border-color:#ffd76a;color:#2a1a00}.pasqua{border-color:#f7a8c8}.pasqua .b{background:radial-gradient(circle at 18% 50%,#2f5a3a,#13261b 72%)}.pasqua .dc:before{background-image:radial-gradient(3px 3px at 14% 28%,#f7a8c8 50%,transparent 51%),radial-gradient(3px 3px at 34% 72%,#ffe58a 50%,transparent 51%),radial-gradient(3px 3px at 56% 30%,#c9b6ff 50%,transparent 51%),radial-gradient(3px 3px at 74% 74%,#9ee6b0 50%,transparent 51%);animation:tw 2.6s ease-in-out infinite alternate}.pasqua .dc:after{content:'🐣'}.pasqua .k b{background:linear-gradient(100deg,#f7a8c8,#ffe58a 50%,#9ee6b0);-webkit-background-clip:text;background-clip:text}.pasqua button.m{background:#9ee6b0;border-color:#9ee6b0;color:#0f2e19}.aggiorna .b{background:radial-gradient(circle at 18% 50%,#0f4a44,#071a20 72%)}.aggiorna .dc:before{background:repeating-linear-gradient(0deg,transparent 0 14px,rgb(44 245 164/.07) 14px 15px);animation:up 2.4s linear infinite}.aggiorna .dc:after{content:'⬆';color:#2cf5a4;font-weight:700}.servizio{border-color:#f5a524}.servizio .b{background:repeating-linear-gradient(135deg,#3a2806 0 14px,#2a1d04 14px 28px)}.servizio .dc:after{content:'⚠️'}.servizio .k b{background:linear-gradient(100deg,#ffc65c,#f5a524 60%,#ff8a3d);-webkit-background-clip:text;background-clip:text}.servizio button.m{background:#f5a524;border-color:#f5a524;color:#2a1800}@keyframes snow{from{background-position:0 -60px}to{background-position:0 60px}}@keyframes tw{from{opacity:.35}to{opacity:1}}@keyframes up{from{background-position:0 0}to{background-position:0 -30px}}
.pg{display:none}.on .pg{display:block}.on #tx,.on #ac,.on .lk{display:none}.br{height:7px;border-radius:99px;background:#1e2c44;overflow:hidden;margin:6px 0 7px}#bf{display:block;height:100%;width:0;background:linear-gradient(90deg,#2cf5a4,#27a0f5);border-radius:inherit;transition:width .3s}#bf.w{width:35%;animation:wt 1.2s ease-in-out infinite}#bf.ko{background:#e5484d}@keyframes wt{from{transform:translateX(-100%)}to{transform:translateX(290%)}}
.mt{font-size:12px;color:#aab6c4;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;font-variant-numeric:tabular-nums}.mt.ko{color:#ffb4a8;white-space:normal;max-height:32px}.ps{display:flex;align-items:center;gap:3px;white-space:nowrap;margin-top:9px;font-size:11.5px}.ps span{padding:3px 7px;border-radius:99px;border:1px solid #2a3850;color:#8fa0b5}.ps span.cur{border-color:#2cf5a4;color:#2cf5a4;background:rgb(44 245 164/.12);font-weight:600}.ps span.ok{color:#dbe6f2;border-color:#24533f}.ps span.ko{border-color:#e5484d;color:#ffb4a8}.ps b{color:#4a5a72;font-weight:400}#ra{display:none;margin-top:8px}.ps{display:none!important}
</style></head><body><div class="c {THEME}" id="c"><div class="b"><i class="dc"></i><div class="l"></div><div class="k"><b>AURORA</b><span>{KIND}</span></div><button class="x" onclick="go('close')">×</button></div>
<div class="d"><h3>{TITLE}</h3><p id="tx">{TEXT}</p>{LINKROW}<div class="a" id="ac">{NEVER}<button class="n" onclick="go('close')">{L_CLOSE}</button><button class="n m" onclick="go('{ACTION}')">{MAIN}</button></div>
<div class="pg" id="pg"><div class="br"><i id="bf"></i></div><div class="mt" id="mt">{L_START}</div><div class="ps" id="ps"></div><div class="a" id="ra"><button class="n" onclick="go('close')">{L_CLOSE}</button><button class="n m" onclick="go('update')">{L_RETRY}</button></div></div></div><i class="t" id="t"></i></div>
<script>
var L={L_JSON},prog=false,last=0,STEPS=L.steps;
function $(i){return document.getElementById(i)}
function go(a){if(a==='update')startProg();location.href='aurora-'+a+'://x/'}
function mb(b){return (b/1048576).toFixed(1).replace('.',',')}
function startProg(){prog=true;last=0;$('c').classList.add('on');$('t').style.display='none';upd({phase:'idle'})}
function upd(s){if(!prog){prog=true;$('c').classList.add('on');$('t').style.display='none'}
var ph=s.phase||'idle',i={starting:0,idle:0,downloading:0,verifying:1,ready:2,installing:2,restart:3}[ph],err=ph==='error';if(err)i=last;else last=i;
var h='';STEPS.forEach(function(n,k){var c=k<i?'ok':k===i?(err?'ko':'cur'):'';h+=(k?'<b>›</b>':'')+'<span class="'+c+'">'+(c==='ok'?'✓ ':'')+n+'</span>'});$('ps').innerHTML=h;
var bf=$('bf'),pc=s.percent==null?null:s.percent,m='';bf.className='';
if(ph==='downloading'&&pc!=null){bf.style.width=pc+'%';m=pc+'%';if(s.total)m+=' · '+mb(s.done)+' / '+mb(s.total)+' MB';if(s.speed_bps)m+=' · '+mb(s.speed_bps)+' MB/s';if(s.eta_s)m+=' · '+L.left.replace('{v}',s.eta_s)}
else if(ph==='starting'||ph==='idle'||ph==='downloading'){bf.className='w';m=ph==='starting'?L.opening:ph==='idle'?L.preparing:L.downloading}
else if(ph==='verifying'){bf.className='w';m=L.verifying}
else if(ph==='ready'){bf.style.width='100%';m=L.ready}
else if(ph==='installing'){bf.style.width='100%';m=L.installing}
else if(ph==='restart'){bf.style.width='100%';m=L.restart}
else{bf.style.width='100%';bf.className='ko';m=s.error||L.failed}
$('mt').textContent=m;$('mt').title=m;$('mt').className=err?'mt ko':'mt';$('ra').style.display=err?'flex':'none'}
var total={SECONDS},left=total,hover=false,c=$('c'),t=$('t');
c.onmouseenter=function(){hover=true};c.onmouseleave=function(){hover=false};
setInterval(function(){if(hover||prog)return;left-=100;t.style.width=Math.max(0,left/total*100)+'%';if(left<=0)go('close')},100);
try{var x=new AudioContext(),o=x.createGain();o.gain.value=.9;o.connect(x.destination);var n={UPDATE}?[523.25,659.25,783.99,1046.5,1318.5]:[523.25,659.25,783.99,1046.5],s=x.currentTime+.05;
n.forEach(function(f,i){var at=s+i*.085,g=x.createGain(),v=x.createOscillator();v.type='triangle';v.frequency.value=f;g.gain.setValueAtTime(.0001,at);g.gain.exponentialRampToValueAtTime(.16,at+.015);g.gain.exponentialRampToValueAtTime(.0001,at+.9);v.connect(g);g.connect(o);v.start(at);v.stop(at+.95)})}catch(e){}
</script></body></html>"#;

#[cfg(test)]
mod tests {
    fn signed(body: &serde_json::Value) -> (serde_json::Value, String) {
        use ring::signature::KeyPair;
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = ring::signature::Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let pair = ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let key: String = pair.public_key().as_ref().iter().map(|b| format!("{b:02x}")).collect();
        let text = body.to_string();
        let sig: String = pair.sign(text.as_bytes()).as_ref().iter().map(|b| format!("{b:02x}")).collect();
        (serde_json::json!({ "id": "0000abcd", "firmato": text, "firma": sig }), key)
    }

    #[test]
    fn i_messaggi_firmati_valgono_solo_con_la_firma_giusta_e_per_la_lingua() {
        let body = serde_json::json!({ "v": 2, "titolo": { "it": "Ciao", "en": "Hello" }, "testo": { "it": "Testo" }, "lingue": ["it", "en"],
            "posizione": "centro", "misura": "libera", "larghezza": 9999, "altezza": 10, "stile": "donazioni",
            "pulsanti": [{ "testo": { "it": "Apri" }, "link": "https://aurora.iu3wjq.com/sostieni/" }] });
        let (m, key) = signed(&body);
        let c = super::message_card(&m, "en", &key).unwrap();
        assert_eq!(c.title, "Hello");
        assert_eq!(c.text, "Testo");
        assert_eq!(c.link, "https://aurora.iu3wjq.com/sostieni/");
        assert!(c.centre);
        assert_eq!(c.size, (640.0, 180.0));
        assert_eq!(c.theme, "donazioni");
        assert!(super::message_card(&m, "fr", &key).is_none());
        // altra chiave (quella vera dell'autore) o testo cambiato: niente cartolina
        assert!(super::message_card(&m, "it", super::MESSAGES_KEY).is_none());
        let mut bad = m.clone();
        bad["firmato"] = serde_json::Value::String(m["firmato"].as_str().unwrap().replace("Ciao", "Truffa"));
        assert!(super::message_card(&bad, "it", &key).is_none());
    }

    #[test]
    fn le_serie_nascoste_sono_quelle_di_aurora_e_le_icone_seguono_le_stesse_regole() {
        let all = serde_json::json!({ "desktop": { "aurora-tema": "scuro", "aurora-messaggi-serie-nascoste": "[\"a\"]" }, "mobile": {} });
        assert_eq!(super::series_in(&all), vec!["a".to_string()]);
        let after = super::with_series(all, "donazioni-2026");
        assert_eq!(super::series_in(&after), vec!["a".to_string(), "donazioni-2026".to_string()]);
        assert_eq!(after["desktop"]["aurora-tema"], "scuro");
        assert_eq!(super::series_in(&super::with_series(serde_json::json!({}), "x")), vec!["x".to_string()]);
        assert!(super::valid_icon("🎄"));
        assert!(super::valid_icon("https://aurora.iu3wjq.com/logo.png"));
        assert!(!super::valid_icon("https://evil.example/x.png"));
        assert!(!super::valid_icon("<b>"));
        assert!(!super::valid_icon("https://aurora.iu3wjq.com/\"onerror=x"));
        let body = serde_json::json!({ "v": 2, "titolo": { "it": "Ciao" }, "testo": { "it": "t" }, "icona": "https://evil.example/x.png", "serie": "s1" });
        let (m, key) = signed(&body);
        let c = super::message_card(&m, "it", &key).unwrap();
        assert_eq!(c.icon, "");
        assert_eq!(c.series, "s1");
    }

    #[test]
    fn i_messaggi_senza_firma_solo_se_creati_prima_della_1_5_3() {
        let old = serde_json::json!({ "id": "0000abcd", "titolo": { "it": "Vecchio" }, "testo": { "it": "t" }, "creato": "2026-12-01T10:00:00.000Z", "link": "javascript:x" });
        let c = super::message_card(&old, "it", super::MESSAGES_KEY).unwrap();
        assert_eq!(c.title, "Vecchio");
        assert_eq!(c.link, "");
        let new = serde_json::json!({ "id": "0000abcd", "titolo": { "it": "Nuovo" }, "testo": { "it": "t" }, "creato": "2026-12-09T10:00:00.000Z" });
        assert!(super::message_card(&new, "it", super::MESSAGES_KEY).is_none());
        let none = serde_json::json!({ "id": "0000abcd", "titolo": { "it": "x" }, "testo": { "it": "t" } });
        assert!(super::message_card(&none, "it", super::MESSAGES_KEY).is_none());
    }

    #[test]
    fn il_numero_della_release_si_legge_dal_reindirizzamento() {
        assert_eq!(super::tag_from_location("https://github.com/wifi75/Aurora/releases/tag/v0.11.328").as_deref(), Some("v0.11.328"));
        assert_eq!(super::tag_from_location("/wifi75/Aurora/releases/tag/v1.2.3?x=1").as_deref(), Some("v1.2.3"));
        assert_eq!(super::tag_from_location("https://github.com/wifi75/Aurora/releases"), None);
        assert_eq!(super::tag_from_location("https://github.com/wifi75/Aurora/releases/tag/"), None);
        assert_eq!(super::tag_from_location("https://github.com/wifi75/Aurora/releases/tag/latest"), None);
    }

    use super::*;

    #[test]
    fn l_icona_da_promuovere_e_quella_di_aurora() {
        assert!(is_aurora_icon(r"C:\Users\IU3ABC\AppData\Local\Aurora\aurora-desktop.exe"));
        assert!(is_aurora_icon(r"C:\PROGRAM FILES\AURORA\AURORA-DESKTOP.EXE"));
        assert!(!is_aurora_icon(r"C:\Windows\explorer.exe"));
        assert!(!is_aurora_icon(""));
    }

    #[test]
    fn la_lingua_di_aurora_sceglie_i_testi_e_senza_testi_suoi_vale_l_inglese() {
        assert_eq!(lang_index("it"), 0);
        assert_eq!(lang_index("en"), 1);
        assert_eq!(lang_index("pt"), 5);
        // una lingua che i testi dell'agente non hanno (l'olandese, o nessuna scelta) vale l'inglese
        assert_eq!(lang_index("nl"), 1);
        assert_eq!(lang_index("ru"), 1, "il russo non e' nelle sei lingue fisse: i testi li prende da tr_ru");
        assert_eq!(lang_index(""), 1);
        assert_eq!(lang_index("klingon"), 1);
        assert_eq!(tr_in(1, "open"), "Open Aurora");
        assert_eq!(tr_in(0, "open"), "Apri Aurora");
    }

    #[test]
    fn il_collegamento_della_cartolina_mostra_il_nome_del_sito() {
        assert_eq!(link_host("https://aurora.iu3wjq.com/rapporti/v1/vai/abc"), "aurora.iu3wjq.com");
        assert_eq!(link_host("https://www.example.org?x=1"), "example.org");
        assert_eq!(link_host(""), "");
        assert_eq!(link_host("javascript:alert(1)"), "");
        assert_eq!(link_host("mailto:a@b.c"), "");
    }

    #[test]
    fn ogni_testo_c_e_in_tutte_e_sei_le_lingue() {
        let keys = [
            "open", "check", "quit", "err_tx", "err_local", "err_noinstall", "err_status", "err_noresp", "k_update", "upd_ready", "upd_now",
            "k_updates", "uptodate", "uptodate_t", "fail", "fail_t", "open_btn", "never", "k_prop", "storm", "storm_t", "ten", "ten_t", "dxped",
            "k_daily", "daily", "daily_t", "close", "retry", "start", "s1", "s2", "s3", "s4", "left", "p_opening", "p_preparing",
            "p_downloading", "p_verifying", "p_ready", "p_installing", "p_restart", "p_failed",
        ];
        for key in keys {
            for l in 0..6 {
                assert!(!tr_in(l, key).is_empty(), "manca {key} nella lingua {l}");
            }
        }
    }
}
