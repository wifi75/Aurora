import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useT } from '../i18n';
import { buildCq, cleanLabel, isValidCqModifier, normalizeCqModifier, useCqModifier } from '../lib/cqModifier';

interface Props {
  myCall: string;
  myGrid: string;
  disabled: boolean;
  /** Manda al motore il testo del Tx6 (vuoto = CQ standard); non trasmette. */
  onApply(text: string): void;
  /** Un errore da mostrare sotto i messaggi (vuoto = nessuno). */
  onError(message: string): void;
}

/**
 * Il modificatore del CQ (POTA, DX, SOTA, 000...) con tre soli tastini accanto al Tx6. Clic = usa quel modificatore (il tastino acceso si
 * vede bene), clic sul tastino acceso = torna il CQ standard. Doppio clic o tasto destro = modifica il tastino: l'etichetta che si legge
 * e il testo che entra nel CQ. Si convalida prima di mandare: un testo che non entra nel CQ standard non cambia niente.
 */
export function CqModifierField({ myCall, myGrid, disabled, onApply, onError }: Props) {
  const t = useT();
  const { last, presets, labels, setLast, editPreset } = useCqModifier();
  const [editing, setEditing] = useState<number | null>(null);
  const [labelDraft, setLabelDraft] = useState('');
  const [textDraft, setTextDraft] = useState('');
  const box = useRef<HTMLSpanElement>(null);
  const pop = useRef<HTMLSpanElement>(null);
  // dove sta l'editor: la riga del Tx6 ritaglia tutto cio' che sta fuori (overflow nascosto), quindi l'editor vive sul documento, in posizione fissa
  const [at, setAt] = useState<{ top: number; right: number }>({ top: 0, right: 0 });

  const apply = (raw: string) => {
    const built = buildCq(raw, myCall, myGrid);
    if (!built.ok) {
      onError(built.reason === 'invalid' ? t('cqmod.invalid') : t('cqmod.nonstandard', { call: myCall }));
      return;
    }
    setLast(raw);
    onError('');
    onApply(built.text);
  };

  const open = (i: number) => {
    setLabelDraft(labels[i] || presets[i] || '');
    setTextDraft(presets[i] ?? '');
    const r = box.current?.getBoundingClientRect();
    if (r) setAt({ top: Math.min(r.bottom + 4, Math.max(4, window.innerHeight - 90)), right: Math.max(4, window.innerWidth - r.right) });
    setEditing(i);
  };

  const save = () => {
    if (editing === null) return;
    const text = normalizeCqModifier(textDraft);
    if (!isValidCqModifier(text)) {
      onError(t('cqmod.invalid'));
      return;
    }
    // un'etichetta uguale al testo non serve salvarla: il tastino mostra gia' il testo
    editPreset(editing, text, cleanLabel(labelDraft) === text ? '' : labelDraft);
    onError('');
    setEditing(null);
  };

  // chiude l'editor con Esc o con un clic fuori
  useEffect(() => {
    if (editing === null) return;
    const away = (e: MouseEvent) => {
      const n = e.target as Node;
      if (!box.current?.contains(n) && !pop.current?.contains(n)) setEditing(null);
    };
    document.addEventListener('mousedown', away);
    return () => document.removeEventListener('mousedown', away);
  }, [editing]);

  return (
    <span className="cqmod" ref={box} onClick={(e) => e.stopPropagation()} onKeyDown={(e) => e.stopPropagation()}>
      {presets.map((p, i) => {
        const on = p !== '' && p === last;
        const shown = labels[i] || p || '·';
        return (
          <button
            type="button"
            key={i}
            className="cqmod-chip"
            data-on={on ? 'true' : undefined}
            aria-pressed={on}
            disabled={disabled}
            title={p ? t('cqmod.chip', { v: p }) : t('cqmod.chipEmpty')}
            aria-label={p ? t('cqmod.chip', { v: p }) : t('cqmod.chipEmpty')}
            onClick={() => {
              if (p === '') open(i);
              else apply(on ? '' : p);
            }}
            onDoubleClick={() => open(i)}
            onContextMenu={(e) => {
              e.preventDefault();
              open(i);
            }}
          >
            {on ? <span aria-hidden="true" className="cqmod-tick">●</span> : null}
            {shown}
          </button>
        );
      })}
      {editing !== null
        ? createPortal(
        <span className="cqmod-edit" ref={pop} style={{ top: at.top, right: at.right }} role="dialog" aria-label={t('cqmod.edit')}>
          <label>
            <span>{t('cqmod.editLabel')}</span>
            <input
              type="text"
              className="data"
              value={labelDraft}
              maxLength={8}
              size={8}
              spellCheck={false}
              autoComplete="off"
              autoFocus
              onChange={(e) => setLabelDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') save();
                else if (e.key === 'Escape') setEditing(null);
              }}
            />
          </label>
          <label>
            <span>{t('cqmod.editText')}</span>
            <input
              type="text"
              className="data"
              value={textDraft}
              maxLength={8}
              size={8}
              spellCheck={false}
              autoComplete="off"
              aria-invalid={!isValidCqModifier(normalizeCqModifier(textDraft)) || undefined}
              onChange={(e) => setTextDraft(e.target.value.toUpperCase())}
              onKeyDown={(e) => {
                if (e.key === 'Enter') save();
                else if (e.key === 'Escape') setEditing(null);
              }}
            />
          </label>
          <button type="button" className="cqmod-save" onClick={save}>{t('cqmod.save')}</button>
          <button type="button" onClick={() => setEditing(null)}>{t('cqmod.cancel')}</button>
        </span>,
        document.body,
      )
        : null}
    </span>
  );
}
