/** Campo del modificatore del CQ (FT8/FT4) accanto al Tx6 e le sue tre scelte rapide. [it, en, de, fr, es, pt] */
export const cqModStrings = {
  'cqmod.label': ['Modificatore del CQ', 'CQ modifier', 'CQ-Zusatz', 'Modificateur du CQ', 'Modificador del CQ', 'Modificador do CQ'],
  'cqmod.tip': [
    'Parola dopo «CQ» (es. POTA, DX, SOTA, 000): da 1 a 4 lettere A-Z oppure 3 cifre, senza spazi. Invio la mette nel Tx6, vuoto torna il CQ normale. Non trasmette da solo.',
    'Word after «CQ» (e.g. POTA, DX, SOTA, 000): 1 to 4 letters A-Z or 3 digits, no spaces. Enter puts it in Tx6, empty restores the normal CQ. It does not transmit by itself.',
    'Wort nach «CQ» (z. B. POTA, DX, SOTA, 000): 1 bis 4 Buchstaben A-Z oder 3 Ziffern, ohne Leerzeichen. Eingabe setzt es in Tx6, leer stellt den normalen CQ wieder her. Sendet nicht von selbst.',
    'Mot après «CQ» (ex. POTA, DX, SOTA, 000) : 1 à 4 lettres A-Z ou 3 chiffres, sans espaces. Entrée le place dans Tx6, vide rétablit le CQ normal. N’émet pas tout seul.',
    'Palabra tras «CQ» (p. ej. POTA, DX, SOTA, 000): de 1 a 4 letras A-Z o 3 cifras, sin espacios. Intro la pone en Tx6, vacío vuelve al CQ normal. No transmite por sí solo.',
    'Palavra depois de «CQ» (ex. POTA, DX, SOTA, 000): de 1 a 4 letras A-Z ou 3 algarismos, sem espaços. Enter coloca-a no Tx6, vazio volta ao CQ normal. Não transmite sozinho.',
  ],
  'cqmod.chip': [
    'Usa «{v}» · clic destro: salva qui il valore del campo',
    'Use «{v}» · right-click: save the field value here',
    '«{v}» verwenden · Rechtsklick: Feldwert hier speichern',
    'Utiliser «{v}» · clic droit : enregistrer ici la valeur du champ',
    'Usar «{v}» · clic derecho: guardar aquí el valor del campo',
    'Usar «{v}» · clique direito: guardar aqui o valor do campo',
  ],
  'cqmod.chipEmpty': [
    'Scelta vuota · clic destro: salva qui il valore del campo',
    'Empty preset · right-click: save the field value here',
    'Leere Auswahl · Rechtsklick: Feldwert hier speichern',
    'Choix vide · clic droit : enregistrer ici la valeur du champ',
    'Opción vacía · clic derecho: guardar aquí el valor del campo',
    'Opção vazia · clique direito: guardar aqui o valor do campo',
  ],
  'cqmod.invalid': [
    'Modificatore del CQ non ammesso: da 1 a 4 lettere A-Z oppure 3 cifre (es. POTA, DX, 000). Niente è stato cambiato.',
    'CQ modifier not allowed: 1 to 4 letters A-Z or 3 digits (e.g. POTA, DX, 000). Nothing was changed.',
    'CQ-Zusatz nicht zulässig: 1 bis 4 Buchstaben A-Z oder 3 Ziffern (z. B. POTA, DX, 000). Nichts wurde geändert.',
    'Modificateur du CQ non admis : 1 à 4 lettres A-Z ou 3 chiffres (ex. POTA, DX, 000). Rien n’a été modifié.',
    'Modificador del CQ no admitido: de 1 a 4 letras A-Z o 3 cifras (p. ej. POTA, DX, 000). No se ha cambiado nada.',
    'Modificador do CQ não admitido: de 1 a 4 letras A-Z ou 3 algarismos (ex. POTA, DX, 000). Nada foi alterado.',
  ],
  'cqmod.nonstandard': [
    'Con un nominativo composto ({call}) il CQ standard non può portare il modificatore: niente è stato cambiato.',
    'With a compound callsign ({call}) the standard CQ cannot carry a modifier: nothing was changed.',
    'Mit einem zusammengesetzten Rufzeichen ({call}) kann der Standard-CQ keinen Zusatz tragen: nichts wurde geändert.',
    'Avec un indicatif composé ({call}) le CQ standard ne peut pas porter de modificateur : rien n’a été modifié.',
    'Con un indicativo compuesto ({call}) el CQ estándar no puede llevar modificador: no se ha cambiado nada.',
    'Com um indicativo composto ({call}) o CQ padrão não pode levar modificador: nada foi alterado.',
  ],
} as const;
