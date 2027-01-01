import { useEffect, useRef, useState } from 'react';

/**
 * Tendina per la barra in basso della pagina digitale (shift e baud dell'RTTY): si apre **verso l'alto**. La `<select>` del sistema si apre
 * verso il basso e su uno schermo piccolo il sistema la taglia al bordo: i valori in fondo (850 Hz) non si vedevano (Roberto iw2evk, #257).
 * Tasti: Invio/Spazio/Freccia giu' apre, frecce e Home/Fine scelgono, Invio conferma, Esc chiude.
 */
export function UpList({ label, value, options, format, onChange }: { label: string; value: number; options: readonly number[]; format: (v: number) => string; onChange: (v: number) => void }) {
  const [open, setOpen] = useState(false);
  const [cursor, setCursor] = useState(0);
  const box = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (box.current && !box.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('mousedown', close);
    return () => document.removeEventListener('mousedown', close);
  }, [open]);

  const openList = () => {
    setCursor(Math.max(0, options.indexOf(value)));
    setOpen(true);
  };
  const pick = (v: number) => {
    setOpen(false);
    if (v !== value) onChange(v);
  };
  const onKey = (e: React.KeyboardEvent) => {
    if (!open) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        openList();
      }
      return;
    }
    if (e.key === 'Escape') setOpen(false);
    else if (e.key === 'ArrowDown') setCursor((c) => Math.min(options.length - 1, c + 1));
    else if (e.key === 'ArrowUp') setCursor((c) => Math.max(0, c - 1));
    else if (e.key === 'Home') setCursor(0);
    else if (e.key === 'End') setCursor(options.length - 1);
    else if (e.key === 'Enter' || e.key === ' ') pick(options[cursor] ?? value);
    else return;
    e.preventDefault();
  };

  return (
    <span className="digi-uplist" ref={box}>
      <button type="button" className="digi-st digi-uplist__btn" aria-label={label} title={label} aria-haspopup="listbox" aria-expanded={open} onClick={() => (open ? setOpen(false) : openList())} onKeyDown={onKey}>
        {format(value)} <span aria-hidden="true">▴</span>
      </button>
      {open ? (
        <ul className="digi-uplist__list" role="listbox" aria-label={label}>
          {options.map((v, i) => (
            <li key={v} role="option" aria-selected={v === value} className={i === cursor ? 'cur' : undefined} onMouseEnter={() => setCursor(i)} onMouseDown={(e) => { e.preventDefault(); pick(v); }}>
              {format(v)}
            </li>
          ))}
        </ul>
      ) : null}
    </span>
  );
}
