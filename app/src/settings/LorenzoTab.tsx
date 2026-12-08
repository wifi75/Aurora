import { useLang, useT, type Key } from '../i18n';
import { useAlertPrefs } from '../lib/alerts';
import { ensureHighlightFor } from '../lib/highlightFor';
import { usePrefs } from '../lib/prefs';
import { SOUNDS, SOUND_CATEGORIES, categoryName, soundName } from '../lib/soundBank';
import { VOICE_ID, playAlert } from '../lib/voice';
import { kindLabel } from '../lorenzo/LorenzoWindow';
import { ALERT_KINDS, KIND_TAG, VIEWS, openLorenzoWindow, useLorenzoPrefs, type AlertKind, type KindRule } from '../lorenzo/model';
import { Check } from './common';
import { Actions, Cell, Group, Page } from './layout';

const BOOL_COLS = ['show', 'sound', 'voice', 'popup', 'phone', 'onlyCq', 'only73'] as const;
const colLabel = (c: (typeof BOOL_COLS)[number] | 'minSnr'): Key => `lor.r.${c}` as Key;

/** Impostazioni di Lorenzo (Aspetto e avvisi > Lorenzo): tutte qui, spente di fabbrica. */
export function LorenzoTab() {
  const t = useT();
  const lang = useLang((s) => s.lang);
  const on = usePrefs((s) => s.prefs.lorenzo);
  const p = useLorenzoPrefs((s) => s.prefs);
  const set = useLorenzoPrefs((s) => s.set);
  const setRule = useLorenzoPrefs((s) => s.setRule);
  const volume = useAlertPrefs((s) => s.prefs.volume);

  const change = (k: AlertKind, c: keyof KindRule, v: boolean | number) => {
    setRule(k, { [c]: v });
    // senza la sua evidenziazione il motore non calcola la novita' e l'elenco resterebbe vuoto (come per i filtri, issue #7)
    if (c === 'show' && v === true && KIND_TAG[k]) void ensureHighlightFor(KIND_TAG[k] ?? '');
    if (c === 'popup' && v === true && typeof Notification !== 'undefined' && Notification.permission === 'default') void Notification.requestPermission();
  };

  return (
    <Page>
      <Group title={t('lor.set.group')}>
        <Check label={t('lor.set.enable')} hint={t('tip.lor.set.enable')} checked={on} onChange={(v) => usePrefs.getState().set({ lorenzo: v })} />
        {on ? (
          <>
            <Cell label={t('lor.set.view')}>
              <select value={p.view} onChange={(e) => set({ view: e.target.value as (typeof VIEWS)[number] })}>
                {VIEWS.map((v) => (
                  <option key={v} value={v}>
                    {t(`lor.view.${v}` as Key)}
                  </option>
                ))}
              </select>
            </Cell>
            <Check label={t('lor.set.anim')} hint={t('tip.lor.set.anim')} checked={p.anim} onChange={(v) => set({ anim: v })} />
            <Check label={t('lor.set.lookup')} hint={t('tip.lor.set.lookup')} checked={p.lookup} onChange={(v) => set({ lookup: v })} />
            <Cell label={t('lor.set.keep')}>
              <input type="number" min={1} max={120} value={p.keepMin} onChange={(e) => set({ keepMin: Math.min(120, Math.max(1, Number(e.target.value) || 15)) })} />
            </Cell>
            <Actions>
              <button type="button" className="glass" onClick={openLorenzoWindow}>
                {t('lor.open')}
              </button>
            </Actions>
          </>
        ) : null}
      </Group>
      {on ? (
        <Group title={t('lor.set.sounds')}>
          <Cell label={t('lor.set.soundId')} hint={t('tip.lor.set.soundId')}>
            <span className="snd-pick">
              <select className="snd-select" value={p.soundId} onChange={(e) => set({ soundId: e.target.value })}>
                {SOUND_CATEGORIES.map((c) => (
                  <optgroup key={c.id} label={categoryName(c.id, lang)}>
                    {SOUNDS.filter((s) => s.category === c.id).map((s) => (
                      <option key={s.id} value={s.id}>
                        {soundName(s.id, lang)}
                      </option>
                    ))}
                  </optgroup>
                ))}
              </select>
              <button type="button" className="glass snd-try" aria-label={t('lor.set.soundId')} onClick={() => playAlert(p.soundId, volume, {}, true)}>
                <span aria-hidden="true">▶</span>
              </button>
              <button type="button" className="glass snd-try" aria-label={t('lor.r.voice')} onClick={() => playAlert(VOICE_ID, volume, { event: 'new_dxcc', call: 'IU3ABC' }, true)}>
                <span aria-hidden="true">🗣</span>
              </button>
            </span>
          </Cell>
          <Check label={t('lor.set.sayCountry')} hint={t('tip.lor.set.sayCountry')} checked={p.sayCountry} onChange={(v) => set({ sayCountry: v })} />
        </Group>
      ) : null}
      {on ? (
        <Group title={t('lor.set.rules')} span={3}>
          <p className="sx-hint">{t('tip.lor.set.rules')}</p>
          <div className="lor-set-wrap">
            <table className="lor-set-table">
              <thead>
                <tr>
                  <th>{t('lor.set.kind')}</th>
                  {BOOL_COLS.map((c) => (
                    <th key={c}>{t(colLabel(c))}</th>
                  ))}
                  <th>{t(colLabel('minSnr'))}</th>
                </tr>
              </thead>
              <tbody>
                {ALERT_KINDS.map((k) => (
                  <tr key={k}>
                    <td>{t(kindLabel(k))}</td>
                    {BOOL_COLS.map((c) => (
                      <td key={c}>
                        <input type="checkbox" aria-label={`${t(kindLabel(k))} - ${t(colLabel(c))}`} checked={p.rules[k][c]} onChange={(e) => change(k, c, e.target.checked)} />
                      </td>
                    ))}
                    <td>
                      <input
                        type="number"
                        min={-30}
                        max={30}
                        className="lor-set-snr"
                        aria-label={`${t(kindLabel(k))} - ${t(colLabel('minSnr'))}`}
                        value={p.rules[k].minSnr}
                        onChange={(e) => change(k, 'minSnr', Math.min(30, Math.max(-30, Math.round(Number(e.target.value) || -30))))}
                      />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </Group>
      ) : null}
    </Page>
  );
}
