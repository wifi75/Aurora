import { useEffect, useState } from 'react';
import { putSstv, type SstvSnapshot } from '../../api/client';
import { useT } from '../../i18n';

/**
 * Squelch della ricezione analogica: la soglia (0-100, 0 = spento) sotto la quale nessuna immagine parte da sola, con il livello
 * del segnale misurato adesso sulla stessa scala (0 solo rumore, 100 = 20 dB sopra il rumore). Si salva quando si lascia il cursore.
 */
export function SstvSquelch({ snap, onChanged }: { snap: SstvSnapshot; onChanged: () => void }) {
  const t = useT();
  const saved = Math.round(snap.settings.squelch ?? 0);
  const [draft, setDraft] = useState(saved);
  useEffect(() => setDraft(saved), [saved]);
  const commit = () => {
    const v = Math.min(100, Math.max(0, Math.round(draft)));
    if (v !== saved) void putSstv({ ...snap.settings, squelch: v }).then(onChanged, onChanged);
  };
  const signal = Math.round(snap.rx.signal ?? 0);
  const open = draft === 0 || signal >= draft;
  return (
    <div className="sstv-sql" title={t('sstv.sql.tip')}>
      <label className="sstv-slider">
        <span>
          {t('sstv.sql.label')} <b>{draft === 0 ? t('sstv.sql.off') : draft}</b>
        </span>
        <input
          type="range"
          min={0}
          max={100}
          step={1}
          value={draft}
          aria-label={t('sstv.sql.label')}
          onChange={(e) => setDraft(Number(e.target.value))}
          onPointerUp={commit}
          onKeyUp={commit}
          onBlur={commit}
        />
      </label>
      <div className="sstv-sql-signal">
        <em>{t('sstv.sql.signal')}</em>
        <span className="sstv-meter sstv-sql-meter">
          <span style={{ width: `${snap.rx.listening ? signal : 0}%` }} />
          {draft > 0 ? <i className="sstv-sql-mark" style={{ left: `${draft}%` }} aria-hidden="true" /> : null}
        </span>
        <b className={open ? 'sstv-sql-open' : 'sstv-sql-closed'}>{snap.rx.listening ? signal : '—'}</b>
      </div>
    </div>
  );
}
