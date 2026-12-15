/**
 * L'ordine di una macro: cosa fare della trasmissione, della ricezione e della finestra di trasmissione secondo DOVE stanno i comandi
 * nello script. `<RX>` e `<RXC>` sono segni dentro il testo: il testo prima parte, a quel punto si torna in ricezione, il testo dopo
 * resta nella finestra senza partire. `<CLEARTXWINDOW>` pulisce quello che c'e' fino a quel punto (la casella e lo storico), il testo
 * dopo resta. Gli altri comandi (modo, rotore, log...) si eseguono subito nell'ordine in cui compaiono.
 */
import { tidyText, type MacroAction, type MacroStep } from './macroLang';

export interface MacroPlan {
  /** I comandi da eseguire subito, nell'ordine dello script (tutto tranne TX/RX e la pulizia della finestra di trasmissione). */
  actions: MacroAction[];
  /** Prima del testo si svuota la finestra di trasmissione (casella e storico): c'era un `<CLEARTXWINDOW>` prima del testo. */
  clearBox: boolean;
  /** Il testo che parte (o che va nella casella se non si trasmette): quello prima del primo `<RX>`/`<RXC>`. */
  text: string;
  /** Il testo dopo `<RX>`/`<RXC>`: resta nella finestra di trasmissione, non parte. */
  after: string;
  /** `start` apre la trasmissione, `stop` la chiude a fine testo (`<TXTOGGLE>` mentre si trasmette). */
  tx: 'none' | 'start' | 'stop';
  /** `<TXE>`: prima di trasmettere si aspetta che cada il segnale sulla frequenza di ricezione. */
  waitCarrier: boolean;
  /** Finito il testo si torna in ricezione (`<RX>`, `<RXC>`, `<RXE>`). */
  rxAfter: boolean;
  /** Tornati in ricezione si pulisce la finestra di trasmissione (`<RXC>`, o `<CLEARTXWINDOW>` dopo un `<RX>`). */
  clearAfter: boolean;
  /** Tornati in ricezione si pulisce la finestra di ricezione: `<CLEARWINDOW>` o `<CLEARRXWINDOW>` scritti dopo un `<RX>`. Eseguiti
   * subito, la finestra si puliva prima della trasmissione e subito dopo ci ricomparivano le righe trasmesse. */
  clearRxAfter: boolean;
  /** `<ESCAPE>`: la macro si e' fermata li'. Il resto non si esegue, nessuna trasmissione parte o riparte; il testo prima resta
   * nella casella. */
  escaped: boolean;
}

/**
 * Il piano di una macro. `sending`: la trasmissione e' gia' in corso (allora il testo si accoda a quello che sta partendo).
 * Se la macro non trasmette e non si sta trasmettendo, `<RX>` non ha niente da chiudere: il testo resta tutto nella casella e un
 * `<CLEARTXWINDOW>` (o `<RXC>`) pulisce quello che c'era prima.
 */
