import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useT } from '../../../i18n';
import { DEFAULT_ENTRY_FIELDS, ENTRY_FIELDS, toggleEntryField, type EntryFieldId } from '../../../lib/entryFields';

interface Props {
  selected: readonly EntryFieldId[];
  onChange(next: EntryFieldId[]): void;
}

/** Il pulsante «Campi» nella barra di «Inserisci QSO»: un menu a spunte per scegliere quali campi extra mostrare sotto la riga principale. */
export function EntryFieldsMenu({ selected, onChange }: Props) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState({ top: 0, right: 0 });
  const root = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const away = (e: Event) => {
      const inside = root.current?.contains(e.target as Node) || menu.current?.contains(e.target as Node);
      if (!inside) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    const close = () => setOpen(false);
    document.addEventListener('pointerdown', away);
    document.addEventListener('keydown', esc);
    window.addEventListener('resize', close);
    return () => {
      document.removeEventListener('pointerdown', away);
      document.removeEventListener('keydown', esc);
      window.removeEventListener('resize', close);
    };
  }, [open]);

  const isDefault = selected.length === DEFAULT_ENTRY_FIELDS.length && DEFAULT_ENTRY_FIELDS.every((id) => selected.includes(id));

  return (
    <>
      <button
        type="button"
        ref={root}
        className="ssbc-fieldsbtn"
        tabIndex={-1}
        aria-haspopup="true"
        aria-expanded={open}
        title={t('ssbc.f.menuTip')}
        onClick={(e) => {
          // il menu e' fisso rispetto alla finestra: il riquadro ha il bordo che taglia (overflow nascosto)
          // lo zoom della pagina (Aspetto > Dimensione) scala anche le coordinate fisse: si divide per il rapporto misurato
          const r = e.currentTarget.getBoundingClientRect();
          const k = e.currentTarget.offsetWidth > 0 ? r.width / e.currentTarget.offsetWidth : 1;
          setPos({ top: (r.bottom + 4) / k, right: Math.max(4, window.innerWidth - r.right) / k });
          setOpen(!open);
        }}
      >
        <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
          <circle cx="12" cy="12" r="3" />
          <path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" />
        </svg>
        <span>{t('ssbc.f.menu')}</span>
      </button>
      {open
        ? createPortal(
            // fuori dal riquadro, come il menu a spunte dei filtri (MultiPick)
            <div className="ssbc-fieldsmenu" role="group" aria-label={t('ssbc.f.menuTip')} ref={menu} style={{ top: pos.top, right: pos.right }}>
              {ENTRY_FIELDS.map((f) => (
                <label key={f.id} className="ssbc-fieldsmenu-item">
                  <input type="checkbox" checked={selected.includes(f.id)} onChange={(e) => onChange(toggleEntryField(selected, f.id, e.target.checked))} />
                  <span>{t(f.label)}</span>
                  {f.readOnly ? <small>{t('ssbc.f.auto')}</small> : null}
                </label>
              ))}
              <button type="button" className="ssbc-fieldsmenu-reset" disabled={isDefault} onClick={() => onChange([...DEFAULT_ENTRY_FIELDS])}>
                {t('ssbc.f.reset')}
              </button>
            </div>,
            document.body,
          )
        : null}
    </>
  );
}
