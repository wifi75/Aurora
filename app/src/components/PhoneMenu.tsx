import { useEffect, useRef, useState } from 'react';
import { useT } from '../i18n';
import { RxAudioPlayer, type RxAudioState } from '../lib/rxAudio';
import { ThemeToggle } from './ThemeToggle';

/**
 * Il menu piccolo della barra in alto del telefono (al posto dell'icona del tema): l'ascolto dell'audio ricevuto dal PC e il tema.
 * L'audio parte spento a ogni apertura della pagina e si accende solo con un tocco (l'iPhone non lo permette altrimenti).
 */
export function PhoneMenu() {
  const t = useT();
  const [open, setOpen] = useState(false);
  const [audio, setAudio] = useState<RxAudioState>('off');
  const player = useRef<RxAudioPlayer | null>(null);
  const host = useRef<HTMLSpanElement | null>(null);

  // chiusura della pagina: il flusso si chiude
  useEffect(() => () => player.current?.stop(), []);

  // un tocco fuori chiude il menu
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => {
      if (host.current && !host.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('pointerdown', away);
    return () => document.removeEventListener('pointerdown', away);
  }, [open]);

  // tornando alla pagina dopo il blocco dello schermo l'audio e' sospeso: serve un tocco
  useEffect(() => {
    const back = () => {
      if (document.visibilityState === 'visible' && player.current?.isSuspended()) setAudio('paused');
    };
    document.addEventListener('visibilitychange', back);
    return () => document.removeEventListener('visibilitychange', back);
  }, []);

  const on = audio !== 'off';
  const toggle = () => {
    if (on && audio !== 'paused' && audio !== 'blocked') {
      player.current?.stop();
      player.current = null;
      setAudio('off');
      return;
    }
    // dentro il tocco, senza attese prima: l'iPhone avvia l'audio solo cosi'
    player.current?.stop();
    const p = new RxAudioPlayer((s) => {
      if (player.current === p) setAudio(s);
    });
    player.current = p;
    p.start();
  };

  const note = audio === 'blocked' ? t('phone.rxAudioBlocked') : audio === 'error' ? t('phone.rxAudioError') : audio === 'paused' ? t('phone.rxAudioResume') : null;

  return (
    <span className="phone-menu" ref={host}>
      <button type="button" className={`phone-menu-btn${on ? ' phone-menu-btn--on' : ''}`} aria-label={t('phone.menu')} title={t('phone.menu')} aria-expanded={open} onClick={() => setOpen(!open)}>
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
          <path d="M4 7h16M4 12h16M4 17h16" />
        </svg>
      </button>
      {open ? (
        <span className="phone-menu-pop" role="group" aria-label={t('phone.menu')}>
          <label className="phone-menu-row">
            <span>{t('phone.rxAudio')}</span>
            <input type="checkbox" role="switch" className="phone-switch" checked={on && audio !== 'paused' && audio !== 'blocked'} onChange={toggle} />
          </label>
          {note ? <span className="phone-menu-note" role="status">{note}</span> : null}
          <span className="phone-menu-row">
            <span>{t('phone.theme')}</span>
            <span className="phone-theme">
              <ThemeToggle />
            </span>
          </span>
        </span>
      ) : null}
    </span>
  );
}
