# Aurora — Multimode Ham Radio Station

[![Download](https://img.shields.io/github/downloads/wifi75/Aurora/total?label=Download&color=2ea44f&logo=github)](https://github.com/wifi75/Aurora/releases)
[![Sans virus](https://img.shields.io/badge/Sans%20virus-0%20d%C3%A9tection-2ea44f?logo=virustotal&logoColor=white)](https://www.virustotal.com/gui/file/863f1515768af8a8d025c28edd7cf228e744abaa07862b547093f40dab6a3c17)
![Visite](https://visitor-badge.laobi.icu/badge?page_id=wifi75.Aurora&left_text=Visite&left_color=%23555&right_color=%238e7bff)
[![Faire un don](https://img.shields.io/badge/Faire%20un%20don-PayPal-00457C?logo=paypal&logoColor=white)](https://www.paypal.com/donate/?hosted_button_id=MY55Q6GDQEH8L)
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

*À Aurora, ma fille : la lumière qui a donné son nom à ce programme.* ♥

[English](README.md) · [Italiano](README.it.md) · [Deutsch](README.de.md) · **Français** · [Español](README.es.md) · [Português](README.pt.md)

🌐 **[Site](https://aurora.iu3wjq.com/fr/)**

📘 **Manuel :** [manuel PDF (français)](https://aurora.iu3wjq.com/manuals/aurora-manual-fr.pdf) · [guides en ligne](https://aurora.iu3wjq.com/fr/docs/) · dans Aurora : menu **Guide** (`#/guida`).

> 🙏 **Un merci spécial à ON7KEC (Luc)** : son engagement à tester à fond chaque version, avec ses idées, son aide, ses conseils et sa chasse aux bogues, est une grande aide pour amener Aurora là où il en est aujourd'hui. Voir [SOSTENITORI.md](SOSTENITORI.md).

> ### Télécharger Aurora
> [![Download](https://img.shields.io/badge/Download-Aurora--Setup.exe-1E90FF?logo=windows&logoColor=white)](https://github.com/wifi75/Aurora/releases/latest/download/Aurora-Setup.exe) [![Download](https://img.shields.io/badge/Download-Aurora--Linux--x86__64.AppImage-FCC624?logo=linux&logoColor=black)](https://github.com/wifi75/Aurora/releases/latest/download/Aurora-Linux-x86_64.AppImage) [![Download](https://img.shields.io/badge/Download-Aurora--Linux--amd64.deb-A81D33?logo=debian&logoColor=white)](https://github.com/wifi75/Aurora/releases/latest/download/Aurora-Linux-amd64.deb) [![Download](https://img.shields.io/badge/Download-Aurora--macOS.dmg-000000?logo=apple&logoColor=white)](https://github.com/wifi75/Aurora/releases/latest/download/Aurora-macOS.dmg) [![latest](https://img.shields.io/github/v/release/wifi75/Aurora?label=latest)](https://github.com/wifi75/Aurora/releases/latest)
>
> La version 0.11.284 a été analysée avec [VirusTotal](https://www.virustotal.com) (environ 70 antivirus) et Windows Defender : aucun antivirus ne la signale ([résultat](https://www.virustotal.com/gui/file/863f1515768af8a8d025c28edd7cf228e744abaa07862b547093f40dab6a3c17)).
>
> **[Installateur Windows (dernière version)](https://github.com/wifi75/Aurora/releases/latest/download/Aurora-Setup.exe)** · [Page de la dernière version](https://github.com/wifi75/Aurora/releases/latest)
>
> [![Linux](https://img.shields.io/badge/Guide-Linux-E95420?logo=ubuntu&logoColor=white)](https://github.com/wifi75/Aurora/blob/main/docs/linux.fr.md)
>
> 🐧 **[Linux (non testée par l'auteur, sans assistance) : AppImage, .deb ou compilation en une commande](https://github.com/wifi75/Aurora/blob/main/docs/linux.fr.md)**
>
> 🍓 **[Raspberry Pi / ARM 64 bits : Aurora-Linux-aarch64.AppImage et Aurora-Linux-arm64.deb](https://github.com/wifi75/Aurora/blob/main/docs/raspberry.fr.md)** — Raspberry Pi 5 recommandée avec 4 Go ou plus ; le Pi 4 est à la limite ; système 64 bits requis. Pas encore testée sur une vraie Raspberry.
>
> 🍎 **[macOS (non testé par l'auteur, sans assistance) : Aurora-macOS.dmg pour Apple Silicon et Intel](https://github.com/wifi75/Aurora/releases/latest/download/Aurora-macOS.dmg)** — non signé par Apple : au premier lancement clic droit › Ouvrir (ou `xattr -cr /Applications/Aurora.app`). Pour le CAT installe Hamlib avec `brew install hamlib`. Les mises à jour s’installent depuis l’app (« Installer et redémarrer »), comme sous Windows : garde Aurora dans Applications, pas ouverte depuis le .dmg ; au premier lancement après une mise à jour, macOS peut redemander une confirmation, car Aurora n’est pas signée par Apple.

Une station radioamateur multimode d'un genre nouveau (FT8, FT4, JT65, JT9, JT4, Q65, MSK144, FST4, FST4W, WSPR, JTTY, PSK31/PSK63, RTTY, CW, Olivia, Contestia, SSTV et satellites) : interface percutante, automatisation des QSO et commande à distance depuis un téléphone. Elle possède son propre moteur de décodage et d'émission ; Aurora est cerveau, moteur et écran.

Conception et développement : Tiziano Cassone (IU3WJQ)

## État

Version 1.6.56 : moteur propre multimode (FT8, FT4, JT65 A/B/C, JT9, JT4 A–G, Q65, MSK144, FST4, FST4W, WSPR et JTTY) avec réception et émission, CAT pour toutes les radios et affichage de la radio, plus les pages PSK31/PSK63, RTTY, CW, Olivia, Contestia (et SSB pour le log et les concours en phonie), SSTV et Satellites.

- **1.6.56** : l'Automatisation a une nouvelle case « Déjà contactée », désactivée par défaut (#255) ; la ligne séparatrice des périodes montre l'heure, la date UTC et la bande (#258) ; en CW la barre du bas a RST, Nom, QTH et un bouton « Log » (#254)
- **1.6.55** : dans la ligne séparatrice des périodes, la bande apparaît à côté de l'heure (#258) ; en FT8/FT4, le même indicatif sur la même bande dans les 10 minutes n'est plus enregistré deux fois dans le log (#261)
- **1.6.54** : nouvelle option « Garder la liste quand la fréquence ou la bande change » (#258) ; les listes shift et baud du RTTY s'ouvrent vers le haut (#257) ; champ « Indicatif » toujours visible en CW (#254) ; nouveau mode PSK125 (#260).
- **1.6.53** : CW par la ligne DTR/RTS : la vitesse (touches +/-, macro `<WPM>`) change maintenant aussi pendant le QSO (#254).
- **1.6.52** : pas de 73 après le RR73 d’une ligne Fox, même si le décodage se termine en retard (#254).
- **1.6.51** : la photo de la station en QSO (QRZ.com / HamQTH) se déplace où l’on veut et peut aller dans une fenêtre séparée, aussi sur un deuxième écran.
- **1.6.50** : page Log : case facultative « PSK31/PSK63 dans le champ MODE (pour EasyLog) » pour les logiciels de log qui ne lisent pas le sous-mode ADIF (#251).
- **1.6.49** : CW par la ligne DTR ou RTS d’un port COM (Windows, #250) ; spectre radio large du RTL-SDR, facultatif, dans Satellites (#191) ; « Bandes ouvertes » peut être masqué (Réglages › Apparence et alertes › Fenêtres) ; pas de 73 après le RR73 d’une ligne Fox (#254) ; Ajouter un QSO propose aussi les bandes hautes comme le 13cm du QO-100 (#253) ; GridTracker reçoit toujours votre locator actuel.
- **1.6.48** : SSTV : l’accord automatique (AFC) ne bouge plus qu’avec de bonnes impulsions de synchronisation, donc avec des signaux faibles ou avec évanouissement il ne glisse plus d’environ +100 Hz pendant une image (#244).
- **1.6.47** : dispositions des fenêtres avec un nom : boutons colorés dans la barre et gestion dans les Réglages (#247, facultatif) ; Linux embarque désormais le même Hamlib que Windows, compilé depuis la source officielle, pour que les radios récentes comme le FTX-1 apparaissent (#246) ; nouvelle option « Écrire dans le journal seulement la fréquence de la radio » (#248, désactivée par défaut).
- **1.6.46** : Satellites : nouvelle carte Spectre avec l’audio reçu (#191) ; macros : `<ACQDELAY:8s>` avec le « s » et noms de macros en majuscules ou minuscules (#245) ; pays et distance lisibles avec la teinte pleine.
- **1.6.45** : SSTV : avec des signaux faibles, l’accord automatique (AFC) ne s’éloigne plus beaucoup de la valeur mesurée au début de l’image (#244).
- **1.6.44** : SSTV : l’accord automatique (AFC) ne dérive plus sur les images sombres (#244).
- **1.6.43** : SSTV : accord automatique (AFC) plus stable avec les signaux faibles (#244).
- **1.6.42** : transverter : interrupteur « Transverter en cours d’utilisation » sur chaque ligne, pour qu’Aurora convertisse ce que la radio lit même si elle est déjà sur la FI (#197).
- **1.6.41** : SSTV : les modèles ont un aperçu, un clic le charge sur l’image prête à émettre (#243) ; listes de messages : taille « Petite » pour le séparateur entre les périodes (#240).
- **1.6.40** : SSTV : la radio revient sur la dernière fréquence SSTV utilisée ; si la fréquence de la radio n’est pas encore connue à l’ouverture d’une page, la radio n’est plus déplacée (elle pouvait sauter sur la dernière bande FT8, #242).
- **1.6.39** : listes de messages : taille et couleur du séparateur entre les périodes ; la fenêtre de l’indicatif (LoTW, pays) apparaît maintenant juste sous l’indicatif même quand la taille du texte n’est pas 100 % (#240) ; l’heure de la ligne de début de période de la cascade reste alignée.
- **1.6.38** : automatisations : les plafonds « réponses d’affilée sans QSO » et « réponses par jour » se règlent maintenant dans la page Automatisations ; avec un concours actif les automatisations restent éteintes (un concours se fait avec l’opérateur présent) ; nouveau règlement du concours FT4 Field Day ; ligne de début de période plus épaisse dans la cascade ; plus de polices Windows ; conseil sur l’antivirus dans l’installateur (#239, #240).
- **1.6.37** : rotor, le port COM n’est plus occupé au redémarrage par un rotctld resté ouvert (#237).
- **1.6.36** : page Audio refaite, avec le résumé de la carte utilisée pour la réception, l’émission et les alertes, et le choix de la carte pour les alertes sonores ; SSTV : après « Tonalité seule » on reste en émission (#235).
- **1.6.35** : la mise à jour ne reste plus bloquée avec Avast (la petite fenêtre est en haut à droite et pas toujours au premier plan ; photos d’exemple SSTV dans le dossier « esempi ») ; textes « protégé par le système » ; guides Linux avec les mots de passe dans le trousseau.
- **1.6.34** : sous Linux, les mots de passe des services (eQSL, LoTW, Club Log, QRZ…) sont maintenant enregistrés dans le trousseau du système (#198) ; après ton RR73/73 Aurora ne renvoie plus le report (#232) ; le test d’accès à LoTW accepte le Status Report de LoTW (#231).
- **1.6.33** : dans la fenêtre « Fichier pour le sponsor » du contest, « Enregistrer le fichier » ouvre maintenant « Enregistrer sous » dans le programme Windows et indique où le Cabrillo, l’EDI ou l’ADIF a été mis (#229) ; depuis un navigateur ou un téléphone il se télécharge comme avant.
- **1.6.32** : le Guide explique maintenant comment adapter Aurora à un petit écran (portable) : taille du texte de 60 % à 160 % (Réglages › Général › Taille du texte, ou Ctrl +, Ctrl −, Ctrl 0), taille automatique au démarrage et « Panneaux affichés » pour retirer les panneaux inutiles (#228) ; corrections de bugs mineurs (un avertissement répété dans le journal n’apparaît plus qu’une fois).
- **1.6.31** : panneau DX Cluster : la barre des filtres est plus courte (Bande, Mode, « Nouveaux seulement » et recherche) ; Spotteur, « Mes spots », « Sans skimmers » et « Ouvrir la page du mode » sont passés dans la fenêtre « Options du DX Cluster », avec un avis en haut quand l’un est activé (#226) ; corrections de bugs mineurs.
- **1.6.30** : l’avertissement sur la fréquence audio Tx (hors de 200-2700 Hz) indique maintenant où le signal arrive vraiment, et ne semble plus faux avec Tx à 2673 Hz (#225) ; corrections de bugs mineurs.
- **1.6.29** : SSTV : le pic de synchro à 1200 Hz se voit bien dans l’histogramme des tons, avec sa propre échelle limitée (étiquette « ×gain »), un pic maintenu et un repère vert ; sans synchro le bruit n’est pas grossi (#218) ; corrections de bugs mineurs.
- **1.6.28** : panneau Émission : étiquette rouge « FOX » et, sur les fréquences protégées, un avertissement avec le bouton « Désactiver Fox » (#219, #220, #223) ; une fenêtre séparée remise à sa place ne se rouvre plus à chaque démarrage (#222) ; SSTV : un signal bruité mais continu ne ferme plus l’image après 2 s de lignes sales, luminosité et contraste partent de 115 %, les images partielles restent à leur place dans « Reçues » (#218, #221) ; corrections de bugs mineurs.
- **1.6.27** : SSTV : avec l’écoute SSTV active, le réglage AUTO du volume d’entrée reste immobile, et avec des signaux faibles l’image n’est plus abandonnée pour un fading de quelques secondes (#218) ; corrections de bugs mineurs.
- **1.6.26** : SSTV : curseurs « Luminosité » et « Contraste » pour l’image reçue, sous « Vue » dans le menu de gauche, avec « Rétablir la luminosité » ; ils ne changent que l’affichage, le fichier enregistré reste tel quel (#218) ; corrections de bugs mineurs.
- **1.6.25** : Automatismes : nouvelle option « Répondre aussi aux stations qui terminent un QSO (73 / RR73 comme un CQ) », désactivée d’origine (#214) ; Log : l’import ADIF peut mettre à jour les confirmations des QSO déjà présents, désactivé d’origine (#213), et dans le programme Windows ouvre la fenêtre « Ouvrir » de Windows (#200, #213) ; RTL-SDR : le « Gain automatique » est réglé par Aurora sur les échantillons IQ au lieu de l’AGC de la puce qui saturait (#191) ; Hamlib Dummy : le PTT sur RTS/DTR commute à nouveau (#216) ; corrections mineures.
- **1.6.24** : Automatismes : un DX qui répond à un autre est libéré et n’est plus rappelé quand Activer Tx se rallume, et en « Répondre aux CQ » le rallumage d’Activer Tx ne lance plus de CQ (#200, #214) ; le Hound automatique ne prend plus pour un Fox une station normale qui répond à mon appel sous 1000 Hz (#200) ; RTL-SDR : l’erreur « tuner non reconnu » indique les octets lus aux deux adresses I2C (#199) ; corrections de bugs mineurs.
- **1.6.23** : nouvel onglet « Statistiques du log » dans Statistiques (PC seulement) : filtres Année, Bande et Mode, totaux, pays DXCC, confirmés et QSO le plus lointain, QSO par mois, bande et mode, diplômes DXCC/WAZ/WAS, confirmations LoTW/QRZ.com/eQSL/papier et carte horaire jour × heure UTC ; le son « QSO enregistré » joue maintenant toujours depuis la fenêtre principale (#209, #210).
- **1.6.22** : FT8 : « SNR comme WSJT-X » au choix (désactivé d’usine) ; Log : liste des QSO non importés d’un fichier ADIF (avec CSV), total des QSO à côté du titre, liste des décodages de 100 à 1000 lignes ; clic droit sur la touche Auto pour choisir « Répondre aux CQ » ou « Appeler CQ » ; SDR (bêta) : les clés R828D qui ne sont pas des Blog V4 se verrouillent de nouveau, SoapySDR trouve les récepteurs avec PothosSDR et ne ferme plus Aurora ; IC-820H : les petits clics du bouton restent ; Activité de bande : filtres lisibles et colonnes en fenêtre étroite ; corrections mineures.
- **1.6.21** : Automatismes : nouvel interrupteur « Pendant que j’appelle CQ, ne répondre qu’aux stations qui me répondent » (activé d’usine, comme WSJT-X), le 73 final n’est plus remplacé et un QSO en cours n’est plus interrompu ; Modes numériques : la touche AutoCQ allumée et Échap (une fois) coupent l’Auto CQ ; barre de période Q65 selon le sous-mode ; SDR (bêta) : message clair quand la PLL du tuner ne s’accroche pas, SoapySDR comme seconde bibliothèque (Bêta, éteinte d’usine) ; IC-820H plus stable en tournant le bouton ; cascade du téléphone plus basse ; corrections de bugs mineurs.
- **1.6.20** : Les automatismes envoient le 73 du QSO qui se termine avant de répondre à un autre CQ ; JTTY émet de nouveau ; cascade horizontale pour MSK144 (temps de gauche à droite, fréquence à la verticale, comme le graphique rapide de WSJT-X) ; les boutons DX/IOTA/POTA de Tx6 se modifient à nouveau ; Doppler d’émission plus stable avec l’IC-820H ; fenêtre RX libre (aussi à côté d’Activité de la bande) ; comptage DXCC selon le pays écrit dans le journal ; squelch réglable pour la SSTV analogique ; téléphone : écoute de l’audio reçu par le PC (nouveau, pas encore essayé avec un vrai téléphone) ; corrections de bugs mineurs.
- **1.6.19** : Modes numériques : l’avis « Émission interrompue » indique maintenant la raison (aussi dans le journal) ; paquet d’assistance plus complet (dernière heure de trafic avec les indicatifs masqués, automatismes et mémoire du PC) ; corrections de bugs mineurs.
- **1.6.18** : SDR (bêta) accord libre sans radio (100 kHz à 1,766 GHz) et fréquence libre avec la radio connectée (pas encore testés avec une vraie clé) ; fenêtre RX de nouveau visible avec le Log sur le second écran ; corrections de bugs mineurs.
- **1.6.17** : CAT avec Hamlib de nouveau stable après une réponse lente de la radio (mauvaise fréquence, split non appliqué) ; SDR (bêta) plus léger (recherche des clés USB toutes les 20 s) ; modificateur du CQ en Tx6 : DX, IOTA, POTA d’usine, boutons alignés ; couleurs plus lisibles ; corrections de bugs mineurs.
- **1.6.16** : récepteur RTL-SDR en BÊTA (Paramètres › SDR (bêta), désactivé par défaut, pas encore essayé avec une vraie clé : testeurs bienvenus) ; SSTV : nouveau mode MP73 ; WSPR : bon pays de l’émetteur ; Cat4OM : VFO B sur l’affichage de la radio (#196) ; téléphone : association conservée si le navigateur perd le cookie ; élément de menu choisi et lignes colorées plus lisibles ; corrections de bugs mineurs.
- **1.6.15** : nouvelle option « Lignes compactes » (Paramètres › Apparence › Liste et unités, désactivée par défaut) pour des listes de messages plus basses et sans lignes de séparation ; cinq nouvelles pages simples du Guide (premier contact FT8, relier la radio, première image SSTV, glossaire, mieux voir et entendre) et corrections du Guide ; le texte de la commande de macro <TUNE> dit comment elle fonctionne vraiment ; corrections mineures.
- **1.6.14** : FT8 : le double clic sur une ligne DXpedition « A RR73; B <DX> rpt » appelle le DX entre < >, comme WSJT-X (#193) ; l’Activité de bande garde le dernier message de la station du QSO avec « Messages du QSO seulement dans la fenêtre RX » activé (#193) ; nouvelle page du Guide « Mon premier QSO en CW » et pages des macros et du CW plus simples ; Log : colonne Pays vide remplie depuis cty.dat ; corrections mineures.
- **1.6.13** : Activité de bande : la station appelée ne disparaît plus de la liste (#193) ; FT8 : les messages avec /R sont écartés hors contest, comme dans WSJT-X (#193) ; texte lisible sur les lignes colorées par un programme connecté ; SSTV : visionneuse plus nette, « Nouvelle / Tout effacer » avec confirmation, fréquence de la bande utilisée au lieu de toujours 20 m, FSK ID final gardé dans les modes lents, 17 nouvelles images d'exemple ; corrections de bugs mineurs.
- **1.6.12** : Décalage de fréquence pour les transverters (réglages Radio, désactivé par défaut) ; NAVTEX en réception seule sur la page des modes texte (#191) ; FT8 : les faux décodages « CQ INDICATIF/R LOCATOR » sont écartés comme dans WSJT-X (#193) ; SSTV, l’aperçu d’Émettre est redessiné au retour de Recevoir (#189) ; corrections de bugs mineurs.
- **1.6.11** : Cascade plus légère sur les PC avec peu de processeurs : avec « PC lent » activé ou quand la cascade prend du retard, elle est calculée plus légèrement, le décodage reçoit toujours tout l’audio (#186) ; corrections mineures.
- **1.6.10** : SSTV, onglet Émettre avec la disposition de Recevoir : grand aperçu, bande de spectre et cascade dessous, panneaux déplaçables et « Rétablir la disposition » (#189) ; Guide mis à jour ; corrections mineures.
- **1.6.9** : Satellites : le Doppler ne déplace plus la radio page fermée (#190) ; FM données automatique seulement sur 144,500 (#188) ; SSTV, onglet Émettre : bouton « Taille réelle » (#189) ; paquet d’assistance avec les réglages de la Séquence (#182) ; corrections mineures.
- **1.6.8** : SSTV, onglet Émettre : « + Photo reçue » prend toujours la dernière image arrivée ; aperçu de la composition plus grand sur écran large (#189) ; corrections mineures.
- **1.6.7** : seule la fenêtre RX garde les messages du DX adressés à d’autres, Activité de bande et téléphone comme dans la 1.6.5 (#173) ; messages pour nous avec indicatifs composés reconnus ; fenêtre Émission : « Contacté/✔ » mis à jour après chaque QSO, confirmations par carte QSL sans Club Log, signe LoTW plus stable (#187) ; Guide du Split corrigé ; plus de faux paquets « crash » sous Windows ; corrections mineures.
- **1.6.6** : fenêtre RX : les lignes de la station appelée adressées à d’autres ne disparaissent plus à notre émission suivante (#173) ; fenêtre Émission : le signe « LoTW » du DX vient uniquement de la liste ARRL et seulement pour l’expéditeur (#187) ; « FM données sur les fréquences FM » : les fréquences d’appel SSTV 144.500 et 432.500 MHz comptent comme FM (#188) ; corrections mineures.
- **1.6.5** : option, désactivée par défaut, pour voir dans la fenêtre Émission si le DX utilise LoTW et s’il est déjà contacté ou confirmé (#187) ; option, désactivée par défaut, pour continuer d’appeler dans un pile-up avec le seul interrupteur Tx/Rx Split (#182) ; plus de faux paquets « crash » après une mise à jour ; plus léger en CPU et en mémoire.
- **1.6.4** : avec « Split : Rig », si la radio n’accepte pas le split, Aurora n’émet pas pendant cette période (avis « Émission annulée : split non appliqué ») et réessaie à la suivante ; avec Hamlib, il vérifie aussi que la radio est vraiment en split.
- **1.6.3** : clic sur les chiffres de la fréquence en haut à droite pour la taper, molette de la souris sur le chiffre (option désactivée d’usine) ; option, désactivée d’usine, qui met la radio en USB données au passage à un mode numérique, avec Hamlib et TCI (#173).
- **1.6.2** : la fenêtre RX garde ses lignes (#173) ; Lorenzo se ferme en décochant la case et se masque avec le X, se rouvrant aussitôt ; pastilles « non confirmé = nouveau » dans le Filtre de l’Activité de bande (#183) ; l’Activité de bande ne se vide plus avec le split (#185) ; fiche de l’indicatif stable et estimation facultative de l’azimut depuis le centre du pays (#184) ; split et TCI vérifiés avant d’émettre ; Wait and Call reste armé après un arrêt dû au QRM, « DE <indicatif> 73 » lance l’appel, QRZ dirigé, Tx jusqu’au 73 facultatif en MSK144/Q65. Testé avec les tests automatiques, pas encore sur l’air.
- **1.6.1** : Lorenzo s’ouvre dès qu’on coche la case, la Terre se dézoome à la molette, fenêtre déplaçable, barre en ordre, radar et tableau dans la zone libre, faisceau du radar qui tourne toujours ; cascade en mode compatible (sans carte graphique) quand WebGPU et WebGL2 ne marchent pas (#182).
- **1.6.0** : Lorenzo – Ham Radio Alert, fenêtre d’alertes facultative (désactivée d’usine) avec Terre NASA, radar du faisceau et tableau des diplômes, listes de recherchés et d’ignorés, règles par type pour son, voix, popup et téléphone, États américains et provinces canadiennes, activité par bande et indices solaires ; FM données écrit automatiquement sur les fréquences FM (option, #180) ; les trois boutons de CQ du Tx6 sont modifiables ; la cascade réessaie toute seule au lieu de rester éteinte (#182). Testé avec des tests automatiques, pas encore en onde.
- **1.5.9** : l’onglet Émettre du SSTV montre le spectre et la cascade du signal émis ; vue « Nettoyée » en direct à la réception et graphique d’accord analogique plus réactif ; la réception se ferme dès la fin du signal ; « Enregistrer » de l’image nettoyée corrigé ; cadres SSTV sur grille et menu latéral plus large ; modes FM et FM données écrits dans la radio (#180) ; avis « aucune radio connectée » une seule fois (#179) ; menus des filtres du cluster de nouveau visibles ; sortie HamDRM plus forte de 1,5 dB. Vérifié par des tests automatiques, pas encore en direct.
- **1.5.8** : auto-spot POTA facultatif pour les activateurs ; en chasse POTA, on peut rappeler une station qui a changé de parc ; couleurs des indicatifs de JTAlert et requêtes UDP plus tolérantes. Vérifié par des tests automatiques, pas encore sur le terrain.
- **1.5.7** : cadre d'accord pour la SSTV numérique (HamDRM) avec spectre, cascade et repères des pilotes ; menu et contenu SSTV centrés en fenêtre large ; vue « Propre » corrigée ; bandes de miniatures avec petites flèches ; interrupteurs activés plus visibles ; AUTO du niveau d'entrée monte aussi à très faible volume.
- **1.5.6** : page SSTV avec un menu latéral unique (Émettre | Recevoir, fréquence en kHz, mode, vue, envoi), une seule ligne d’état, image 4:3, panneaux déplaçables et redimensionnables avec « Rétablir la disposition », écoute toujours active ; adresse CI-V aussi en hexadécimal (B2, B2h, 0xB2).
- **1.5.5** : compositeur SSTV avec macros, calques réordonnés par glisser, calques masqués et image reçue glissée ; histogramme d’accord SSTV plus lisible ; barre d’émission SSTV sur une ligne ; SSTV numérique (HamDRM) compatible avec QSSTV et EasyPal, avec témoins de réception et options avancées ; modificateur du CQ en FT8/FT4 avec trois choix rapides ; « Saisir le QSO » des modes numériques avec champs en plus, Enregistrer et Effacer ; « Nettoyée » en SSTV n’abîme plus les bonnes images.
- **1.5.1–1.5.4** : QSL Manager dans une fenêtre à part (second écran) ; cartes des messages avec un lien visible et cliquable ; SSTV numérique seulement sur les fréquences IARU R1 ; au démarrage une affiche pour les dons (au plus 4 fois, jamais pendant l’émission ou un QSO, jamais sur le téléphone). 1.5.3 : messages de l'auteur signés avec 20 styles, icône, plus de boutons et « Ne plus afficher » (dans Aurora et la barre des tâches) ; journal SSTV avec la bonne fréquence ; activité de bande WSPR/FST4W avec les filtres ; mode de la radio depuis le spot aussi avec Cat4OM, TCI et OmniRig. 1.5.4 : la carte de mise à jour n’affiche plus « connexion non privée » sur les réseaux d’entreprise.
- **Station** : liste des messages comme dans JTDX (pays avec drapeau, distance, lignes colorées par type, indicatif appelé et appels qui te sont adressés mis en évidence), cascade WebGPU/WebGL2 avec barres Rx/Tx déplaçables, Tx1–Tx6 avec la phase du QSO, barre de bandes et de mode (FT8/FT4) avec changement depuis la page.
- **File des appelants** : clic droit sur une station qui appelle pour la mettre en file (étiquette «IN CODA» avec sa place) ; une fois le QSO enregistré, Aurora répond au premier ; l'interrupteur «Risp. a tutti» met automatiquement en file qui t'appelle ; «Canc DX» arrête aussitôt l'émission. Moteur propre uniquement.
- **Modes** : depuis le sélecteur FT8, FT4, JT65 (sous-modes A/B/C avec moyenne des périodes, pour l'EME), JT9, JT4 (A–G), Q65, MSK144 (5/10/15/30 s et messages «Sh»), FST4 et FST4W (périodes de 15 s à 30 min), WSPR-2 (balise avec pourcentage de Tx), JTTY (clavier à clavier en 4-GFSK à 31,25 bauds, trames de 1,888 s, avec boutons Run / S&P / Chat et macros F1-F8 ; étiquettes des indicatifs sur la cascade, un clic règle DX Call et, au choix, la fréquence Tx ; depuis WSJT-X 3.3.0), plus les pages PSK31/PSK63, RTTY, CW, Olivia, Contestia, SSTV, WEFAX (cartes météo, réception seule) et Satellites (suivi, Doppler, rotor) ; interrupteur «JT65+JT9» pour les décoder ensemble (après un changement de mode, compter une à deux minutes) ; Fox/Hound (aussi UltraFOX) avec sauts de fréquence et «Filtro» (il ne décode qu'à ±60 Hz autour de Rx, ±290 Hz en Hound, en FT8) ; mode SWL comme JTDX. État et parité avec JTDX dans `docs/2026-10-26-jt65-jt9.md` (documentation en italien).
- **SSB et concours en phonie** : mode SSB avec vue à trois colonnes (journal, saisie du QSO sur une ligne, DX Cluster) et concours en phonie ; barre des bandes directes avec les fréquences IARU R1.
- **Macros et rotor** : barre des macros avec roue dentée, lignes Ctrl/Shift et police des boutons au choix ; rotor plus petit et déplaçable, commandable d'un clic sur la rose des vents.
- **Journal de contest** : le journal du contest montre l’échange envoyé et reçu (numéro de série, État ou section) dans deux colonnes choisies avec le crayon ; l’assistant du premier démarrage n’affiche plus les avertissements de la station pendant qu’on le remplit.
- **Paquet d’assistance** : le paquet qu’Aurora envoie à qui la développe contient maintenant les commandes envoyées à la radio avec les réponses, les réglages et l’état de la radio, le PC, l’audio, la fenêtre, les dernières erreurs de la page et un résumé du journal (toujours sans données personnelles) ; sur les Icom sans mode données dans Hamlib (IC-756PRO), Aurora ne sort plus la radio de l’USB-D.
- **Icom IC-756PRO** : avec Hamlib la radio ne se retrouve plus sur le VFO B après le redémarrage d’Aurora (le VFO B n’est plus lu si la radio ne dit pas sur quel VFO elle est).
- **QSO et commandes** : le PTT ne s’allume plus puis ne s’éteint plus en fin de QSO quand le dernier message du DX est décodé en retard (la transmission commencée se termine, comme dans WSJT-X) et les boutons de la fenêtre Commandes montrent toute leur bordure inférieure.
- **Logger32** : le Guide explique la carte UDP (port 2237), comment l'ouvrir et le diagnostic.
- **RTTY** : choix « Diddle en attente » (activé par défaut) : le bouton RX/TX en bas met en émission même avec la case vide et envoie le diddle comme MMTTY et fldigi ; il se désactive dans les réglages.
- **CW via TCI** : nouvelle sortie CW « TCI (CWX de la radio) », avec la commande TCI `cw_macros` (Flex, ExpertSDR).
- **WSPR et FST4W** : balise avec puissance, « Tx Pct » et envoi facultatif des spots à WSPRnet, éteint par défaut. Tout se trouve dans Réglages › Modes › WSPR · FST4W ; les options de décodage de WSJT-X sont dans Réglages › Modes › FT8 · FT4 › Décodage (et dans les pages JT65 · JT9 · FST4 et VHF · EME).
- **Commandes comme JTDX** : AutoSeq, 1 QSO, Risp B4, Bypassa, Salta Tx1, Periodo Tx, AutoTX, Abilita Tx, Tx/Rx Split, fréquences Tx/Rx avec copie, Canc DX ; le double-clic sur un message définit le DX, choisit le message de départ et allume Abilita Tx, si bien qu'Aurora l'appelle dans la bonne période (option « Double-clic : répondre à la station » dans Réglages › Modes › FT8 · FT4 › Messages et filtres ; éteinte, le double-clic ne fait que sélectionner). AutoTX : en l'allumant on allume aussi Abilita Tx, et à la fin d'un QSO le CQ ne repart tout seul que s'il est allumé.
- **Émission** : CQ, message libre, fréquence Tx, niveau Pwr vertical, STOP TX toujours actif (discret au repos, plein en émission) ; la touche Échap fait de même (elle éteint les Automatismes et Abilita Tx ; AutoTX et AutoSeq restent comme ils sont). Il n'a pas d'option : il est toujours activé (restent STOP TX, les plafonds et les automatismes éteints par défaut).
- **Automatismes** : réponses aux CQ avec du nouveau ; ils démarrent éteints et en essai à vide, avec plafonds, dead-man et STOP.
- **Réglages par thème** : un arbre à cinq familles (Station, Modes, « Journal, cluster et services », Aspect et alertes, Accès et assistance) plus la page À propos, avec des pages comme Radio (CAT et PTT), Cascade, Séquence, Journal et services et Programmes connectés ; recherche dans tous les réglages, erreurs affichées près du champ.
- **Huit langues** (italien, anglais, allemand, français, espagnol, portugais, néerlandais, russe) et une infobulle sur chaque commande.
- **Aide et statistiques** : courte aide intégrée en sept langues ; page Statistiques avec diplômes, QSO par bande et pays manquants ; tes propres messages émis apparaissent comme lignes `Tx`.
- **DX Cluster, horloge, journal** : fenêtre DX Cluster (serveurs telnet publics ou personnels ; s’ils sont tous en panne, spots du web via DX Summit ou HamQTH ; double-clic = la radio se place sur la fréquence du spot ; Split DX : avec « UP 5 », « 5UP » ou « QSX » dans le commentaire, le double-clic met la radio en split sur le VFO B ; colonne Mode aussi pour CW et SSB, d'après le band plan IARU Région 1 quand le commentaire ne le dit pas), client NTP avec indicateur d'horloge, fenêtre Log de Log4OM2 en lecture seule.
- **Outils de la station** : niveau de l'audio en entrée avec curseur et AUTO sur le volume d'enregistrement de Windows, historique des messages reçus (30 jours, avec recherche), spots du cluster sur la cascade, diagnostic automatique (horloge, audio, indicatif), page Propagation avec PSK Reporter et hamqsl.com (**activés d’usine, désactivables**) et carte des QSO et des stations reçues.
- **Carte DX** (façon GridTracker) : 15 fonds, carte de nuit automatique, ligne grise avec crépuscules, Soleil et Lune, stations en l’air qui s’effacent, lignes en arc animées, carrés travaillés et confirmés par bande et mode, clic avec carré, distance, pays et zones CQ/UIT ; détachable.
- **Radio** : affichage de la radio en haut avec l'affichage étendu (second VFO, instruments, PRE/ATT, AGC, NB/NR/notch, gains, RIT/XIT), chaque élément activable dans Réglages › Station › Radio (CAT et PTT) ; la cascade suit la largeur du filtre de la radio lue par CAT ; un rigctld resté orphelin se ferme tout seul ; sous Windows, « Restaurer Hamlib » retélécharge rigctld si l'antivirus le supprime.
- **DXpéditions** : calendrier NG3K (Services en ligne, éteint par défaut) à côté des CQ : en ondes, entendues maintenant, à venir et historique ; à côté du pays la voie QSL (LoTW, OQRS, manager).
- **Réglages** : arbre de familles et de pages avec recherche, «?» avec l'explication de chaque élément, page À propos (version, auteur, licence, liens). Ils s'ouvrent seulement sur le PC où tourne Aurora (fenêtre du programme ou localhost), pas depuis un téléphone ou un autre appareil connecté à l'adresse IP.
- **Téléphone** : PWA sur le même réseau, avec la page Station en onglets et des boutons adaptés au doigt (écrans jusqu'à 640 px) ; association par code (durée choisie par toi) ou accès sans code pour les essais.
- **Logs et intégrations** : envoi direct vers Wavelog/Cloudlog, ClubLog, QRZ.com et LoTW (TQSL) ; intégrations UDP avec multicast et options par programme, XML N1MM ; page d’export ADIF avec « Enregistrer sous ».
- **Depuis WSJT-X 3** : décodage a7/a8 et FT8 multithread, Wait and Reply/Call, changement de bande automatique, full duplex, vérification du Fox (OTP), blocage de l’émission par UDP, arrêt si ROS élevé, messages non codables bloqués, filtres de WSJT-X 3, Hamlib 4.7.2.
- **OmniRig et Cat4OM** : OmniRig se commande directement via COM comme WSJT-X (pas de PowerShell, pas de « accès refusé », PTT plus rapide) ; Cat4OM natif, Aurora et Log4OM pilotent la même radio en même temps (groupe et port trouvés tout seuls depuis le port de gestion 17300, comme Decodium) (Réglages › Station › Radio (CAT et PTT)) ; split Rig/Fake It aussi avec OmniRig et TCI ; délai Tx réglable (0-0,5 s) ; si le port COM est occupé, Aurora indique quel programme l'utilise.
- **Décodeurs alignés sur WSJT-X 3.3** : FT8 (priorité à la fréquence Rx, OSD 4 pour les réponses du QSO, a priori pour /P et les indicatifs composés), FT4 (recherche des candidats de WSJT-X), Q65 (moyenne avec la liste du QSO, correction de la dérive) JT65/JT9 (seuils de WSJT-X, fenêtre Rx), MSK144, FST4/FST4W et WSPR.
- **JTTY** (depuis WSJT-X 3.3.0) : dialogue de clavier à clavier en 4-GFSK à 31,25 bauds avec des trames de 1,888 s, parmi les modes numériques, avec boutons Run / S&P / Chat et macros F1-F8. Les indicatifs des CQ et des « CALL: » apparaissent comme étiquettes sur la cascade ; un clic règle DX Call et, au choix, la fréquence Tx. À tester en émission avec WSJT-X 3.3.0 ; le récepteur est simplifié.
- **Alignement sur WSJT-X 3.3.0 bêta 11** : WSPR (OSD plus fiable et cinquième essai dans la récupération des signaux faibles), TCI (gestion du split plus robuste) et Q65 EME avec Cabrillo à partir du log ADIF.
- **« Bandes ouvertes »** : PSK Reporter en temps réel sur une connexion chiffrée (TLS, activée par défaut, désactivable dans Réglages › Services en ligne), colonne d'azimut sur chaque ligne, reconnexion automatique si le serveur se tait, et crédit à PSK Reporter avec le lien vers pskreporter.info.
- **Installateur en sept langues** (italien, anglais, allemand, français, espagnol, portugais, néerlandais) ; l'interface est en huit langues : le néerlandais et le russe sont des premières versions, en cours de relecture.
- **Afficheur et cluster** : afficheurs radio style Yaesu FT-2000 et Icom IC-7610 ; DXpéditions NG3K mises en évidence dans le DX Cluster dans la couleur choisie ; aperçu en direct de la cascade dans les réglages ; diagnostic des plantages toujours actif.
- **Contest (bêta)** : page dédiée avec 23 contests FT8/FT4 et VHF (règlements et dates de chaque année) plus un «Personalizzato» que tu règles toi-même, séquence contest comme WSJT-X, doublons, points, multiplicateurs et score prévu en direct, catégorie et opérateurs, log avec Cabrillo, EDI et ADIF.
- **Contests en modes texte (RTTY, PSK, CW)** : 90 contests encore organisés, chacun un fichier `.contest` lisible avec les règles de son règlement (`[Score]`, plus un `[Script]` isolé pour les cas spéciaux) et ses macros ; score, doublons, multiplicateurs manquants et valeur d’un indicatif pendant la saisie ; import et export d’un contest (.zip) pour le partager. Les commandes `<PREVNRS>` et `<QSOBEFORETIME>` viennent du log du contest ; Aurora ne lance jamais de programmes externes (`<EXEC:...>` est retiré). Sauvegarde automatique quotidienne des réglages, du log, des macros et des contests dans `copie-automatiche` (les 28 dernières).
- **UltraFOX** : implémentation propre en Rust avec le code polaire AQP-127 (implémentation de Tiziano Cassone IU3WJQ ; tables et algorithme de Nico Palermo IV3NWV, utilisés avec son autorisation), compatible avec le SuperFox de WSJT-X (émission et réception). Expérimental.

Ce qui manque : `docs/mancante.md`. Résultats des essais avec JTDX : `docs/fase0-rapporto.md` (documentation en italien).

## Installation (Windows)

La façon la plus simple : l'installateur `Aurora_X.Y.Z_x64-setup.exe` (programme avec icône dans la zone de notification, démarrage avec Windows et mises à jour signées). Comment installer, où se trouvent les données et comment faire une version : `docs/installer-windows.md` (documentation en italien).

**Configuration requise** (indicative, en cours de vérification) : Windows 10 ou 11, 64 bits. Minimum pour FT8 et la CW à un canal : processeur 2 cœurs et 4 Go de mémoire. Conseillé pour BIGScan (décodage de toute la bande) et la CW avec le filtre large de 1000 Hz sur une bande encombrée : 4 cœurs et 8 Go. Mesuré sur un processeur de bureau récent, les récepteurs CW utilisent environ 2 % d'un cœur et BIGScan avec 30 stations CW environ 14 % (`docs/prestazioni-cw.md`) ; sur les PC lents ou qui chauffent, l'Économie d'énergie réduit BIGScan toute seule (Guide, « PC lent ou qui chauffe »).

## Démarrage rapide (Windows)

```
.\scripts\avvia-sviluppo.ps1 -Motore
```

Lance le core (port 8787) et l'interface (port 5173) dans un seul onglet de Windows Terminal ; avec `-Motore`, il utilise le moteur d'Aurora sur la carte son (`-Audio "USB Audio"` pour la choisir). Ouvre la page **depuis l'adresse IP du PC** (par exemple `http://192.168.1.225:8787`), pas depuis `localhost` : c'est la même adresse que celle utilisée par le téléphone.

Pour avoir aussi la cascade, définis `AURORA_AUDIO_DEVICE` (une partie du nom de l'entrée audio, par exemple `USB Audio`) : sans cela, la cascade reste vide.

Pour servir l'interface compilée depuis le core (sans le serveur de développement) : `cd app && npm run build`, puis lance Aurora avec `AURORA_UI_DIR=app\dist` et `AURORA_BIND=0.0.0.0:8787`.

### Connecter un téléphone

```
.\scripts\associa-telefono.ps1 -Porta 8787
```

Affiche un code à 8 chiffres et un QR ; le code est valable pendant la durée que tu fixes dans Réglages › Accès et assistance › Smartphone (10 minutes par défaut), est à usage unique et se bloque après cinq tentatives erronées. Pas de mot de passe : l'accès se fait par appareil associé et se révoque depuis la liste.

Pendant les essais, on peut activer l'**accès sans code** (Réglages › Accès et assistance › Smartphone, ou `AURORA_OPEN_ACCESS=1`) : il ne vaut que pour ceux qui sont sur le réseau domestique, jamais pour internet ni les proxys, et se désactive à tout moment depuis le PC.

### CAT : la radio pour tous les modèles

Dans Réglages › Station › Radio (CAT et PTT), on choisit comment commander la radio (fréquence, mode, PTT, split) : **Hamlib** via `rigctld` (plus de 300 modèles, le choix par défaut) OmniRig (directement via COM) ou le Cat4OM natif ; aussi TCI, FT-991 Link et Ham Radio Deluxe (HRD Rig Control). Profils nommés, détection de la radio et état en temps réel. Guide de l'utilisateur et essais avec une vraie radio dans `docs/cat-radio.md` (documentation en italien).

## Configuration

Variables d'environnement (liste complète dans `.env.example`) : `AURORA_BIND`, `AURORA_DATA_DIR`, `AURORA_UI_DIR`, `AURORA_ENGINE` (`native` / `sim`), `AURORA_UDP_LISTEN`, `AURORA_UDP_FORWARD`, `AURORA_AUDIO_DEVICE`, `AURORA_HISTORY_DAYS`, `AURORA_CTY_PATH`, `AURORA_WORKED_ADIF`, `AURORA_RIG` (`none`, `omnirig`, `hamlib`), `AURORA_RIGCTLD`, `AURORA_EXPORT_UDP`, `AURORA_EXPORT_FILE`, `AURORA_TX_POWER`, `AURORA_PAIR_TTL_SECS`, `AURORA_OPEN_ACCESS`, `AURORA_TRUST_LOCAL`, `AURORA_AUTO_*`.
Les préférences d'affichage (couleurs, filtres, langue, bandes, macros) sont conservées dans le navigateur ; fréquences, programmation, règles d'automatisation, durée du code et radio (`radio.json` : modèle, port, profils) sont dans `data/`.

## Structure

```
core/crates/   aurora-core  udp-bridge  udp-hub  engine-jtdx  engine-sim
               dxcc (cty.dat)  audio-spectrum  logbook  qso-engine  qso-export
               rig-control  auth  remote-api  aurora
app/src/       pages  components  settings  lib  i18n  render  state  api
scripts/       avvia-sviluppo.ps1  associa-telefono.ps1
docs/          spécification, plans, rapports, API, mancante.md (en italien)
```

## Documentation (en italien)

- Spécification : `docs/2026-10-24-aurora-design.md` · API : `docs/api.md` · Flux UDP : `docs/udp-flussi.md`
- Plans : `docs/2026-10-24-aurora-piano*.md` · Rapports : `docs/fase0-rapporto.md`, `docs/piano2-rapporto.md`, `docs/piano3-rapporto.md`, `docs/piano4-rapporto.md`
- Ce qui manque : `docs/mancante.md` · Mémoire du projet : `memory.md` · Historique : `CHANGELOG.md`

<a id="sviluppo"></a>

## Développement

```
cd core && cargo test --workspace      # 1686 tests du core
cd app && npm install && npm test      # 839 tests de l'interface
cd app && npm run build                # build de production (tsc + vite)
cd core && cargo clippy --workspace --all-targets
```

Sur le PC où Aurora est lancée, les tests du core se lancent avec `--target-dir target/testrun` (sinon Windows verrouille `aurora.exe`).

## Soutenir Aurora

Aurora est gratuit et le restera. S’il vous est utile et que vous souhaitez aider son développement, vous pouvez faire un don avec PayPal :

[![Faire un don avec PayPal](https://img.shields.io/badge/Faire_un_don_avec-PayPal-00457C?style=for-the-badge&logo=paypal&logoColor=white)](https://www.paypal.com/donate/?hosted_button_id=MY55Q6GDQEH8L)

Un grand merci à celles et ceux qui ont déjà donné : votre soutien compte. Les soutiens qui le souhaitent sont remerciés dans [SOSTENITORI.md](SOSTENITORI.md).

## Licence

Aurora est un logiciel libre, publié sous la **GNU General Public License version 3** (`GPL-3.0-only` : le moteur propre contient des algorithmes de JTDX et WSJT-X, publiés sous GPL 3) : texte complet dans [`LICENSE`](LICENSE). Copyright (C) 2026 Tiziano Cassone (IU3WJQ). Les bibliothèques tierces et leurs avis sont dans [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md) et [`docs/licenze-terze-parti.md`](docs/licenze-terze-parti.md) (documentation en italien).

Si tu utilises le code ou les tables d'Aurora dans un de tes projets, je te demande par courtoisie de me le faire savoir en ouvrant un signalement sur GitHub et de citer l'auteur, Tiziano Cassone IU3WJQ.

Quiconque redistribue Aurora, même modifiée, doit le faire sous la même licence et mettre les sources à disposition. Les bibliothèques tierces incluses dans l'interface (`leaflet` pour la carte, licence BSD-2-Clause, `world-atlas` et `topojson-client`, licence ISC ; les tuiles de fond de la carte sont d'Esri et de National Geographic, avec leur attribution sur la carte, et les autres dépendances listées dans `app/package.json` et `core/Cargo.toml`) conservent leurs propres licences.

Cartes de la Terre : NASA Earth Observatory (Blue Marble Next Generation, Black Marble), images de la NASA d’usage libre avec mention de la source ; carte politique dessinée par Aurora à partir des données de Natural Earth (domaine public). Voir [`docs/mappe.md`](docs/mappe.md) (en italien).

**Marques.** Aurora est un projet de logiciel libre indépendant de Tiziano Cassone IU3WJQ. Il n’est ni affilié à FlexRadio Systems, ni approuvé par elle, ni lié à elle. FlexRadio™, SmartSDR™ et AURORA™ (le nom de la série d’émetteurs-récepteurs de FlexRadio) sont des marques de leurs propriétaires et ne sont cités que pour désigner leurs produits.
