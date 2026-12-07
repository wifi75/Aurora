import type { Entry } from '../core';

/** Locandina delle donazioni all'avvio (testo approvato dall'autore). [it, en, de, fr, es, pt] */
export const donationStrings = {
  'don.title': ['Aurora ha bisogno di te', 'Aurora needs you', 'Aurora braucht dich', 'Aurora a besoin de toi', 'Aurora te necesita', 'A Aurora precisa de ti'],
  'don.lead': [
    'Aurora è gratuita e resterà gratuita, ma da mesi la sostengo da solo, con tempo, energia e denaro miei. Ho bisogno di fondi per coprire:',
    'Aurora is free and will stay free, but for months I have been supporting it alone, with my own time, energy and money. I need funds to cover:',
    'Aurora ist kostenlos und bleibt kostenlos, aber seit Monaten trage ich sie allein, mit eigener Zeit, Energie und eigenem Geld. Ich brauche Mittel für:',
    "Aurora est gratuite et le restera, mais depuis des mois je la porte seul, avec mon temps, mon énergie et mon argent. J'ai besoin de fonds pour couvrir :",
    'Aurora es gratuita y seguirá siéndolo, pero desde hace meses la sostengo yo solo, con mi tiempo, mi energía y mi dinero. Necesito fondos para cubrir:',
    'A Aurora é gratuita e continuará gratuita, mas há meses eu a sustento sozinho, com meu tempo, minha energia e meu dinheiro. Preciso de fundos para cobrir:',
  ],
  'don.item1': ['i costi del servizio online;', 'the costs of the online service;', 'die Kosten des Online-Dienstes;', 'les coûts du service en ligne ;', 'los costes del servicio en línea;', 'os custos do serviço online;'],
  'don.item2': ['radio e materiale per le prove;', 'radios and equipment for testing;', 'Funkgeräte und Material für Tests;', 'la radio et le matériel pour les essais ;', 'radio y material para las pruebas;', 'rádio e material para os testes;'],
  'don.item3': [
    'il tempo per svilupparla e darti assistenza.',
    'the time to develop it and give you support.',
    'die Zeit, sie zu entwickeln und dich zu unterstützen.',
    "le temps pour la développer et t'apporter de l'assistance.",
    'el tiempo para desarrollarla y darte asistencia.',
    'o tempo para desenvolvê-la e dar-te assistência.',
  ],
  'don.star': [
    'Se non puoi, mi aiuti con una stella su GitHub o parlandone ai tuoi amici radioamatori. Grazie di cuore.',
    "If you can't, you can help me with a star on GitHub or by telling your ham radio friends about it. Thank you from the heart.",
    'Wenn du nicht kannst, hilfst du mir mit einem Stern auf GitHub oder indem du deinen Funkamateur-Freunden davon erzählst. Von Herzen danke.',
    'Si tu ne peux pas, aide-moi avec une étoile sur GitHub ou en en parlant à tes amis radioamateurs. Merci de tout cœur.',
    'Si no puedes donar, me ayudas con una estrella en GitHub o hablando de ella a tus amigos radioaficionados. Gracias de corazón.',
    'Se não puderes, ajuda-me com uma estrela no GitHub ou falando dela aos teus amigos radioamadores. Obrigado de coração.',
  ],
  'don.sign': ['73, Tiziano IU3WJQ', '73, Tiziano IU3WJQ', '73, Tiziano IU3WJQ', '73, Tiziano IU3WJQ', '73, Tiziano IU3WJQ', '73, Tiziano IU3WJQ'],
  'don.paypal': ['Dona con PayPal', 'Donate with PayPal', 'Mit PayPal spenden', 'Faire un don avec PayPal', 'Donar con PayPal', 'Doar com PayPal'],
  'don.later': ['Magari più tardi', 'Maybe later', 'Vielleicht später', 'Peut-être plus tard', 'Quizás más tarde', 'Talvez mais tarde'],
  'don.done': ['Ho già donato', 'I have already donated', 'Ich habe schon gespendet', "J'ai déjà fait un don", 'Ya he donado', 'Já doei'],
  'don.close': ['Chiudi', 'Close', 'Schließen', 'Fermer', 'Cerrar', 'Fechar'],
  'don.ask': ["Mostra la richiesta di donazioni all'avvio", 'Show the donation request at start-up', 'Spendenbitte beim Start zeigen', 'Afficher la demande de don au démarrage', 'Mostrar la petición de donación al iniciar', 'Mostrar o pedido de donativo ao arrancar'],
  'tip.don.ask': ['Accesa di fabbrica. Spenta, la locandina delle donazioni non compare più su questo dispositivo; riaccesa, segue le regole di prima (al massimo 4 volte, dopo «Magari più tardi» 3 mesi di pausa, mai dopo «Ho già donato»).', 'On by default. When off, the donation poster never appears on this device; turned back on, it follows the same rules (at most 4 times, a 3-month pause after “Maybe later”, never after “I have already donated”).', 'Ab Werk an. Aus: Das Spendenplakat erscheint auf diesem Gerät nie mehr; wieder an, gelten die alten Regeln (höchstens 4 Mal, nach „Vielleicht später“ 3 Monate Pause, nie nach „Ich habe schon gespendet“).', "Activée d'usine. Désactivée, l'affiche des dons n'apparaît plus sur cet appareil ; réactivée, elle suit les mêmes règles (4 fois au plus, 3 mois de pause après « Peut-être plus tard », jamais après « J'ai déjà fait un don »).", 'Activada de fábrica. Desactivada, el cartel de donaciones ya no aparece en este dispositivo; si la vuelves a activar, sigue las reglas de antes (como máximo 4 veces, 3 meses de pausa tras «Quizás más tarde», nunca tras «Ya he donado»).', 'Ligada de fábrica. Desligada, o cartaz dos donativos não aparece mais neste dispositivo; voltando a ligá-la, segue as regras de antes (no máximo 4 vezes, 3 meses de pausa depois de «Talvez mais tarde», nunca depois de «Já doei»).'],
} satisfies Record<string, Entry>;
