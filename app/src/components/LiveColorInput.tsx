import { useEffect, useRef, useState, type ReactNode } from 'react';
import { applyColorLive, type ColorKey, type MapColorKey } from '../lib/colors';

interface Props {
  /** Il colore che si sta scegliendo: serve a cambiare subito le sue variabili CSS mentre si trascina. */
  colorKey: ColorKey | MapColorKey;
  label: string;
  value: string;
  /** Chiamata una volta sola, quando si lascia il selettore (evento `change` del browser): qui si salva e si avvisa il resto dell'interfaccia. */
  onCommit(hex: string): void;
  /** Il campione accanto al selettore (anteprima): riceve il colore del momento, cosi' segue il trascinamento. */
  children?(live: string): ReactNode;
}

/**
 * Il selettore di colore della tavolozza. Prima ogni minimo spostamento nel selettore salvava i colori, rifaceva la pagina intera delle
 * impostazioni e avvisava tutta l'interfaccia: un lag enorme. Ora mentre si trascina si cambia solo questo selettore, il suo campione e le due
 * variabili CSS del colore (al massimo una volta per disegno dello schermo); il salvataggio e l'avviso agli altri sono uno solo, alla fine.
 */
export function LiveColorInput({ colorKey, label, value, onCommit, children }: Props) {
  const [live, setLive] = useState(value);
  const input = useRef<HTMLInputElement>(null);
  const frame = useRef(0);
  const pending = useRef<string | null>(null);
  const commitRef = useRef(onCommit);
  commitRef.current = onCommit;
  // un colore cambiato da fuori (ripristino dei colori di Aurora, altra finestra) si rivede qui
  useEffect(() => setLive(value), [value]);
  useEffect(() => {
    const el = input.current;
    if (!el) return;
    const flush = () => {
      frame.current = 0;
      if (pending.current !== null) {
        applyColorLive(el.ownerDocument.documentElement, colorKey, pending.current);
        pending.current = null;
      }
    };
    const done = () => {
      if (frame.current) cancelAnimationFrame(frame.current);
      flush();
      commitRef.current(el.value);
    };
    el.addEventListener('change', done);
    return () => {
      el.removeEventListener('change', done);
      if (frame.current) cancelAnimationFrame(frame.current);
    };
  }, [colorKey]);
  const onInput = (hex: string) => {
    setLive(hex);
    pending.current = hex;
    if (!frame.current) {
      frame.current = requestAnimationFrame(() => {
        frame.current = 0;
        if (pending.current !== null && input.current) {
          applyColorLive(input.current.ownerDocument.documentElement, colorKey, pending.current);
          pending.current = null;
        }
      });
    }
  };
  return (
    <>
      {children?.(live)}
      <input ref={input} type="color" aria-label={label} value={live} onChange={(e) => onInput(e.target.value)} />
    </>
  );
}
