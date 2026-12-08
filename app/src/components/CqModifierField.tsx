import { useState } from 'react';
import { useT } from '../i18n';
import { buildCq, isValidCqModifier, normalizeCqModifier, useCqModifier } from '../lib/cqModifier';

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
 * Il modificatore del CQ (POTA, DX, 000...) scritto a mano accanto al Tx6, con tre scelte rapide piccole: clic = usa, clic destro =
 * salva li' il valore del campo. Si convalida prima di mandare: un testo che non entra nel CQ standard non cambia niente.
 */
export function CqModifierField({ myCall, myGrid, disabled, onApply, onError }: Props) {
  const t = useT();
  const { last, presets, setLast, setPreset } = useCqModifier();
  const [draft, setDraft] = useState<string | null>(null);
  const value = draft ?? last;
  const bad = !isValidCqModifier(normalizeCqModifier(value));

  const apply = (raw: string) => {
    const built = buildCq(raw, myCall, myGrid);
    if (!built.ok) {
      onError(built.reason === 'invalid' ? t('cqmod.invalid') : t('cqmod.nonstandard', { call: myCall }));
      return;
    }
    setDraft(null);
    setLast(raw);
    onError('');
    onApply(built.text);
  };

  return (
    <span className="cqmod" onClick={(e) => e.stopPropagation()} onKeyDown={(e) => e.stopPropagation()}>
      <input
        type="text"
        className="data cqmod-input"
        value={value}
        placeholder="DX"
        maxLength={8}
        size={4}
        disabled={disabled}
        spellCheck={false}
        autoComplete="off"
        aria-label={t('cqmod.label')}
        aria-invalid={bad || undefined}
        title={t('cqmod.tip')}
        onChange={(e) => setDraft(e.target.value.toUpperCase())}
        onBlur={() => draft !== null && apply(draft)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            apply(value);
          } else if (e.key === 'Escape') {
            e.preventDefault();
            setDraft(null);
            e.currentTarget.blur();
          }
        }}
      />
      {presets.map((p, i) => (
        <button
          type="button"
          key={i}
          className="cqmod-chip"
          data-on={p !== '' && p === last ? 'true' : undefined}
          disabled={disabled}
          title={p ? t('cqmod.chip', { v: p }) : t('cqmod.chipEmpty')}
          aria-label={p ? t('cqmod.chip', { v: p }) : t('cqmod.chipEmpty')}
          onClick={() => p !== '' && apply(p)}
          onContextMenu={(e) => {
            e.preventDefault();
            const v = normalizeCqModifier(value);
            if (isValidCqModifier(v)) setPreset(i, v);
            else onError(t('cqmod.invalid'));
          }}
        >
          {p || '·'}
        </button>
      ))}
    </span>
  );
}
