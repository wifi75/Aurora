import { useQuery } from '@tanstack/react-query';
import { useEffect, useMemo, useRef, useState } from 'react';
import { getCallsign, getDxcc, getStats, getWishlist, putWishlist, type AwardStats } from '../api/client';
import { useT, type Key } from '../i18n';
import { flagCode } from '../lib/flags';
import { bandOf } from '../lib/format';
import { gridCenter, type Point } from '../lib/geo';
import { ringState } from '../lib/soundAssign';
import { VOICE_ID, playAlert } from '../lib/voice';
import { EMPTY_WISHLIST } from '../lib/wishlist';
import { utcTime } from '../components/NewDxAlert';
import { useStation } from '../state/station';
import { BoardView } from './BoardView';
import { EarthView } from './EarthView';
import { RadarView } from './RadarView';
import {
  ALERT_KINDS,
  KIND_VOICE,
  VIEWS,
  collect,
  filterAlerts,
  freshArrivals,
  phoneText,
  prune,
  requestReply,
  shownKinds,
  triggered,
  useLorenzoPrefs,
  type AlertItem,
  type AlertKind,
  type View,
} from './model';

/** Il colore di ogni tipo: quelli dei decode (Impostazioni > Colori), cosi' la finestra parla la stessa lingua dell'elenco. */
export const KIND_COLOR: Record<AlertKind, string> = {
  wanted: 'var(--wanted, var(--rare))',
  dxcc: 'var(--tag-new-dxcc, var(--rare))',
  dxccBand: 'var(--tag-new-dxcc-band, var(--rare))',
  zone: 'var(--tag-new-zone, var(--accent))',
  itu: 'var(--tag-new-itu, var(--accent))',
  grid: 'var(--tag-new-grid, var(--ok))',
  px: 'var(--tag-new-px, var(--accent))',
  pota: 'var(--ok)',
  sota: 'var(--warn)',
  call: 'var(--tag-new-call, var(--text-muted))',
  callBand: 'var(--tag-new-call-band, var(--text-muted))',
};

export const kindLabel = (k: AlertKind): Key => `lor.k.${k}` as Key;
const viewLabel = (v: View): Key => `lor.view.${v}` as Key;

/** I tipi «rari»: hanno l'aureola che pulsa. */
const RARE: ReadonlySet<AlertKind> = new Set(['wanted', 'dxcc', 'dxccBand']);

