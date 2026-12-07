import { keepPreviousData, useQuery, useQueryClient } from '@tanstack/react-query';
import { useDeferredValue, useMemo, useState } from 'react';
import { ApiError, markQsl, searchQsl, type LogQso, type QslFlag, type QslSearchFilter, type QslServiceKey, type QslStateFilter } from '../api/client';
import { askConfirm } from '../components/ConfirmHost';
import { DetachButton } from '../components/DetachButton';
import { DetachedNote } from '../components/DetachedNote';
import { useGroups } from '../lib/detached';
import { useT } from '../i18n';
import { BAND_NAMES } from '../lib/format';
import { coreQslDate, flagClass, QSL_SERVICES, QSL_VIAS, servicesOf, shownQslDate } from '../lib/qslServices';
import { toast } from '../lib/toast';
import { LotwDownloadPanel } from '../settings/LotwDownloadTab';

type Tab = 'search' | 'cards' | 'lotw';
type Side = 'sent' | 'rcvd';

const NO_FILTER: QslSearchFilter = { service: 'qsl', sent: '', rcvd: '', from: '', to: '', band: '', mode: '', call: '' };

const SERVICE_KEY = 'aurora.qsl.service';

/** Il servizio con cui si apre «Cerca e segna»: l'ultimo usato, altrimenti (primo avvio o valore non valido) LoTW. */
export function savedService(): QslServiceKey {
  try {
    const v = localStorage.getItem(SERVICE_KEY);
    const known = QSL_SERVICES.find((s) => s.key === v);
    if (known) return known.key;
  } catch {
    /* archivio non disponibile: si usa LoTW */
  }
  return 'lotw';
}

function saveService(service: QslServiceKey): void {
  try {
    localStorage.setItem(SERVICE_KEY, service);
  } catch {
    /* archivio non disponibile: la scelta vale solo per questa apertura */
  }
}

/** Gli stati che si possono scrivere su un lato: «in coda» vale solo per l'invio (ADIF). */
export function flagsFor(side: Side): QslFlag[] {
  return side === 'sent' ? ['Y', 'N', 'R', 'Q', 'I', ''] : ['Y', 'N', 'R', 'I', ''];
}

/** Oggi (UTC) come `AAAA-MM-GG`. */
function todayIso(): string {
  return new Date().toISOString().slice(0, 10);
}

/** Il testo di uno stato. */
function useFlagLabel() {
  const t = useT();
  return (v: QslFlag | QslStateFilter): string => {
    switch (v) {
      case 'Y':
        return t('exp.qsl.yes');
      case 'N':
        return t('exp.qsl.no');
      case 'R':
        return t('exp.qsl.req');
      case 'Q':
        return t('exp.qsl.queued');
      case 'I':
        return t('exp.qsl.ignore');
      case 'none':
        return t('qslm.f.none');
      case 'noty':
        return t('qslm.f.noty');
      default:
        return '—';
    }
  };
}

/** Il messaggio di un errore dell'API. */
function errText(e: unknown, t: ReturnType<typeof useT>): string {
  if (e instanceof ApiError) return e.code === 'local_only' ? t('ens.err.local') : (e.detail ?? e.code);
  return t('qslm.err');
}

