import { useEffect, useRef, useState } from 'react';
import { useT } from '../i18n';
import { columnsOf, QSL_COLUMN_GROUPS, readQslColumns, saveQslColumns, withColumns, type QslColumn } from '../lib/logColumns';
import { serviceName } from '../lib/qslServices';
import type { QslServiceKey } from '../api/client';

/** Le colonne di conferma scelte (ricordate), con le etichette brevi («LoTW TX») e i titoli lunghi. */
export function useQslColumns(store: Storage | null) {
  const t = useT();
  const [cols, setCols] = useState<QslColumn[]>(() => readQslColumns(store));
  const set = (next: QslColumn[]) => {
    setCols(next);
    saveQslColumns(store, next);
  };
  const parts = (c: QslColumn) => c.split('.') as [QslServiceKey, 'sent' | 'rcvd'];
  const label = (c: QslColumn) => {
    const [svc, side] = parts(c);
    return t(side === 'sent' ? 'exp.qslcol.tx' : 'exp.qslcol.rx', { svc: serviceName(svc) });
  };
  const title = (c: QslColumn) => {
    const [svc, side] = parts(c);
    return t(side === 'sent' ? 'exp.qsl.sentOf' : 'exp.qsl.rcvdOf', { svc: serviceName(svc) });
  };
  return { cols, set, label, title };
}

/** Il menu «Colonne»: caselle per servizio, raggruppate, con «Tutte» e «Nessuna» per gruppo. Esc o clic fuori lo chiudono. */
export function QslColumnPicker({ cols, onChange }: { cols: QslColumn[]; onChange(next: QslColumn[]): void }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLSpanElement | null>(null);
  const button = useRef<HTMLButtonElement | null>(null);
  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => {
      if (box.current && !box.current.contains(e.target as Node)) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setOpen(false);
        button.current?.focus();
      }
    };
    document.addEventListener('mousedown', away);
    document.addEventListener('keydown', esc);
    return () => {
      document.removeEventListener('mousedown', away);
      document.removeEventListener('keydown', esc);
    };
  }, [open]);
  const groupName = (id: string) => (id === 'qsl' ? t('exp.qslcol.paper') : id === 'upload' ? t('exp.qslcol.upload') : serviceName(id as QslServiceKey));
  const sideName = (c: QslColumn) => t(c.endsWith('.sent') ? 'exp.qsl.sent' : 'exp.qsl.rcvd');
  return (
    <span className="qslcol-picker" ref={box}>
      <button ref={button} type="button" className="glass" aria-haspopup="true" aria-expanded={open} title={t('tip.exp.qslcol')} onClick={() => setOpen((o) => !o)} data-testid="qslcol-btn">
        {t('exp.qslcol.btn', { n: cols.length })}
      </button>
      {open ? (
        <div className="qslcol-menu" role="group" aria-label={t('exp.qslcol.btn', { n: cols.length })}>
          {QSL_COLUMN_GROUPS.map((g) => {
            const list = g.services.flatMap(columnsOf);
            return (
              <fieldset key={g.id} className="qslcol-group">
                <legend>{groupName(g.id)}</legend>
                <span className="qslcol-all">
                  <button type="button" className="glass qslcol-mini" onClick={() => onChange(withColumns(cols, list, true))}>
                    {t('exp.qslcol.all')}
                  </button>
                  <button type="button" className="glass qslcol-mini" onClick={() => onChange(withColumns(cols, list, false))}>
                    {t('exp.qslcol.none')}
                  </button>
                </span>
                {list.map((c) => {
                  const svc = c.split('.')[0] as QslServiceKey;
                  return (
                    <label key={c} className="qslcol-item">
                      <input type="checkbox" checked={cols.includes(c)} onChange={(e) => onChange(withColumns(cols, [c], e.target.checked))} />
                      {g.services.length > 1 ? `${serviceName(svc)} · ` : ''}
                      {sideName(c)}
                    </label>
                  );
                })}
              </fieldset>
            );
          })}
        </div>
      ) : null}
    </span>
  );
}