/** «Riduci movimento» del sistema: le animazioni del canvas si fermano (quelle CSS le ferma la regola @media). */
export function reducedMotion(): boolean {
  return typeof window !== 'undefined' && typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

export function useVisible(): boolean {
  const [v, setV] = useState(() => typeof document === 'undefined' || !document.hidden);
  useEffect(() => {
    const on = () => setV(!document.hidden);
    document.addEventListener('visibilitychange', on);
    return () => document.removeEventListener('visibilitychange', on);
  }, []);
  return v;
}

/** Dice il nome del paese con la voce del sistema, se c'e' (dopo la voce registrata di Aurora). */
function sayWithSystemVoice(text: string, volume: number): void {
  try {
    if (typeof speechSynthesis === 'undefined' || !text) return;
    const u = new SpeechSynthesisUtterance(text);
    u.volume = Math.min(1, Math.max(0, volume));
    window.setTimeout(() => speechSynthesis.speak(u), 2500);
  } catch {
    // nessuna voce di sistema: resta quella registrata
  }
}

export interface LorenzoDemoData {
  items: ReadonlyMap<string, AlertItem>;
  stats: AwardStats | null;
  home: string;
}

/**
 * La finestra di Lorenzo (`#/finestra/lorenzo`): le stazioni che meritano attenzione in tempo reale, in tre viste (Terra NASA, radar del
 * fascio, plancia dei premi) con l'elenco filtrabile a lato. «Chiama» lo esegue la finestra principale, con le stesse regole del doppio
 * clic sull'elenco dei decode. Le regole (suono, voce, popup, telefono) sono nelle Impostazioni di Aurora.
 */
export function LorenzoWindow({ demo }: { demo?: LorenzoDemoData } = {}) {
  const t = useT();
  const decodes = useStation((s) => s.decodes);
  const status = useStation((s) => s.status);
  const prefs = useLorenzoPrefs((s) => s.prefs);
  const setPrefs = useLorenzoPrefs((s) => s.set);
  const wishlist = useQuery({ queryKey: ['wishlist'], queryFn: getWishlist, retry: false, refetchInterval: 60_000, enabled: !demo });
  const list = wishlist.data?.config ?? EMPTY_WISHLIST;
  const statsQ = useQuery({ queryKey: ['stats'], queryFn: getStats, retry: false, refetchInterval: 300_000, enabled: !demo });
  const stats = demo ? demo.stats : (statsQ.data?.stats ?? null);
  const visible = useVisible();

  const grids = useRef(new Map<string, string>());
  const seen = useRef(new Set<string>());
  const [items, setItems] = useState<Map<string, AlertItem>>(() => new Map());
  const [fresh, setFresh] = useState<ReadonlySet<string>>(new Set());
  const [kinds, setKinds] = useState<ReadonlySet<AlertKind>>(() => new Set(shownKinds(prefs.rules)));
  const [band, setBand] = useState('');
  const [onlyCq, setOnlyCq] = useState(false);
  const [search, setSearch] = useState('');
  const [hidden, setHidden] = useState<ReadonlySet<string>>(new Set());
  const [session, setSession] = useState<Map<AlertKind, number>>(() => new Map());
  const [selected, setSelected] = useState<string | null>(null);
  const [centers, setCenters] = useState<Map<string, Point>>(() => new Map());

  useEffect(() => setKinds(new Set(shownKinds(prefs.rules))), [prefs.rules]);
  useEffect(() => {
    document.title = 'Lorenzo';
  }, []);

  const dialHz = status?.dial_hz ?? 0;
  const mode = status?.mode ?? '';
  const myCall = status?.de_call ?? '';
  const homeGrid = demo ? demo.home : (status?.de_grid ?? '');
  const home = homeGrid ? gridCenter(homeGrid) : null;

  useEffect(() => {
    if (demo) {
      setItems(new Map(demo.items));
      return;
    }
    const newest = decodes.find((d) => d.id >= 0)?.time_ms ?? 0;
    setItems((prev) => prune(collect(prev, decodes, grids.current, { wishlist: list, dialHz, band: bandOf(dialHz), mode, myCall, now: Date.now() }), newest, prefs.keepMin * 60_000));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [decodes, list, prefs.keepMin, demo]);

  // senza locatore la stazione va sulle viste al centro del suo paese (cty.dat del motore), chiesto una volta per nominativo
  const asked = useRef(new Set<string>());
  useEffect(() => {
    if (demo) return;
    const todo = [...items.values()].filter((a) => !a.grid && !asked.current.has(a.call)).slice(0, 8);
    for (const a of todo) {
      asked.current.add(a.call);
      void getDxcc(a.call)
        .then((d) => {
          if (typeof d.lat === 'number' && typeof d.lon === 'number') setCenters((m) => new Map(m).set(a.call, { lat: d.lat ?? 0, lon: d.lon ?? 0 }));
        })
        .catch(() => undefined);
    }
  }, [items, demo]);

  const where = useMemo(() => {
    const m = new Map<string, Point>();
    for (const a of items.values()) {
      const p = (a.grid ? gridCenter(a.grid) : null) ?? centers.get(a.call);
      if (p) m.set(a.call, p);
    }
    return m;
  }, [items, centers]);

  // arrivi nuovi: le regole di ogni tipo decidono suono, voce, popup e telefono (tutto spento di fabbrica)
  useEffect(() => {
    const arrived = freshArrivals(items.values(), seen.current);
    if (arrived.length === 0) return;
    setFresh(new Set(arrived.map((a) => a.call)));
    setSession((s) => {
      const n = new Map(s);
      for (const a of arrived) for (const k of a.kinds) n.set(k, (n.get(k) ?? 0) + 1);
      return n;
    });
    if (demo) return;
    const st = ringState(status?.transmitting ?? false);
    const quiet = !st.enabled || (st.muteWhileTx && st.transmitting);
    let rang = false;
    for (const a of arrived) {
      const fire = triggered(a, prefs.rules);
      if (!fire.kind) continue;
      const name = t(kindLabel(fire.kind));
      if (!quiet && !rang && fire.voice) {
        playAlert(VOICE_ID, st.volume, { event: KIND_VOICE[fire.kind], call: a.call });
        if (prefs.sayCountry && a.country) sayWithSystemVoice(a.country, st.volume);
        rang = true;
      } else if (!quiet && !rang && fire.sound) {
        playAlert(prefs.soundId, st.volume, { call: a.call });
        rang = true;
      }
      if (fire.popup && typeof Notification !== 'undefined' && Notification.permission === 'granted') {
        try {
          new Notification(t('lor.popupTitle', { kind: name }), { body: `${a.call} · ${a.country ?? ''} · ${a.snr} dB`, tag: `lor-${a.call}` });
        } catch {
          // il sistema non mostra notifiche: resta l'elenco
        }
      }
      // sul telefono con ntfy, all'indirizzo gia' scelto per la lista dei desiderati
      if (fire.phone && /^https:\/\//.test(list.notify_url)) {
        void fetch(list.notify_url, { method: 'POST', body: phoneText(a, name), headers: { Title: 'Lorenzo' } }).catch(() => undefined);
      }
    }
    const timer = window.setTimeout(() => setFresh(new Set()), 6000);
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [items]);

  const shown = useMemo(() => filterAlerts(items.values(), { kinds, band, onlyCq, search }, hidden), [items, kinds, band, onlyCq, search, hidden]);
  const bands = useMemo(() => [...new Set([...items.values()].map((a) => a.band).filter((b): b is string => !!b))].sort(), [items]);
  const counts = useMemo(() => {
    const c = new Map<AlertKind, number>();
    for (const a of items.values()) for (const k of a.kinds) c.set(k, (c.get(k) ?? 0) + 1);
    return c;
  }, [items]);
  const anim = prefs.anim && visible;
  const canvasAnim = anim && !reducedMotion();
  const sel = selected ? (items.get(selected) ?? null) : null;

  const toggle = (k: AlertKind) =>
    setKinds((s) => {
      const n = new Set(s);
      if (n.has(k)) n.delete(k);
      else n.add(k);
      return n;
    });

  const addWanted = async (call: string) => {
    if (demo) return;
    try {
      const { config } = await getWishlist();
      if (!config.calls.includes(call)) await putWishlist({ ...config, enabled: true, calls: [...config.calls, call] });
      void wishlist.refetch();
    } catch {
      // senza permesso o senza motore: niente
    }
  };

  return (
    <div className={`lor${anim ? ' lor--anim' : ''}`}>
      <header className="lor-head">
        <span className="lor-logo" aria-hidden="true" />
        <h1 className="lor-title">{t('lor.title')}</h1>
        <span className="lor-stat">
          <b>{items.size}</b> {t('lor.stations')}
        </span>
        <span className="lor-stat lor-stat--dx">
          <b>{(session.get('dxcc') ?? 0) + (session.get('dxccBand') ?? 0)}</b> {t('lor.newDxcc')}
        </span>
        <nav className="lor-views" aria-label={t('lor.views')}>
          {VIEWS.map((v) => (
            <button key={v} type="button" className={`lor-view${prefs.view === v ? ' lor-view--on' : ''}`} aria-pressed={prefs.view === v} onClick={() => setPrefs({ view: v })}>
              {t(viewLabel(v))}
            </button>
          ))}
        </nav>
        <span className="lor-band">
          {bandOf(dialHz) ?? '—'} · {mode || '—'}
        </span>
      </header>
      <div className="lor-body">
        <section className="lor-stage">
          {prefs.view === 'earth' ? (
            <EarthView items={shown} fresh={fresh} where={where} home={home} selected={selected} colors={KIND_COLOR} animate={canvasAnim} noGridLabel={t('lor.noGrid')} onPick={setSelected} />
          ) : prefs.view === 'radar' ? (
            <RadarView items={shown} where={where} home={home} colors={KIND_COLOR} animate={canvasAnim} selected={selected} onPick={setSelected} />
          ) : (
            <BoardView
              stats={stats}
              items={shown}
              session={session}
              colors={KIND_COLOR}
              labels={{
                dxcc: 'DXCC',
                waz: 'WAZ',
                itu: 'ITU',
                grids: t('lor.b.grids'),
                qsos: t('lor.b.qsos'),
                session: t('lor.b.session'),
                bandDxcc: t('lor.b.bandDxcc'),
                stations: t('lor.stations'),
                kind: (k) => t(kindLabel(k)),
                noStats: t('lor.b.noStats'),
              }}
            />
          )}
          {sel ? <Detail item={sel} lookup={prefs.lookup && !demo} onClose={() => setSelected(null)} /> : null}
        </section>
        <aside className="lor-side">
          <div className="lor-chips" role="group">
            {ALERT_KINDS.filter((k) => prefs.rules[k].show).map((k) => (
              <button key={k} type="button" className={`lor-chip${kinds.has(k) ? ' lor-chip--on' : ''}`} style={{ '--k': KIND_COLOR[k] } as React.CSSProperties} aria-pressed={kinds.has(k)} onClick={() => toggle(k)}>
                <span className="lor-dot" />
                {t(kindLabel(k))}
                {counts.get(k) ? <span className="lor-count">{counts.get(k)}</span> : null}
              </button>
            ))}
          </div>
          <div className="lor-tools">
            <select value={band} onChange={(e) => setBand(e.target.value)} aria-label={t('lor.allBands')}>
              <option value="">{t('lor.allBands')}</option>
              {bands.map((b) => (
                <option key={b} value={b}>
                  {b}
                </option>
              ))}
            </select>
            <label className="lor-check">
              <input type="checkbox" checked={onlyCq} onChange={(e) => setOnlyCq(e.target.checked)} /> {t('lor.onlyCq')}
            </label>
            <input className="lor-search" type="search" value={search} placeholder={t('lor.search')} aria-label={t('lor.search')} onChange={(e) => setSearch(e.target.value)} />
          </div>
          <ul className="lor-list">
            {shown.length === 0 ? <li className="lor-empty">{t('lor.empty')}</li> : null}
            {shown.map((a) => {
              const code = flagCode(a.country ?? undefined);
              return (
                <li
                  key={a.call}
                  className={`lor-card${fresh.has(a.call) ? ' lor-card--new' : ''}${RARE.has(a.top) ? ' lor-card--rare' : ''}${a.call === selected ? ' lor-card--sel' : ''}`}
                  style={{ '--k': KIND_COLOR[a.top] } as React.CSSProperties}
                  onClick={() => setSelected(a.call)}
                  onDoubleClick={() => requestReply(a.decodeId)}
                >
                  <span className="lor-flag">{code ? <span className={`fi fi-${code}`} aria-hidden="true" /> : null}</span>
                  <span className="lor-main">
                    <span className="lor-call">{a.call}</span>
                    <span className="lor-country">
                      {a.country ?? '—'}
                      {a.grid ? ` · ${a.grid}` : ''}
                    </span>
                    <span className="lor-kinds">
                      {a.kinds.map((k) => (
                        <span key={k} className="lor-tag" style={{ '--k': KIND_COLOR[k] } as React.CSSProperties}>
                          {t(kindLabel(k))}
                        </span>
                      ))}
                      {a.lotw ? (
                        <span className="lor-tag lor-tag--lotw" title={t('tip.lor.lotw', { date: a.lotw })}>
                          {t('lor.lotw')}
                        </span>
                      ) : null}
                    </span>
                  </span>
                  <span className="lor-data">
                    <span className="lor-snr">{a.snr > 0 ? `+${a.snr}` : a.snr} dB</span>
                    <span>{utcTime(a.timeMs)}</span>
                    <span>
                      {a.band ?? '—'} {a.mode}
                    </span>
                    <span>{(a.freqHz / 1000).toFixed(1)} kHz</span>
                  </span>
                  <span className="lor-actions">
                    <button type="button" className="lor-btn lor-btn--go" title={t('tip.lor.reply')} onClick={(e) => { e.stopPropagation(); requestReply(a.decodeId); }}>
                      {t('lor.reply')}
                    </button>
                    {!a.kinds.includes('wanted') ? (
                      <button type="button" className="lor-btn" title={t('tip.lor.wanted')} onClick={(e) => { e.stopPropagation(); void addWanted(a.call); }}>
                        ★
                      </button>
                    ) : null}
                    <button type="button" className="lor-btn" title={t('lor.hide')} aria-label={t('lor.hide')} onClick={(e) => { e.stopPropagation(); setHidden((h) => new Set([...h, a.call])); }}>
                      ×
                    </button>
                  </span>
                </li>
              );
            })}
          </ul>
        </aside>
      </div>
    </div>
  );
}

/** La scheda della stazione scelta: dati del decode e, con la ricerca accesa, nome, citta' e QSL dalle ricerche online di Aurora. */
function Detail({ item, lookup, onClose }: { item: AlertItem; lookup: boolean; onClose(): void }) {
  const t = useT();
  const info = useQuery({ queryKey: ['callsign', item.call], queryFn: () => getCallsign(item.call), enabled: lookup, retry: false, staleTime: 3_600_000 });
  const p = info.data?.person ?? null;
  const yes = (v: boolean | null | undefined) => (v === true ? '✓' : v === false ? '—' : '?');
  return (
    <div className="lor-detail" style={{ '--k': KIND_COLOR[item.top] } as React.CSSProperties}>
      <button type="button" className="lor-detail-x" aria-label={t('lor.close')} onClick={onClose}>
        ×
      </button>
      <span className="lor-call">{item.call}</span>
      {p ? <span className="lor-detail-name">{[p.fname, p.name].filter(Boolean).join(' ')}</span> : null}
      <span className="lor-country">{[p?.city, p?.state, item.country].filter(Boolean).join(' · ') || '—'}</span>
      <span className="lor-detail-row">
        {item.grid ?? '—'} · {item.continent ?? '—'} · {item.snr} dB
      </span>
      <span className="lor-detail-row">{item.lastQso ? t('lor.lastQso', { date: item.lastQso }) : t('lor.neverQso')}</span>
      {p ? (
        <span className="lor-detail-row">
          LoTW {yes(p.lotw)} · eQSL {yes(p.eqsl)}
          {p.qsl_via ? ` · via ${p.qsl_via}` : ''}
        </span>
      ) : null}
      {lookup && info.data?.lookup === 'off' ? <span className="lor-detail-note">{t('lor.lookupOff')}</span> : null}
      {p ? <span className="lor-detail-note">{p.source}</span> : null}
      <button type="button" className="lor-btn lor-btn--go" title={t('tip.lor.reply')} onClick={() => requestReply(item.decodeId)}>
        {t('lor.reply')}
      </button>
    </div>
  );
}
