import { useEffect, useState } from 'react';
import { useLang, useT, type Key } from '../i18n';
import { useAlertPrefs } from '../lib/alerts';
import { ensureHighlightFor } from '../lib/highlightFor';
import { usePrefs } from '../lib/prefs';
import { SOUNDS, SOUND_CATEGORIES, categoryName, soundName } from '../lib/soundBank';
import { VOICE_ID, playAlert } from '../lib/voice';
import { kindHex, kindLabel, panelLabel } from '../lorenzo/LorenzoWindow';
import { ALERT_KINDS, CARD_SIZES, kindSound, UI_SIZES, DEFAULT_KEYS, HOT_ACTIONS, KIND_TAG, PANEL_KINDS, expandMacro, validFreeText, VIEWS, openLorenzoWindow, LORENZO_FULL_NAME, parseList, useLorenzoPrefs, type AlertKind, type CardSize, type UiSize, type KindRule, type LorenzoPrefs, type PanelKind } from '../lorenzo/model';
import { Check } from './common';
import { Actions, Cell, Group, Page } from './layout';

const BOOL_COLS = ['show', 'sound', 'voice', 'popup', 'phone', 'onlyCq', 'only73'] as const;
const colLabel = (c: (typeof BOOL_COLS)[number] | 'minSnr'): Key => `lor.r.${c}` as Key;
type ListKey = 'ignored' | 'wanted2' | 'wanted3' | 'keywords';
const LISTS: readonly ListKey[] = ['wanted2', 'wanted3', 'ignored', 'keywords'];

/** Un elenco da scrivere a mano: si salva quando si esce dal campo. */
function ListBox({ k }: { k: ListKey }) {
  const t = useT();
  const value = useLorenzoPrefs((s) => s.prefs[k]);
  const set = useLorenzoPrefs((s) => s.set);
  const [text, setText] = useState(value.join(' '));
  useEffect(() => setText(value.join(' ')), [value]);
  return (
    <Cell label={t(`lor.set.list.${k}` as Key)} hint={t(`tip.lor.set.list.${k}` as Key)}>
      <textarea className="lor-set-list" rows={2} value={text} onChange={(e) => setText(e.target.value)} onBlur={() => set({ [k]: parseList(text) } as Partial<LorenzoPrefs>)} />
    </Cell>
  );
}

