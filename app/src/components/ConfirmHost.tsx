import { useEffect, useLayoutEffect, useRef } from 'react';
import { createRoot } from 'react-dom/client';
import { useT } from '../i18n';

/**
 * Chiede una conferma con una finestra nella grafica di Aurora (al posto di `window.confirm`, che apre la finestra grigia del browser).
 * Risolve `true` con «OK», `false` con «Annulla», Esc o clic fuori. La finestra si crea da sola sopra a tutto (anche sopra le
 * Impostazioni) e si toglie alla risposta: non serve averla montata da nessuna parte.
 * Con `near` (il pulsante che l'ha chiesta) la scheda compare accanto a quel pulsante invece che in alto, cosi' il mouse resta li'.
 */
export function askConfirm(text: string, near?: Element | null): Promise<boolean> {
  return new Promise((resolve) => {
    const host = document.createElement('div');
    document.body.appendChild(host);
    const root = createRoot(host);
    let done = false;
    const answer = (ok: boolean) => {
      // Esc e clic quasi insieme: la seconda risposta non deve smontare di nuovo la finestra
      if (done) return;
      done = true;
      root.unmount();
      host.remove();
      resolve(ok);
    };
    const anchor = near ? near.getBoundingClientRect() : null;
    root.render(<ConfirmDialog text={text} anchor={anchor} onAnswer={answer} />);
  });
}

function ConfirmDialog({ text, anchor, onAnswer }: { text: string; anchor: DOMRect | null; onAnswer(ok: boolean): void }) {
  const t = useT();
  const ok = useRef<HTMLButtonElement | null>(null);
  const card = useRef<HTMLDivElement | null>(null);
  // accanto al pulsante: sopra se c'e' posto, altrimenti sotto; sempre dentro lo schermo (coordinate divise per lo zoom dell'interfaccia)
  useLayoutEffect(() => {
    const el = card.current;
    if (!anchor || !el) return;
    const zoom = Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--ui-zoom')) || 1;
    const box = el.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const gap = 8;
    let top = anchor.top - box.height - gap;
    if (top < gap) top = Math.min(anchor.bottom + gap, vh - box.height - gap);
    const left = Math.min(Math.max(anchor.left + anchor.width / 2 - box.width / 2, gap), Math.max(gap, vw - box.width - gap));
    el.style.left = `${left / zoom}px`;
    el.style.top = `${Math.max(gap, top) / zoom}px`;
  }, [anchor]);
  useEffect(() => {
    ok.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onAnswer(false);
      else if (e.key === 'Enter') {
        e.preventDefault();
        onAnswer(true);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onAnswer]);
  return (
    <div className={`confirm-overlay${anchor ? ' confirm-overlay--near' : ''}`} role="presentation" onMouseDown={(e) => e.target === e.currentTarget && onAnswer(false)}>
      <div ref={card} className="confirm-card" role="alertdialog" aria-modal="true" aria-labelledby="confirm-text">
        <p id="confirm-text" className="confirm-text">
          {text}
        </p>
        <div className="confirm-actions">
          <button type="button" className="confirm-btn" onClick={() => onAnswer(false)}>
            {t('confirm.cancel')}
          </button>
          <button ref={ok} type="button" className="confirm-btn confirm-btn--ok" onClick={() => onAnswer(true)}>
            {t('confirm.ok')}
          </button>
        </div>
      </div>
    </div>
  );
}

/** Rimasta per compatibilita': la conferma ora si crea da sola, qui non serve montare niente. */
export function ConfirmHost() {
  return null;
}