/** La tabella dei QSO trovati, con la colonna di spunta e lo stato del servizio scelto. */
function QsoTable({ rows, service, selected, onToggle, onToggleAll, label }: { rows: LogQso[]; service: QslServiceKey; selected: Set<number>; onToggle(id: number): void; onToggleAll(on: boolean): void; label: string }) {
  const t = useT();
  const info = QSL_SERVICES.find((s) => s.key === service) ?? QSL_SERVICES[0];
  const allOn = rows.length > 0 && rows.every((q) => selected.has(q.id));
  const via = (v: string) => ((QSL_VIAS as readonly string[]).includes(v) ? t(`exp.qsl.via.${v as (typeof QSL_VIAS)[number]}`) : v);
  return (
    <div className="export-table-wrap qslm-table-wrap">
      <table className="export-table qslm-table" aria-label={label}>
        <thead>
          <tr>
            <th className="export-check">
              <input type="checkbox" aria-label={t('qslm.selShown')} checked={allOn} onChange={(e) => onToggleAll(e.target.checked)} />
            </th>
            <th>{t('exp.col.date')}</th>
            <th>{t('qslm.col.time')}</th>
            <th>{t('qslm.col.call')}</th>
            <th>{t('exp.band')}</th>
            <th>{t('exp.mode')}</th>
            <th>{t('exp.qsl.sent')}</th>
            {info?.hasRcvd ? <th>{t('exp.qsl.rcvd')}</th> : null}
            {info?.hasVia ? <th>{t('exp.qsl.viaSent')}</th> : null}
            {info?.hasVia ? <th>{t('exp.qsl.viaRcvd')}</th> : null}
            <th>{t('exp.qsl.dateSent')}</th>
            {info?.hasRcvd ? <th>{t('exp.qsl.dateRcvd')}</th> : null}
          </tr>
        </thead>
        <tbody>
          {rows.map((q) => {
            const s = servicesOf(q).find((x) => x.service === service);
            const on = selected.has(q.id);
            return (
              <tr key={q.id} className={on ? 'export-row export-row--on' : 'export-row'} onClick={() => onToggle(q.id)}>
                <td className="export-check">
                  <input type="checkbox" aria-label={`${q.call} ${q.date} ${q.band} ${q.mode}`} checked={on} onClick={(e) => e.stopPropagation()} onChange={() => onToggle(q.id)} />
                </td>
                <td className="data">{q.date}</td>
                <td className="data">{q.time.slice(0, 5)}</td>
                <td className="data export-call">{q.call}</td>
                <td className="data">{q.band}</td>
                <td className="data">{q.mode}</td>
                <td className="data">{s?.sent ? <span className={flagClass(s.sent)}>{s.sent}</span> : null}</td>
                {info?.hasRcvd ? <td className="data">{s?.rcvd ? <span className={flagClass(s.rcvd)}>{s.rcvd}</span> : null}</td> : null}
                {info?.hasVia ? <td className="data">{via(s?.sent_via ?? '')}</td> : null}
                {info?.hasVia ? <td className="data">{via(s?.rcvd_via ?? '')}</td> : null}
                <td className="data">{shownQslDate(s?.sent_date ?? '')}</td>
                {info?.hasRcvd ? <td className="data">{shownQslDate(s?.rcvd_date ?? '')}</td> : null}
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

/** Data facoltativa (spunta + giorno) e via (solo carta) per un cambio. */
function DateVia({ withDate, setWithDate, date, setDate, via, setVia, hasVia }: { withDate: boolean; setWithDate(v: boolean): void; date: string; setDate(v: string): void; via: string; setVia(v: string): void; hasVia: boolean }) {
  const t = useT();
  return (
    <>
      <label className="map-select">
        <input type="checkbox" checked={withDate} onChange={(e) => setWithDate(e.target.checked)} />
        {t('exp.qsl.useDate')}
        <input type="date" aria-label={t('qslm.date')} value={date} disabled={!withDate} onChange={(e) => setDate(e.target.value || todayIso())} />
      </label>
      {hasVia ? (
        <label className="map-select">
          {t('qslm.via')}
          <select value={via} onChange={(e) => setVia(e.target.value)}>
            <option value="">{t('qslm.viaKeep')}</option>
            {QSL_VIAS.map((v) => (
              <option key={v} value={v}>
                {t(`exp.qsl.via.${v}`)}
              </option>
            ))}
          </select>
        </label>
      ) : null}
    </>
  );
}

/** Ricerca per servizio e stato, e cambio a gruppi sui QSO scelti. */
function SearchTab() {
  const t = useT();
  const flagLabel = useFlagLabel();
  const client = useQueryClient();
  const [filter, setFilter] = useState<QslSearchFilter>(() => ({ ...NO_FILTER, service: savedService() }));
  const query = useDeferredValue(filter);
  const found = useQuery({ queryKey: ['qsl-search', query], queryFn: () => searchQsl(query), placeholderData: keepPreviousData, retry: false, refetchOnWindowFocus: false });
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [side, setSide] = useState<Side>('sent');
  const [withDate, setWithDate] = useState(true);
  const [date, setDate] = useState(todayIso);
  const [via, setVia] = useState('');
  const [busy, setBusy] = useState(false);
  const info = QSL_SERVICES.find((s) => s.key === filter.service) ?? QSL_SERVICES[0];
  const rows = found.data?.qsos ?? [];
  const ids = found.data?.ids ?? [];
  const total = found.data?.total ?? 0;
  const set = (patch: Partial<QslSearchFilter>) => {
    setFilter((f) => ({ ...f, ...patch }));
    setSelected(new Set());
  };
  const changeService = (service: QslServiceKey) => {
    const svc = QSL_SERVICES.find((s) => s.key === service);
    saveService(service);
    set({ service, rcvd: svc?.hasRcvd ? filter.rcvd : '' });
    if (!svc?.hasRcvd) setSide('sent');
    if (!svc?.hasVia) setVia('');
  };
  const toggle = (id: number) =>
    setSelected((s) => {
      const n = new Set(s);
      if (n.has(id)) n.delete(id);
      else n.add(id);
      return n;
    });
  const toggleShown = (on: boolean) =>
    setSelected((s) => {
      const n = new Set(s);
      for (const q of rows) {
        if (on) n.add(q.id);
        else n.delete(q.id);
      }
      return n;
    });
  const apply = async (flag: QslFlag) => {
    if (selected.size === 0) return;
    const what = t('qslm.confirm', { n: selected.size, svc: info?.name ?? '', side: t(side === 'sent' ? 'exp.qsl.sent' : 'exp.qsl.rcvd'), flag: flagLabel(flag) });
    if (!(await askConfirm(what))) return;
    setBusy(true);
    try {
      const changed = await markQsl({ service: filter.service, side, flag, date: withDate ? coreQslDate(date) : '', via: info?.hasVia ? via : '', ids: [...selected] });
      toast(t('qslm.done', { n: changed }));
      setSelected(new Set());
      await client.invalidateQueries({ queryKey: ['qsl-search'] });
      void client.invalidateQueries({ queryKey: ['log-qsos'] });
    } catch (e) {
      toast(errText(e, t), 'error');
    } finally {
      setBusy(false);
    }
  };
  const stateSelect = (which: 'sent' | 'rcvd', label: string, disabled: boolean) => (
    <label className="map-select">
      {label}
      <select value={filter[which]} disabled={disabled} onChange={(e) => set({ [which]: e.target.value as QslStateFilter })}>
        <option value="">{t('exp.anyMode')}</option>
        {(['Y', 'noty', 'N', 'none', 'R', ...(which === 'sent' ? (['Q'] as const) : []), 'I'] as QslStateFilter[]).map((v) => (
          <option key={v} value={v}>
            {flagLabel(v)}
          </option>
        ))}
      </select>
    </label>
  );
  const filtered = JSON.stringify({ ...filter, service: 'qsl' }) !== JSON.stringify(NO_FILTER);
  return (
    <>
      <div className="export-bar" role="search" aria-label={t('qslm.searchLabel')}>
        <label className="map-select">
          {t('exp.qsl.service')}
          <select value={filter.service} onChange={(e) => changeService(e.target.value as QslServiceKey)} data-testid="qslm-service">
            {QSL_SERVICES.map((s) => (
              <option key={s.key} value={s.key}>
                {s.name}
              </option>
            ))}
          </select>
        </label>
        {stateSelect('sent', t('exp.qsl.sent'), false)}
        {stateSelect('rcvd', t('exp.qsl.rcvd'), !info?.hasRcvd)}
        <label className="map-select">
          {t('exp.from')}
          <input type="date" value={filter.from} max={filter.to || undefined} onChange={(e) => set({ from: e.target.value })} />
        </label>
        <label className="map-select">
          {t('exp.to')}
          <input type="date" value={filter.to} min={filter.from || undefined} onChange={(e) => set({ to: e.target.value })} />
        </label>
        <label className="map-select">
          {t('exp.band')}
          <select value={filter.band} onChange={(e) => set({ band: e.target.value })}>
            <option value="">{t('exp.any')}</option>
            {BAND_NAMES.map((b) => (
              <option key={b} value={b}>
                {b}
              </option>
            ))}
          </select>
        </label>
        <label className="map-select">
          {t('exp.mode')}
          <input type="text" className="qslm-short" value={filter.mode} spellCheck={false} onChange={(e) => set({ mode: e.target.value.toUpperCase() })} />
        </label>
        <input type="search" aria-label={t('qslm.call')} placeholder={t('qslm.call')} value={filter.call} spellCheck={false} onChange={(e) => set({ call: e.target.value })} />
        {filtered ? (
          <button type="button" className="glass" onClick={() => set({ ...NO_FILTER, service: filter.service })}>
            {t('exp.clear')}
          </button>
        ) : null}
      </div>

      <div className="export-actions">
        <button type="button" className="glass" disabled={total === 0} onClick={() => setSelected(new Set(ids))} data-testid="qslm-all">
          {t('qslm.selAll', { n: total })}
        </button>
        <button type="button" className="glass" disabled={selected.size === 0} onClick={() => setSelected(new Set())}>
          {t('exp.none')}
        </button>
        <span className="muted export-count" role="status" data-testid="qslm-count">
          {t('qslm.count', { selected: selected.size, total })}
          {total > rows.length ? ` · ${t('qslm.shown', { n: rows.length })}` : ''}
        </span>
      </div>

      <fieldset className="qslm-actions" disabled={busy || selected.size === 0}>
        <legend>{t('qslm.actions', { svc: info?.name ?? '' })}</legend>
        <label className="map-select">
          {t('qslm.side')}
          <select value={side} onChange={(e) => setSide(e.target.value as Side)} data-testid="qslm-side">
            <option value="sent">{t('exp.qsl.sent')}</option>
            {info?.hasRcvd ? <option value="rcvd">{t('exp.qsl.rcvd')}</option> : null}
          </select>
        </label>
        <DateVia withDate={withDate} setWithDate={setWithDate} date={date} setDate={setDate} via={via} setVia={setVia} hasVia={!!info?.hasVia} />
        <span className="qslm-buttons" role="group" aria-label={t('qslm.markAs')}>
          {flagsFor(side).map((f) => (
            <button key={f || 'none'} type="button" className={f === 'Y' ? 'glass glass--on' : 'glass'} onClick={() => void apply(f)} data-testid={`qslm-mark-${f || 'none'}`}>
              {f ? flagLabel(f) : t('qslm.clearFlag')}
            </button>
          ))}
        </span>
      </fieldset>

      {found.isError ? <p className="notice">{errText(found.error, t)}</p> : null}
      {found.isPending ? <p className="muted">{t('exp.loading')}</p> : null}
      {found.data && total === 0 ? <p className="muted">{t('exp.noMatch')}</p> : null}
      {rows.length > 0 ? <QsoTable rows={rows} service={filter.service} selected={selected} onToggle={toggle} onToggleAll={toggleShown} label={t('qslm.found')} /> : null}
    </>
  );
}

/** Registrazione delle cartoline: nominativo (anche parziale), spunta dei QSO confermati, data e via, salva. */
function CardsTab() {
  const t = useT();
  const client = useQueryClient();
  const [call, setCall] = useState('');
  const term = useDeferredValue(call.trim().toUpperCase());
  const filter: QslSearchFilter = useMemo(() => ({ ...NO_FILTER, call: term }), [term]);
  const found = useQuery({ queryKey: ['qsl-search', filter], queryFn: () => searchQsl(filter), enabled: term.length >= 2, retry: false, refetchOnWindowFocus: false });
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [side, setSide] = useState<Side>('rcvd');
  const [withDate, setWithDate] = useState(true);
  const [date, setDate] = useState(todayIso);
  const [via, setVia] = useState('B');
  const [busy, setBusy] = useState(false);
  const rows = term.length >= 2 ? (found.data?.qsos ?? []) : [];
  const toggle = (id: number) =>
    setSelected((s) => {
      const n = new Set(s);
      if (n.has(id)) n.delete(id);
      else n.add(id);
      return n;
    });
  const save = async () => {
    if (selected.size === 0) return;
    setBusy(true);
    try {
      const changed = await markQsl({ service: 'qsl', side, flag: 'Y', date: withDate ? coreQslDate(date) : '', via, ids: [...selected] });
      toast(t('qslm.done', { n: changed }));
      setSelected(new Set());
      await client.invalidateQueries({ queryKey: ['qsl-search'] });
      void client.invalidateQueries({ queryKey: ['log-qsos'] });
    } catch (e) {
      toast(errText(e, t), 'error');
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <p className="muted">{t('qslm.cardsHelp')}</p>
      <div className="export-bar">
        <input
          type="search"
          aria-label={t('qslm.call')}
          placeholder={t('qslm.call')}
          value={call}
          spellCheck={false}
          onChange={(e) => {
            setCall(e.target.value);
            setSelected(new Set());
          }}
          data-testid="qslm-card-call"
        />
        <label className="map-select">
          {t('qslm.side')}
          <select value={side} onChange={(e) => setSide(e.target.value as Side)}>
            <option value="rcvd">{t('exp.qsl.rcvd')}</option>
            <option value="sent">{t('exp.qsl.sent')}</option>
          </select>
        </label>
        <DateVia withDate={withDate} setWithDate={setWithDate} date={date} setDate={setDate} via={via} setVia={setVia} hasVia />
        <button type="button" className="glass glass--on" disabled={busy || selected.size === 0} onClick={() => void save()} data-testid="qslm-card-save">
          {t('qslm.cardSave', { n: selected.size })}
        </button>
      </div>
      {term.length >= 2 && found.data && found.data.total === 0 ? <p className="muted">{t('exp.noMatch')}</p> : null}
      {found.isError ? <p className="notice">{errText(found.error, t)}</p> : null}
      {rows.length > 0 ? (
        <QsoTable
          rows={rows}
          service="qsl"
          selected={selected}
          onToggle={toggle}
          onToggleAll={(on) => setSelected(on ? new Set(rows.map((q) => q.id)) : new Set())}
          label={t('qslm.cardQsos')}
        />
      ) : null}
    </>
  );
}

/** QSL Manager (menu Log › QSL, solo sul PC): ricerca e cambio a gruppi, cartoline per nominativo, scarico da LoTW. */
/** Con `solo` sta in una finestra a parte (secondo schermo); nella finestra principale resta una nota. */
export function QslManagerPage({ solo = false }: { solo?: boolean } = {}) {
  const groups = useGroups();
  const elsewhere = groups.some((g) => g.open && g.items.includes('qsl'));
  if (elsewhere && !solo) return <DetachedNote item="qsl" />;
  return <QslManagerBody solo={solo} />;
}

function QslManagerBody({ solo }: { solo: boolean }) {
  const t = useT();
  const [tab, setTab] = useState<Tab>('search');
  const tabs: { id: Tab; label: string }[] = [
    { id: 'search', label: t('qslm.tab.search') },
    { id: 'cards', label: t('qslm.tab.cards') },
    { id: 'lotw', label: t('qslm.tab.lotw') },
  ];
  const onKey = (e: React.KeyboardEvent, i: number) => {
    if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return;
    const next = tabs[(i + (e.key === 'ArrowRight' ? 1 : tabs.length - 1)) % tabs.length];
    if (!next) return;
    setTab(next.id);
    document.getElementById(`qslm-tab-${next.id}`)?.focus();
  };
  return (
    <div className="export-page qslm-page">
      <div className="export-head">
        <h1 className="page-title">{t('qslm.title')}</h1>
        {solo ? null : (
          <>
            <a className="glass export-back" href="#/esporta">
              {t('qslm.backLog')}
            </a>
            <DetachButton item="qsl" />
          </>
        )}
      </div>
      <p className="muted export-help">{t('qslm.help')}</p>
      <div className="qslm-tabs" role="tablist" aria-label={t('qslm.title')}>
        {tabs.map((x, i) => (
          <button
            key={x.id}
            id={`qslm-tab-${x.id}`}
            type="button"
            role="tab"
            aria-selected={tab === x.id}
            aria-controls="qslm-panel"
            tabIndex={tab === x.id ? 0 : -1}
            className={tab === x.id ? 'glass glass--on' : 'glass'}
            onClick={() => setTab(x.id)}
            onKeyDown={(e) => onKey(e, i)}
          >
            {x.label}
          </button>
        ))}
      </div>
      <div id="qslm-panel" role="tabpanel" aria-labelledby={`qslm-tab-${tab}`}>
        {tab === 'search' ? <SearchTab /> : null}
        {tab === 'cards' ? <CardsTab /> : null}
        {tab === 'lotw' ? (
          <div className="qslm-lotw">
            <LotwDownloadPanel />
            <p className="muted">
              <a href="#/impostazioni/lotw">{t('qslm.lotwSettings')}</a>
            </p>
          </div>
        ) : null}
      </div>
    </div>
  );
}
