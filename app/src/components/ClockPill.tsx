import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { correctClock, getClock, type ClockState } from '../api/client';
import { toast } from '../lib/toast';
import { useT, type T } from '../i18n';
import { clockInTolerance, signedMs } from '../lib/clock';

/** Oltre questo tempo senza una verifica riuscita l'orologio si segnala anche se l'ultima misura era buona. */
export const CLOCK_STALE_MS = 24 * 60 * 60_000;

/** Con l'orologio interno corretto attivo e il PC fuori tolleranza: il testo informativo («corretto da Aurora: +1049 ms»), altrimenti `null`. */
export function clockInfo(state: ClockState | undefined, t: T): string | null {
  const internal = state?.internal;
  const offset = state?.last?.offset_ms ?? null;
  if (!state || !internal || internal.state !== 'active' || offset === null || clockInTolerance(offset, state.config.warn_ms)) return null;
  return `${t('clock.alert.off', { ms: Math.round(Math.abs(offset)) })} · ${t('clock.internal.active', { ms: signedMs(internal.applied_ms) })}`;
}

/** Il testo dell'avviso, o `null` se l'orologio va bene (niente da mostrare). */
export function clockAlert(state: ClockState | undefined, now: number, t: T): string | null {
  if (!state) return null;
  const warn = state.config.warn_ms;
  const offset = state.last?.offset_ms ?? null;
  if (offset !== null && !clockInTolerance(offset, warn)) return t('clock.alert.off', { ms: Math.round(Math.abs(offset)) });
  const good = state.last_good_ms ?? null;
  if (good === null) {
    // finche' il primo controllo non c'e' stato non si allarma; se c'e' stato ed e' fallito, si'
    return state.last && state.last.offset_ms === null ? t('clock.alert.never') : null;
  }
  const age = now - good;
  if (age <= CLOCK_STALE_MS) return null;
  const hours = Math.floor(age / 3_600_000);
  const days = Math.floor(hours / 24);
  return t('clock.alert.stale', { days: days >= 2 ? t('clock.alert.days', { n: days }) : t('clock.alert.hours', { n: hours }) });
}

/**
 * Nella barra di stato non c'e' piu' niente finche' l'orologio va bene: compare un avviso solo se l'ora e' fuori tolleranza o non si e'
 * potuta verificare da piu' di un giorno (anche tra un avvio e l'altro). Un clic corregge subito l'ora di Windows; se non si puo'
 * (permessi), apre le impostazioni dell'orologio con le prove NTP.
 */
export function ClockPill() {
  const t = useT();
  const clock = useQuery({ queryKey: ['clock'], queryFn: getClock, retry: false, refetchInterval: 60_000 });
  const client = useQueryClient();
  const [busy, setBusy] = useState(false);
  const info = clockInfo(clock.data, t);
  const text = clockAlert(clock.data, Date.now(), t);
  // l'orologio interno corretto funziona: niente allarme, solo un'informazione (un clic apre le impostazioni dell'orologio)
  if (info) {
    return (
      <button type="button" className="pill clock-alert" title={t('tip.clock.internalPill')} onClick={() => (location.hash = '#/impostazioni/clock')}>
        {info}
      </button>
    );
  }
  if (!text) return null;
  const fix = async () => {
    setBusy(true);
    try {
      const m = await correctClock();
      toast(t('clock.fixed', { ms: Math.round(Math.abs(m.offset_ms ?? 0)) }), 'ok');
      await client.invalidateQueries({ queryKey: ['clock'] });
    } catch {
      location.hash = '#/impostazioni/clock';
    } finally {
      setBusy(false);
    }
  };
  return (
    <button type="button" className="pill pill--warn clock-alert" title={t('tip.clock.fix')} disabled={busy} onClick={() => void fix()}>
      ⚠ {text}
    </button>
  );
}
