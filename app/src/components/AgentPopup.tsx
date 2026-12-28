import { useEffect, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { Logo } from './Logo';

/** Un avviso dell'agente nel tray, nello stile «cartolina»: banda con il logo, titolo grande, testo e due pulsanti. */
export interface AgentNotice {
  kind: string;
  title: string;
  text: string;
  primary: string;
  secondary: string;
  update?: boolean;
  /** Tema grafico dei messaggi dell'autore: natale, anno, pasqua, aggiorna, servizio (vuoto = normale). */
  theme?: string;
  /** Il pulsante principale apre questo indirizzo (nel browser). */
  link?: string;
  /** Cartolina di festa (auguri): colori caldi. */
  festive?: boolean;
  /** Messaggi dell'autore (dalla 1.5.3): un'emoji o un'immagine https al posto del logo. */
  icon?: string;
  /** Piu' pulsanti con collegamento (il primo e' il principale): se ci sono, valgono al posto di `primary`/`link`. */
  buttons?: { label: string; link: string }[];
  /** In basso a destra (come nel tray) o al centro dello schermo. */
  position?: 'tray' | 'centro';
  /** Misura in px (gia' entro i limiti). */
  size?: { w: number; h: number };
  /** «Non mostrare piu'»: testo del pulsante e cosa fare. */
  never?: { label: string; onClick: () => void };
}

/** Il nome del sito di un collegamento, da mostrare sotto il testo (solo indirizzi web veri; altrimenti vuoto: niente collegamento). */
export function linkHost(url: string | undefined): string {
  if (!url || !/^https?:\/\//i.test(url) || /\s/.test(url)) return '';
  try {
    return new URL(url).host.replace(/^www\./, '');
  } catch {
    return '';
  }
}

/**
 * Prototipo: mostra la cartolina in basso a destra dentro la finestra di Aurora, come apparira' sopra l'orologio di Windows.
 * Si chiude da sola dopo `seconds` (ferma con il mouse sopra), con un pulsante o con la ×.
 */
export function showAgentPopup(notice: AgentNotice, seconds: number): void {
  const host = document.createElement('div');
  document.body.appendChild(host);
  const root = createRoot(host);
  let done = false;
  const close = () => {
    if (done) return;
    done = true;
    root.unmount();
    host.remove();
  };
  root.render(<AgentPopup notice={notice} seconds={seconds} onClose={close} />);
  chime(notice.update === true);
}

/**
 * Il suono di ogni cartolina: un accordo luminoso che sale (quattro note morbide, con una piccola eco), pieno abbastanza da farsi
 * notare. Per gli aggiornamenti una nota in piu' in cima. Se l'audio e' bloccato la cartolina compare lo stesso, muta.
 */
function chime(update: boolean): void {
  try {
    const Ctx = window.AudioContext;
    if (!Ctx) return;
    const ctx = new Ctx();
    if (ctx.state === 'suspended') void ctx.resume();
    const out = ctx.createGain();
    out.gain.value = 0.9;
    // eco leggera: il suono resta nell'aria un attimo
    const echo = ctx.createDelay();
    echo.delayTime.value = 0.16;
    const feedback = ctx.createGain();
    feedback.gain.value = 0.28;
    echo.connect(feedback).connect(echo);
    echo.connect(out);
    out.connect(ctx.destination);
    const notes = update ? [523.25, 659.25, 783.99, 1046.5, 1318.5] : [523.25, 659.25, 783.99, 1046.5];
    const start = ctx.currentTime + 0.04;
    notes.forEach((f, i) => {
      const at = start + i * 0.085;
      for (const [type, mult, level] of [['triangle', 1, 0.16], ['sine', 2, 0.05]] as const) {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = type;
        osc.frequency.value = f * mult;
        gain.gain.setValueAtTime(0.0001, at);
        gain.gain.exponentialRampToValueAtTime(level, at + 0.015);
        gain.gain.exponentialRampToValueAtTime(0.0001, at + 0.9);
        osc.connect(gain);
        gain.connect(out);
        gain.connect(echo);
        osc.start(at);
        osc.stop(at + 0.95);
      }
    });
    window.setTimeout(() => void ctx.close(), 2500);
  } catch {
    // audio non disponibile: la cartolina resta muta
  }
}

function AgentPopup({ notice, seconds, onClose }: { notice: AgentNotice; seconds: number; onClose(): void }) {
  const [leaving, setLeaving] = useState(false);
  const [left, setLeft] = useState(seconds * 1000);
  const hover = useRef(false);

  useEffect(() => {
    const step = 100;
    const timer = window.setInterval(() => {
      if (hover.current) return;
      setLeft((ms) => Math.max(0, ms - step));
    }, step);
    return () => window.clearInterval(timer);
  }, []);
  useEffect(() => {
    if (left > 0 || leaving) return;
    setLeaving(true);
  }, [left, leaving]);
  useEffect(() => {
    if (!leaving) return;
    const timer = window.setTimeout(onClose, 260);
    return () => window.clearTimeout(timer);
  }, [leaving, onClose]);

  return <AgentCard notice={notice} leaving={leaving} left={left / (seconds * 1000)} onLeave={() => setLeaving(true)} onHover={(h) => (hover.current = h)} />;
}

/** La cartolina disegnata (anche ferma, per l'anteprima fedele nella pagina dei messaggi: `still`). */
export function AgentCard({ notice, leaving = false, left = 1, onLeave, onHover, still = false }: { notice: AgentNotice; leaving?: boolean; left?: number; onLeave: () => void; onHover?: (h: boolean) => void; still?: boolean }) {
  const leave = onLeave;
  // il collegamento si apre come link vero (target _blank): il programma per Windows lo passa al browser di sistema
  const buttons = (notice.buttons ?? []).filter((b) => linkHost(b.link));
  const host = linkHost(buttons[0]?.link ?? notice.link);
  const mainLink = buttons[0]?.link ?? notice.link;
  const icon = notice.icon ?? '';
  const iconIsImage = icon.startsWith('https://');
  const style = notice.size ? { width: `${notice.size.w}px`, minHeight: `${notice.size.h}px` } : undefined;
  return (
    <div
      className={`agent-card${still ? ' agent-card--static' : ''}${notice.position === 'centro' && !still ? ' agent-card--center' : ''}${leaving ? ' agent-card--leaving' : ''}${notice.size ? ' agent-card--sized' : ''}${notice.update ? ' agent-card--update' : ''}${notice.festive ? ' agent-card--festa' : ''}${notice.theme ? ` agent-card--t-${notice.theme}` : ''}`}
      role="status"
      style={style}
      onMouseEnter={() => onHover?.(true)}
      onMouseLeave={() => onHover?.(false)}
    >
      <div className="agent-card-band">
        {notice.theme ? <i className="agent-card-deco" aria-hidden="true" /> : null}
        {icon === '' ? (
          <Logo size={46} animated className="agent-card-logo" />
        ) : iconIsImage ? (
          <img className="agent-card-icon" src={icon} alt="" width={46} height={46} referrerPolicy="no-referrer" />
        ) : (
          <span className="agent-card-icon agent-card-icon--emoji" aria-hidden="true">
            {icon}
          </span>
        )}
        <div className="agent-card-brand">
          <b>AURORA</b>
          <span>{notice.kind}</span>
        </div>
        <button type="button" className="agent-card-x" aria-label="×" onClick={leave}>
          ×
        </button>
      </div>
      <div className="agent-card-body">
        <h3>{notice.title}</h3>
        <p>{notice.text}</p>
        {host ? (
          <a className="agent-card-link" href={mainLink} target="_blank" rel="noopener noreferrer" onClick={leave}>
            <span aria-hidden="true">↗</span> {host}
          </a>
        ) : null}
        <div className="agent-card-actions">
          {notice.never ? (
            <button
              type="button"
              className="agent-card-btn agent-card-btn--quiet"
              onClick={() => {
                notice.never?.onClick();
                leave();
              }}
            >
              {notice.never.label}
            </button>
          ) : null}
          {notice.secondary ? (
            <button type="button" className="agent-card-btn" onClick={leave}>
              {notice.secondary}
            </button>
          ) : null}
          {buttons
            .slice(1)
            .reverse()
            .map((b) => (
              <a key={b.link + b.label} className="agent-card-btn" href={b.link} target="_blank" rel="noopener noreferrer" onClick={leave}>
                {b.label}
              </a>
            ))}
          {host ? (
            <a className="agent-card-btn agent-card-btn--main" href={mainLink} target="_blank" rel="noopener noreferrer" onClick={leave}>
              {buttons[0]?.label ?? notice.primary}
            </a>
          ) : (
            <button type="button" className="agent-card-btn agent-card-btn--main" onClick={leave}>
              {notice.primary}
            </button>
          )}
        </div>
      </div>
      {still ? null : <i className="agent-card-time" style={{ width: `${left * 100}%` }} />}
    </div>
  );
}