/** Le macro di testo libero, una per riga: si salvano uscendo dal campo; una troppo lunga per IU3ABC viene segnalata. */
function MacroBox() {
  const t = useT();
  const value = useLorenzoPrefs((s) => s.prefs.macros);
  const set = useLorenzoPrefs((s) => s.set);
  const [text, setText] = useState(value.join('\n'));
  useEffect(() => setText(value.join('\n')), [value]);
  const bad = text.split('\n').map((m) => m.trim()).filter((m) => m && !validFreeText(expandMacro(m, 'IU3ABC')));
  return (
    <>
      <textarea
        className="lor-set-list"
        rows={3}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onBlur={() => set({ macros: text.split('\n').map((m) => m.trim().toUpperCase()).filter((m) => m !== '' && m.length <= 20).slice(0, 6) })}
      />
      {bad.length > 0 ? <span className="sx-hint lor-dt--out">{t('lor.set.macrosBad', { list: bad.join(', ') })}</span> : null}
    </>
  );
}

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
  const setPanel = (i: number, v: PanelKind | '') => {
    const next = [...p.panels];
    if (v === '') next.splice(i, 1);
    else next[i] = v;
    set({ panels: next.length > 0 ? next : ['alerts'] });
  };

  return (
    <Page>
      <div className="lor-set-intro">
        <p>
          <b>{LORENZO_FULL_NAME}</b> — {t('lor.set.intro')}
        </p>
        <span className="lor-set-intro-btns">
          {on ? (
            <button type="button" className="glass" onClick={openLorenzoWindow}>
              {t('lor.open')}
            </button>
          ) : null}
          <a className="glass" href={`${location.origin}/#/guida/s-lorenzo`} target="_blank" rel="noreferrer">
            {t('lor.set.guide')}
          </a>
        </span>
      </div>
      <Group title={t('lor.set.group')}>
        <Check label={t('lor.set.enable')} hint={t('tip.lor.set.enable')} checked={on} onChange={(v) => {
          usePrefs.getState().set({ lorenzo: v });
          // acceso: la finestra si apre subito (il clic sulla casella e' il gesto che il browser vuole per aprire una finestra)
          if (v) openLorenzoWindow();
        }} />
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
            <Cell label={t('lor.set.uiSize')} hint={t('tip.lor.set.uiSize')}>
              <select value={p.uiSize} onChange={(e) => set({ uiSize: e.target.value as UiSize })}>
                {UI_SIZES.map((v) => (
                  <option key={v} value={v}>
                    {t(`lor.ui.${v}` as Key)}
                  </option>
                ))}
              </select>
            </Cell>
            <Cell label={t('lor.set.side')}>
              <select value={p.side} onChange={(e) => set({ side: e.target.value === 'left' ? 'left' : 'right' })}>
                <option value="right">{t('lor.side.right')}</option>
                <option value="left">{t('lor.side.left')}</option>
              </select>
            </Cell>
            <Check label={t('lor.set.grid')} checked={p.grid} onChange={(v) => set({ grid: v })} />
            <Cell label={t('lor.set.cardSize')} hint={t('tip.lor.set.cardSize')}>
              <select value={p.cardSize} onChange={(e) => set({ cardSize: e.target.value as CardSize })}>
                {CARD_SIZES.map((v) => (
                  <option key={v} value={v}>
                    {t(`lor.size.${v}` as Key)}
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
        <Group title={t('lor.set.panels')}>
          <p className="sx-hint">{t('tip.lor.set.panels')}</p>
          {[0, 1, 2, 3].map((i) =>
            i <= p.panels.length && i < 4 ? (
              <Cell key={i} label={`${t('lor.set.panel')} ${i + 1}`}>
                <select value={p.panels[i] ?? ''} onChange={(e) => setPanel(i, e.target.value as PanelKind | '')}>
                  {i > 0 ? <option value="">—</option> : null}
                  {PANEL_KINDS.map((k) => (
                    <option key={k} value={k}>
                      {t(panelLabel(k))}
                    </option>
                  ))}
                </select>
              </Cell>
            ) : null,
          )}
        </Group>
      ) : null}
      {on ? (
        <Group title={t('lor.set.window')}>
          <Check label={t('lor.set.popupWindow')} hint={t('tip.lor.set.popupWindow')} checked={p.popupWindow} onChange={(v) => set({ popupWindow: v })} />
          <Cell label={t('lor.set.dtMax')} hint={t('tip.lor.set.dtMax')}>
            <input type="number" min={0.1} max={5} step={0.1} value={p.dtMax} onChange={(e) => set({ dtMax: Math.min(5, Math.max(0.1, Math.round((Number(e.target.value) || 1) * 10) / 10)) })} />
          </Cell>
          <p className="sx-hint">{t('tip.lor.set.keys')}</p>
          {HOT_ACTIONS.map((a) => (
            <Cell key={a} label={t(`lor.key.${a}` as Key)}>
              <input
                className="lor-set-key"
                value={p.keys[a]}
                readOnly
                aria-label={t(`lor.key.${a}` as Key)}
                onKeyDown={(e) => {
                  e.preventDefault();
                  if (e.key === 'Tab') return;
                  if (e.key === 'Escape') set({ keys: { ...p.keys, [a]: DEFAULT_KEYS[a] } });
                  else if (!e.ctrlKey && !e.altKey && !e.metaKey && e.key.length <= 12) set({ keys: { ...p.keys, [a]: e.key } });
                }}
              />
            </Cell>
          ))}
          <Cell label={t('lor.set.macros')} hint={t('tip.lor.set.macros')}>
            <MacroBox />
          </Cell>
        </Group>
      ) : null}
      {on ? (
        <Group title={t('lor.set.lists')}>
          <p className="sx-hint">{t('tip.lor.set.lists')}</p>
          {LISTS.map((k) => (
            <ListBox key={k} k={k} />
          ))}
        </Group>
      ) : null}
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
          <Check label={t('lor.set.muteAurora')} hint={t('tip.lor.set.muteAurora')} checked={p.muteAurora} onChange={(v) => set({ muteAurora: v })} />
          <Check label={t('lor.set.sayCountry')} hint={t('tip.lor.set.sayCountry')} checked={p.sayCountry} onChange={(v) => set({ sayCountry: v })} />
          <Check label={t('lor.set.phoneEngine')} hint={t('tip.lor.set.phoneEngine')} checked={p.phoneEngine} onChange={(v) => set({ phoneEngine: v })} />
          <Check label={t('lor.away')} hint={t('tip.lor.away')} checked={p.away} onChange={(v) => set({ away: v })} />
          <Cell label={t('lor.set.hours')} hint={t('tip.lor.set.hours')}>
            <span className="lor-hours" role="group" aria-label={t('lor.set.hours')}>
              {p.hours.map((h, i) => (
                <button
                  key={i}
                  type="button"
                  className={`lor-hour${h ? ' lor-hour--on' : ''}`}
                  aria-pressed={h}
                  onClick={() => set({ hours: p.hours.map((x, j) => (j === i ? !x : x)) })}
                >
                  {String(i).padStart(2, '0')}
                </button>
              ))}
            </span>
          </Cell>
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
                  <th>{t('lor.set.kindSound')}</th>
                  <th>{t('lor.color')}</th>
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
                    <td>
                      <span className="snd-pick">
                        <select className="snd-select lor-set-snd" aria-label={`${t(kindLabel(k))} - ${t('lor.set.kindSound')}`} value={p.rules[k].soundId} onChange={(e) => setRule(k, { soundId: e.target.value })}>
                          <option value="">{t('lor.set.soundDefault')}</option>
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
                        <button type="button" className="glass snd-try" aria-label={`${t(kindLabel(k))} - ${t('lor.set.kindSound')}`} onClick={() => playAlert(kindSound(p, k), volume, {}, true)}>
                          <span aria-hidden="true">▶</span>
                        </button>
                      </span>
                    </td>
                    <td>
                      <input
                        type="color"
                        aria-label={`${t(kindLabel(k))} - ${t('lor.color')}`}
                        value={kindHex(p, k)}
                        onChange={(e) => set({ colors: { ...p.colors, [k]: e.target.value } })}
                      />
                      {p.colors[k] ? (
                        <button type="button" className="lor-set-reset" aria-label={t('lor.set.colorReset')} title={t('lor.set.colorReset')} onClick={() => {
                          const c = { ...p.colors };
                          delete c[k];
                          set({ colors: c });
                        }}>
                          ↺
                        </button>
                      ) : null}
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