export function planMacro(steps: readonly MacroStep[], sending: boolean): MacroPlan {
  const transmits = sending || steps.some((s) => 'action' in s && (s.action.type === 'tx' || s.action.type === 'txe' || s.action.type === 'txToggle'));
  const actions: MacroAction[] = [];
  let pre = '';
  let post = '';
  let afterRx = false;
  let clearBox = false;
  let clearAfter = false;
  let clearRxAfter = false;
  let rxAfter = false;
  let waitCarrier = false;
  let tx: MacroPlan['tx'] = 'none';
  const clearHere = () => {
    if (afterRx) {
      post = '';
      clearAfter = true;
    } else {
      pre = '';
      clearBox = true;
    }
  };
  for (const step of steps) {
    // <ESCAPE> ferma la trasmissione e interrompe la macro nel punto in cui compare: quello che segue non si esegue e il <TX> non parte
    if ('action' in step && step.action.type === 'cmd' && step.action.tag === 'ESCAPE') {
      actions.push(step.action);
      return { actions, clearBox, text: clean(pre), after: '', tx: 'none', waitCarrier: false, rxAfter: false, clearAfter: false, clearRxAfter: false, escaped: true };
    }
    if ('text' in step) {
      if (afterRx) post += step.text;
      else pre += step.text;
      continue;
    }
    const a = step.action;
    switch (a.type) {
      case 'tx': tx = 'start'; break;
      case 'txe': tx = 'start'; waitCarrier = true; break;
      case 'txToggle': tx = sending ? 'stop' : 'start'; break;
      case 'rx':
        // la macro va in sequenza, come sta scritta: un `<RX>`/`<RXC>` prima del `<TX>` non ha niente da chiudere (non si sta trasmettendo),
        // quindi pulisce soltanto e il testo dopo il `<TX>` parte; prima il testo che seguiva restava fermo nella finestra
        if (!transmits || (!sending && tx === 'none')) {
          // niente da chiudere: <RXC> pulisce comunque la finestra
          if (a.clear) clearHere();
          break;
        }
        rxAfter = true;
        if (a.clear) clearAfter = true;
        afterRx = true;
        break;
      case 'rxe': if (transmits && (sending || tx !== 'none')) rxAfter = true; break;
      case 'clearTx': clearHere(); break;
      // la macro va in sequenza: dopo un <RX> la finestra di ricezione si pulisce quando si e' tornati in ricezione
      case 'clearWindow':
        if (afterRx) clearRxAfter = true;
        else actions.push({ type: 'clearRx' });
        clearHere();
        break;
      case 'clearRx':
        if (afterRx) clearRxAfter = true;
        else actions.push(a);
        break;
      default: actions.push(a);
    }
  }
  return { actions, clearBox, text: clean(pre), after: clean(post), tx, waitCarrier, rxAfter, clearAfter, clearRxAfter, escaped: false };
}

const clean = (s: string) => tidyText(s).replace(/^[\r\n\t ]+|[\r\n\t ]+$/g, '');

/**
 * `<ASAUTOCQ>` seguito da un testo (`<AUTOCQ>` no: esegue la macro AutoCqText e il resto continua): quel testo (con i suoi comandi, che si riempiono a ogni giro) diventa la chiamata
 * dell'Auto CQ, che si accende. Restituisce lo script da eseguire subito (quello prima del comando) e la chiamata; `cq` e' `null` se
 * dopo il comando non c'e' niente (allora vale il comando da solo: `<AUTOCQ>` accende o spegne).
 */
/** La macro comanda l'Auto CQ (`<AUTOCQ>`, `<ACQ>`, `<ASAUTOCQ>`, `<AUTOCQRESUME>`): il suo tasto si vede acceso e lo spegne. */
export const isAutoCqMacro = (text: string) => /<\s*(AUTOCQ|ACQ|ASAUTOCQ|AUTOCQRESUME)\s*>/i.test(text);

/**
 * Tasto premuto (o macro lanciata a mano) con l'Auto CQ acceso (#205): se la macro comanda l'Auto CQ lo si spegne e la trasmissione
 * si ferma, senza eseguire il resto (prima lo riaccendeva e mandava di nuovo la chiamata, e non si poteva piu' spegnere). In pausa o
 * spento la macro si esegue come sempre (accende o riprende). Il giro automatico non passa di qui.
 */
export function autoCqKeyPress(text: string, state: 'off' | 'on' | 'paused'): 'stop' | 'run' {
  return state === 'on' && isAutoCqMacro(text) ? 'stop' : 'run';
}

export function splitAutoCq(script: string): { before: string; cq: string | null } {
  const m = /<ASAUTOCQ>/.exec(script);
  if (!m) return { before: script, cq: null };
  const rest = script.slice(m.index + m[0].length);
  if (rest.trim() === '') return { before: script, cq: null };
  return { before: script.slice(0, m.index), cq: rest.trim() };
}
