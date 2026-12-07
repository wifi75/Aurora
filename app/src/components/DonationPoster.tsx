import '../styles/first-run.css';
import '../styles/donation.css';
import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useT } from '../i18n';
import { DONATION_URL, donationDue, markDonated, markDonationShown, readDonationState } from '../lib/donationPoster';
import { useStation } from '../state/station';
import { Logo } from './Logo';

/** Secondi di calma (niente trasmissione, niente QSO, nessun'altra finestra modale) prima che la locandina compaia. */
const QUIET_MS = 8000;

/**
 * Niente trasmissione e niente QSO in corso: Tx spenta e motore che non trasmette. Senza stato dal motore (motore fermo, nessuna radio)
 * non si trasmette: vale come calma; se lo stato arriva con la Tx accesa entro gli 8 secondi, l'attesa riparte.
 */
export function stationIdle(status: { transmitting: boolean; tx_enabled: boolean } | null | undefined): boolean {
  return !status || (!status.transmitting && !status.tx_enabled);
}

/**
 * Locandina delle donazioni, al centro con lo sfondo scurito: compare pochi secondi dopo l'avvio, solo nella finestra principale del PC
 * (mai sul telefono: dal telefono si trasmette e si riceve), mai durante una trasmissione o un QSO (aspetta che finiscano) e mai sopra
 * un'altra finestra modale (prima configurazione, avvisi). Quando e quante volte lo decide `lib/donationPoster.ts`.
 */
export function DonationPoster() {
  const idle = useStation((s) => stationIdle(s.status));
  const [open, setOpen] = useState(false);
  const decided = useRef(!donationDue(readDonationState(), Date.now()));

  useEffect(() => {
    if (decided.current || open || !idle) return;
    const timer = window.setTimeout(() => {
      if (decided.current || document.querySelector('[aria-modal="true"]')) return;
      decided.current = true;
      markDonationShown(Date.now());
      setOpen(true);
    }, QUIET_MS);
    return () => window.clearTimeout(timer);
  }, [idle, open]);

  return open ? <DonationDialog onClose={() => setOpen(false)} /> : null;
}

export function DonationDialog({ onClose }: { onClose: () => void }) {
  const t = useT();
  const card = useRef<HTMLDivElement | null>(null);
  const first = useRef<HTMLAnchorElement | null>(null);

  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    first.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      // Esc chiude, ma senza fermare l'evento: Esc resta anche l'arresto della trasmissione
      if (e.key === 'Escape') onClose();
      if (e.key !== 'Tab' || !card.current) return;
      const items = [...card.current.querySelectorAll<HTMLElement>('a[href], button:not([disabled])')];
      const a = items[0];
      const z = items[items.length - 1];
      if (!a || !z) return;
      if (e.shiftKey && document.activeElement === a) {
        e.preventDefault();
        z.focus();
      } else if (!e.shiftKey && document.activeElement === z) {
        e.preventDefault();
        a.focus();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      before?.focus?.();
    };
  }, [onClose]);

  return createPortal(
    <div className="first-run don" role="dialog" aria-modal="true" aria-labelledby="don-title" aria-describedby="don-lead">
      <div className="first-run__card don-card" ref={card}>
        <div className="first-run__glow" aria-hidden="true" />
        <header className="don-head">
          <Logo size={40} animated />
          <span className="don-brand">
            <b>AURORA</b>
            <span>IU3WJQ</span>
          </span>
          <button type="button" className="don-x" aria-label={t('don.close')} title={t('don.close')} onClick={onClose}>
            ×
          </button>
        </header>
        <div className="don-body">
          <h2 id="don-title" className="don-title">
            {t('don.title')}
          </h2>
          <p id="don-lead" className="don-lead">
            {t('don.lead')}
          </p>
          <ul className="don-list">
            <li>{t('don.item1')}</li>
            <li>{t('don.item2')}</li>
            <li>{t('don.item3')}</li>
          </ul>
          <p className="don-star">{t('don.star')}</p>
          <p className="don-sign">{t('don.sign')}</p>
          <a ref={first} className="don-paypal" href={DONATION_URL} target="_blank" rel="noopener noreferrer" onClick={onClose}>
            {t('don.paypal')}
          </a>
          <div className="don-more">
            <button type="button" className="don-link" onClick={onClose}>
              {t('don.later')}
            </button>
            <button
              type="button"
              className="don-link"
              onClick={() => {
                markDonated();
                onClose();
              }}
            >
              {t('don.done')}
            </button>
          </div>
        </div>
      </div>
    </div>,
    document.body,
  );
}
