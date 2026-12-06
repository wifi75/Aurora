import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from 'react';
import { catProfile, connectCat, disconnectCat, getCat, type CatSnapshot } from '../api/client';
import { useT } from '../i18n';
import { usePhone } from '../lib/phone';
import { useStation } from '../state/station';

/**
 * Collega e scollega il CAT dalla barra dei comandi, senza aprire le Impostazioni: utile quando un altro programma deve usare la stessa
 * radio. Acceso (verde) se la radio e' collegata; un clic scollega, un altro ricollega. Senza un sistema CAT scelto non si mostra.
 *
 * Con almeno un profilo radio salvato (e un collegamento diverso da Cat4OM, che ha gia' il menu RADIO nel display) il pulsante ha a destra
 * le tre lineette di un menu a tendina con i profili (richiesta #142): sceglierne uno lo carica come «Carica» nelle Impostazioni e ricollega
 * la radio. Il profilo cambia solo il collegamento (sistema, porta, modello): Aurora non scrive frequenza, modo o potenza. Bloccato mentre
 * si trasmette, mai da solo.
 */
export function CatSwitch() {
  const t = useT();
  const client = useQueryClient();
  const phone = usePhone();
  const transmitting = useStation((s) => s.status?.transmitting ?? false);
  const cat = useQuery({ queryKey: ['cat'], queryFn: getCat, retry: false, refetchInterval: 3000 });
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);
  const [switching, setSwitching] = useState<string | null>(null);
  const [failure, setFailure] = useState('');
  // la barra dei pulsanti taglia cio' che sporge (overflow nascosto): menu e avviso sono `fixed`, sotto il pulsante
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  const root = useRef<HTMLSpanElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const snap = cat.data;
  const txBusy = transmitting || !!snap?.status.rig?.ptt;

  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => {
      if (root.current && !root.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('mousedown', away);
    // il primo profilo (o quello in uso) prende il fuoco: si sceglie con le frecce e Invio
    const first = menu.current?.querySelector<HTMLButtonElement>('[aria-checked="true"]') ?? menu.current?.querySelector<HTMLButtonElement>('button');
    first?.focus();
    return () => document.removeEventListener('mousedown', away);
  }, [open]);
  // trasmissione iniziata a menu aperto: il menu si chiude
  useEffect(() => {
    if (txBusy) setOpen(false);
  }, [txBusy]);
  // l'avviso di errore resta qualche secondo, poi sparisce da solo
  useEffect(() => {
    if (!failure) return;
    const id = window.setTimeout(() => setFailure(''), 8000);
    return () => window.clearTimeout(id);
  }, [failure]);

  if (!snap || snap.config.backend === 'none') return null;
  const state = snap.status.state;
  const on = state === 'connected';
  const trying = busy || state === 'connecting' || state === 'reconnecting';
  const toggle = async () => {
    setBusy(true);
    try {
      const next: CatSnapshot = on || trying ? await disconnectCat() : await connectCat();
      client.setQueryData(['cat'], next);
    } catch {
      // lo stato vero arriva con la rilettura qui sotto
    } finally {
      setBusy(false);
      void client.invalidateQueries({ queryKey: ['cat'] });
    }
  };
  const mainButton = (
    <button
      type="button"
      className={`rx-seg-item${on ? ' rx-seg-item--on' : ''}`}
      aria-pressed={on}
      disabled={busy || switching !== null}
      title={t(on ? 'ctl.cat.tipOn' : 'ctl.cat.tipOff')}
      onClick={() => void toggle()}
    >
      {t('ctl.cat')}
    </button>
  );
  const profiles = snap.profiles ?? [];
  // niente profili, Cat4OM (menu RADIO nel display) o telefono (le impostazioni si cambiano solo dal PC): il pulsante resta com'era
  if (profiles.length === 0 || snap.config.backend === 'cat4om' || phone) return mainButton;

  const choose = async (name: string) => {
    setOpen(false);
    if (txBusy || switching !== null) return;
    place();
    setSwitching(name);
    setFailure('');
    try {
      // come «Carica» e poi «Collega» nelle Impostazioni: il caricamento scollega, il collegamento riapre con il profilo nuovo
      client.setQueryData(['cat'], await catProfile('load', name));
      client.setQueryData(['cat'], await connectCat());
    } catch {
      setFailure(t('ctl.cat.profiles.failed', { name }));
    } finally {
      setSwitching(null);
      void client.invalidateQueries({ queryKey: ['cat'] });
    }
  };
  const onMenuKey = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      setOpen(false);
      root.current?.querySelector<HTMLButtonElement>('.cat-menu-btn')?.focus();
      return;
    }
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const items = [...(menu.current?.querySelectorAll<HTMLButtonElement>('button') ?? [])];
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    const next = e.key === 'ArrowDown' ? (at + 1) % items.length : (at - 1 + items.length) % items.length;
    items[next]?.focus();
  };
  const place = () => {
    const r = root.current?.getBoundingClientRect();
    // la scala dell'interfaccia e' un CSS `zoom` sulla pagina: le coordinate di un elemento `fixed` valgono nello spazio zoomato
    const zoom = Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--ui-zoom')) || 1;
    if (r) setPos({ left: r.left / zoom, top: (r.bottom + 6) / zoom });
  };
  const menuTip = txBusy ? t('ctl.cat.profiles.tx') : switching !== null ? t('ctl.cat.profiles.switching', { name: switching }) : t('ctl.cat.profiles.tip');
  return (
    <span ref={root} className="cat-split">
      {mainButton}
      <button
        type="button"
        className="rx-seg-item cat-menu-btn"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-busy={switching !== null}
        aria-label={menuTip}
        title={menuTip}
        disabled={txBusy || switching !== null}
        onClick={() => {
          setFailure('');
          if (!open) place();
          setOpen(!open);
        }}
      >
        <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true" focusable="false">
          <path d="M2.5 4h11M2.5 8h11M2.5 12h11" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" fill="none" />
        </svg>
      </button>
      {open && pos ? (
        <div ref={menu} className="cat-profile-menu" role="menu" aria-label={t('ctl.cat.profiles.title')} style={{ left: pos.left, top: pos.top }} onKeyDown={onMenuKey}>
          <div className="cat-profile-head" aria-hidden="true">{t('ctl.cat.profiles.title')}</div>
          {profiles.map((p) => {
            const current = p.name === snap.active_profile;
            return (
              <button
                key={p.name}
                type="button"
                role="menuitemradio"
                aria-checked={current}
                className={current ? 'cat-profile-item cat-profile-item--on' : 'cat-profile-item'}
                disabled={txBusy}
                onClick={() => void choose(p.name)}
              >
                <span className="cat-profile-mark" aria-hidden="true">{current ? '✓' : ''}</span>
                <span>{p.name}</span>
              </button>
            );
          })}
        </div>
      ) : null}
      {failure ? (
        <span className="cat-profile-error" role="alert" style={pos ? { left: pos.left, top: pos.top } : undefined}>
          {failure}
        </span>
      ) : null}
    </span>
  );
}
