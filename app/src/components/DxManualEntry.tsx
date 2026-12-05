import { useQueryClient } from '@tanstack/react-query';
import { useState, type KeyboardEvent, type ReactNode } from 'react';
import { getWishlist, postControl, postDx, putWishlist } from '../api/client';
import { useT } from '../i18n';
import { replyErrorMessage } from '../lib/replyError';
import { toast } from '../lib/toast';
import { baseCall } from '../lib/wishlist';
import { useStation } from '../state/station';

/** Locatore di 4 caratteri (due lettere A-R e due cifre), come `is_grid` del motore. */
function isGrid4(g: string): boolean {
  return g !== 'RR73' && /^[A-R]{2}\d{2}$/.test(g);
}

/**
 * Nominativo accettato dal motore per il DX (`is_valid_call` e `clean_dx_call`): da 3 a 12 caratteri fra lettere, cifre e «/», con almeno una
 * lettera e una cifra, e non un locatore. Il motore scarta in silenzio quelli che non passano: si controllano qui per dirlo subito.
 */
export function validDxCall(raw: string): boolean {
  const c = raw.trim().toUpperCase();
  return c.length >= 3 && c.length <= 12 && /^[A-Z0-9/]+$/.test(c) && /\d/.test(c) && /[A-Z]/.test(c) && c !== 'RR73' && !isGrid4(c);
}

/** Locatore del DX: vuoto (nessuno), 4 caratteri (FN42) o 6 (FN42AB), come `is_valid_locator` del motore. */
export function validDxGrid(raw: string): boolean {
  const g = raw.trim().toUpperCase();
  return g === '' || isGrid4(g) || (g.length === 6 && isGrid4(g.slice(0, 4)) && /^[A-X]{2}$/.test(g.slice(4)));
}

interface Props {
  /** Nominativo e locatore del DX attuale, per riempire i campi all'apertura. */
  call: string;
  grid: string;
  /** L'etichetta DX (o il «—»): un clic apre i campi. */
  children: ReactNode;
}

/**
 * Il DX scritto a mano nel riquadro Trasmissione: un clic sull'etichetta DX (o sul «—») apre nominativo e locatore; Invio li manda al
 * motore (`POST /commands/dx`), che ricompone i messaggi Tx1-Tx6 senza trasmettere; Esc annulla. Il pulsante «×» libera il DX come
 * «Canc DX». Serve per chiamare una stazione che non si e' decodificata (per esempio in EME).
 */
export function DxManualEntry({ call, grid, children }: Props) {
  const t = useT();
  const client = useQueryClient();
  const [draft, setDraft] = useState<{ call: string; grid: string } | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);

  const open = () => {
    setDraft({ call, grid });
    setError('');
  };
  const cancel = () => {
    setDraft(null);
    setError('');
  };
  const send = async () => {
    if (!draft || busy) return;
    const c = draft.call.trim().toUpperCase();
    const g = draft.grid.trim().toUpperCase();
    if (!validDxCall(c)) {
      setError(c === '' ? t('dxe.needCall') : t('dxe.badCall', { call: c }));
      return;
    }
    if (!validDxGrid(g)) {
      setError(t('dxe.badGrid', { grid: g }));
      return;
    }
    setBusy(true);
    try {
      await postDx(c, g);
      setDraft(null);
      setError('');
      void client.invalidateQueries({ queryKey: ['controls'] });
    } catch (e) {
      setError(replyErrorMessage(e, t));
    } finally {
      setBusy(false);
    }
  };
  const clear = () => {
    useStation.getState().setPendingDx(null);
    void postControl('clear_dx').catch((e: unknown) => toast(replyErrorMessage(e, t), 'error'));
  };

  /** Mette il DX attuale nella lista dei desiderati (e accende gli avvisi): Aurora avvisa quando la stazione compare. */
  const watch = async () => {
    const c = baseCall(call.trim().toUpperCase());
    try {
      const { config } = await getWishlist();
      if (config.enabled && config.calls.includes(c)) {
        toast(t('dxe.watchAlready', { call: c }), 'info');
        return;
      }
      await putWishlist({ ...config, enabled: true, calls: config.calls.includes(c) ? config.calls : [...config.calls, c] });
      void client.invalidateQueries({ queryKey: ['wishlist'] });
      toast(t('dxe.watched', { call: c }), 'ok');
    } catch (e) {
      toast(replyErrorMessage(e, t), 'error');
    }
  };

  if (!draft) {
    return (
      <span className="dxe dxe--closed">
        <button type="button" className="dxe-open" title={t('tip.dxe.open')} aria-label={t('tip.dxe.open')} onClick={open}>
          {children}
        </button>
        {call ? (
          <button type="button" className="dxe-watch" title={t('tip.dxe.watch')} aria-label={t('tip.dxe.watch')} onClick={() => void watch()}>
            ◉
          </button>
        ) : null}
        {call ? (
          <button type="button" className="dxe-clear" title={t('tip.dxe.clear')} aria-label={t('tip.dxe.clear')} onClick={clear}>
            ×
          </button>
        ) : null}
      </span>
    );
  }

  const keys = (e: KeyboardEvent) => {
    // Invio ed Esc servono ai campi: non devono arrivare ai tasti della pagina (un Esc fermerebbe la trasmissione, due libererebbero il DX)
    e.stopPropagation();
    if (e.key === 'Enter') {
      e.preventDefault();
      void send();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      cancel();
    }
  };
  const bad = error !== '';
  return (
    <span className="dxe dxe--edit" role="group" aria-label={t('cmd.cap.dx')} title={t('tip.dxe.keys')}>
      <input
        className="data dxe-call"
        value={draft.call}
        autoFocus
        placeholder={t('cmd.dxCall')}
        aria-label={t('cmd.dxCall')}
        aria-invalid={bad}
        maxLength={12}
        spellCheck={false}
        autoComplete="off"
        autoCapitalize="characters"
        title={t('tip.cmd.dxCall')}
        onChange={(e) => {
          setDraft({ ...draft, call: e.target.value.toUpperCase() });
          setError('');
        }}
        onKeyDown={keys}
      />
      <input
        className="data dxe-grid"
        value={draft.grid}
        placeholder={t('cmd.dxGrid')}
        aria-label={t('cmd.dxGrid')}
        maxLength={6}
        spellCheck={false}
        autoComplete="off"
        autoCapitalize="characters"
        title={t('tip.cmd.dxGrid')}
        onChange={(e) => {
          setDraft({ ...draft, grid: e.target.value.toUpperCase() });
          setError('');
        }}
        onKeyDown={keys}
      />
      <button type="button" className="dxe-ok" disabled={busy} title={t('tip.dxe.keys')} onClick={() => void send()}>
        {t('dxe.ok')}
      </button>
      <button type="button" className="dxe-cancel" title={t('dxe.cancel')} aria-label={t('dxe.cancel')} onClick={cancel}>
        ×
      </button>
      {bad ? (
        <span className="dxe-error" role="alert">
          {error}
        </span>
      ) : null}
    </span>
  );
}
