import { useState, useSyncExternalStore } from 'react';
import { useT } from '../../i18n';
import { saveText } from '../../lib/foxLog';
import { NAVTEX_FREQS_KHZ, NO_FILTER, clearNavtex, getNavtex, header, isMandatory, isVisible, onNavtex, subjectKey, toText, type NavtexFilter } from '../../lib/navtex';
import '../../styles/navtex.css';

const FILTER_KEY = 'aurora.navtex.filter';

function loadFilter(): NavtexFilter {
  try {
    const v = JSON.parse(localStorage.getItem(FILTER_KEY) ?? 'null') as Partial<NavtexFilter> | null;
    return { hiddenStations: Array.isArray(v?.hiddenStations) ? v.hiddenStations : [], hiddenSubjects: Array.isArray(v?.hiddenSubjects) ? v.hiddenSubjects : [] };
  } catch {
    return NO_FILTER;
  }
}

/** NAVTEX (solo ricezione): l'elenco dei messaggi ricevuti con il filtro per stazione e tipo, al posto della finestra di trasmissione. */
export function NavtexPanel() {
  const t = useT();
  const list = useSyncExternalStore(onNavtex, getNavtex);
  const [filter, setFilter] = useState<NavtexFilter>(loadFilter);
  const change = (f: NavtexFilter) => {
    setFilter(f);
    try {
      localStorage.setItem(FILTER_KEY, JSON.stringify(f));
    } catch {
      // il filtro resta per questa sessione
    }
  };
  const toggle = (field: keyof NavtexFilter, v: string) => {
    const cur = filter[field];
    change({ ...filter, [field]: cur.includes(v) ? cur.filter((x) => x !== v) : [...cur, v] });
  };
  const stations = [...new Set(list.map((m) => m.station))].sort();
  const subjects = [...new Set(list.map((m) => m.subject))].sort();
  const shown = list.filter((m) => isVisible(m, filter)).reverse();
  return (
    <section className="navtex" aria-label={t('navtex.title')}>
      <div className="navtex-head">
        <b>{t('navtex.title')}</b>
        <span className="navtex-freqs">{t('navtex.freqs', { list: NAVTEX_FREQS_KHZ.map((f) => `${String(f).replace('.', ',')} kHz`).join(' · ') })}</span>
        <button type="button" disabled={list.length === 0} onClick={() => saveText(`navtex-${new Date().toISOString().slice(0, 16).replace(/[:T-]/g, '')}.txt`, toText(list))}>
          {t('navtex.save')}
        </button>
        <button type="button" disabled={list.length === 0} onClick={() => clearNavtex()}>
          {t('digi.rx.clear')}
        </button>
      </div>
      {stations.length > 0 ? (
        <div className="navtex-filter" title={t('navtex.filterTip')}>
          <span>{t('navtex.stations')}</span>
          {stations.map((s) => (
            <label key={s}>
              <input type="checkbox" checked={!filter.hiddenStations.includes(s)} onChange={() => toggle('hiddenStations', s)} />
              {s}
            </label>
          ))}
          <span>{t('navtex.subjects')}</span>
          {subjects.map((s) => {
            const locked = isMandatory({ subject: s, number: 1 });
            return (
              <label key={s} title={locked ? t('navtex.locked') : t(subjectKey(s))}>
                <input type="checkbox" checked={locked || !filter.hiddenSubjects.includes(s)} disabled={locked} onChange={() => toggle('hiddenSubjects', s)} />
                {s}
              </label>
            );
          })}
        </div>
      ) : null}
      {shown.length === 0 ? (
        <p className="navtex-empty">{t('navtex.empty')}</p>
      ) : (
        <ul className="navtex-list">
          {shown.map((m) => (
            <li key={`${m.time_ms}-${header(m)}`} className={isMandatory(m) ? 'navtex-msg navtex-msg--important' : 'navtex-msg'}>
              <div className="navtex-meta">
                <span>{new Date(m.time_ms).toISOString().slice(11, 16)} UTC</span>
                <b>{header(m)}</b>
                <span>{t('navtex.station', { id: m.station })}</span>
                <span>{t(subjectKey(m.subject))}</span>
                <span>{m.number === 0 ? t('navtex.urgent') : `#${String(m.number).padStart(2, '0')}`}</span>
                {m.complete ? null : <span className="navtex-incomplete">{t('navtex.incomplete')}</span>}
              </div>
              <pre className="navtex-text">{m.text}</pre>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
