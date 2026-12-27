import { useState } from 'react';
import { useT } from '../i18n';
import { layoutButtonStyle, nameErrorKey } from '../components/NamedLayoutsBar';
import { MAX_NAME, activateLayout, useNamedLayouts, type NamedLayout } from '../lib/namedLayouts';
import { toast } from '../lib/toast';
import { Help } from './common';
import { Cells, Field, Group, Notes } from './layout';

/** Una disposizione nell'elenco: nome e colore si cambiano subito, poi «Aggiorna» e «Elimina». */
function Row({ layout }: { layout: NamedLayout }) {
  const t = useT();
  const [name, setName] = useState(layout.name);
  const commitName = () => {
    if (name.trim() === layout.name) return;
    const err = useNamedLayouts.getState().edit(layout.id, { name });
    if (err) {
      toast(t(nameErrorKey(err)), 'error');
      setName(layout.name);
    }
  };
  return (
    <div className="lay-row">
      <button type="button" className="lay-btn lay-row-preview" style={layoutButtonStyle(layout.color)} title={t('lay.applyTip', { name: layout.name })} onClick={() => void activateLayout(layout.id)}>
        {layout.name}
      </button>
      <input
        type="text"
        className="lay-row-name"
        value={name}
        maxLength={MAX_NAME}
        aria-label={t('lay.name')}
        onChange={(e) => setName(e.target.value)}
        onBlur={commitName}
        onKeyDown={(e) => (e.key === 'Enter' ? e.currentTarget.blur() : undefined)}
      />
      <input
        type="color"
        value={layout.color ?? '#3b82f6'}
        aria-label={t('lay.color')}
        title={t('lay.color')}
        onChange={(e) => useNamedLayouts.getState().edit(layout.id, { color: e.target.value })}
      />
      <button type="button" className="glass chip" disabled={layout.color === null} onClick={() => useNamedLayouts.getState().edit(layout.id, { color: null })}>
        {t('lay.noColor')}
      </button>
      <button
        type="button"
        className="glass chip"
        onClick={() => {
          useNamedLayouts.getState().refresh(layout.id);
          toast(t('lay.refreshed', { name: layout.name }), 'ok');
        }}
      >
        {t('lay.refresh')}
      </button>
      <button
        type="button"
        className="glass chip lay-row-del"
        onClick={() => {
          if (window.confirm(t('lay.deleteAsk', { name: layout.name }))) useNamedLayouts.getState().remove(layout.id);
        }}
      >
        {t('lay.delete')}
      </button>
    </div>
  );
}

/** Impostazioni › Aspetto e avvisi › Finestre: interruttore dei pulsanti, aggiungi, modifica ed elimina le disposizioni con nome (#247). */
export function NamedLayoutsGroup() {
  const t = useT();
  const show = useNamedLayouts((s) => s.show);
  const items = useNamedLayouts((s) => s.items);
  const [name, setName] = useState('');
  const [color, setColor] = useState<string | null>(null);

  const save = () => {
    const err = useNamedLayouts.getState().add(name, color);
    if (err) {
      toast(t(nameErrorKey(err)), 'error');
      return;
    }
    toast(t('lay.saved', { name: name.trim() }), 'ok');
    setName('');
    setColor(null);
  };

  return (
    <Group title={t('lay.title')}>
      <Cells>
        <Field label={t('lay.show')} hint={t('tip.lay.show')} wide>
          <input type="checkbox" checked={show} onChange={(e) => useNamedLayouts.getState().setShow(e.target.checked)} />
        </Field>
        <Field label={t('lay.new')} wide>
          <span className="lay-new">
            <input
              type="text"
              value={name}
              maxLength={MAX_NAME}
              placeholder={t('lay.newPlaceholder')}
              aria-label={t('lay.new')}
              onChange={(e) => setName(e.target.value)}
              onKeyDown={(e) => (e.key === 'Enter' ? save() : undefined)}
            />
            <input type="color" value={color ?? '#3b82f6'} aria-label={t('lay.color')} title={t('lay.color')} onChange={(e) => setColor(e.target.value)} />
            <button type="button" className="glass chip" onClick={save}>
              {t('lay.saveBtn')}
            </button>
          </span>
        </Field>
      </Cells>
      {items.length === 0 ? (
        <p className="live-note" role="status">
          {t('lay.empty')}
        </p>
      ) : (
        <div className="lay-list">
          {items.map((l) => (
            <Row key={`${l.id}`} layout={l} />
          ))}
        </div>
      )}
      <Notes span={2}>
        <Help>{t('lay.help')}</Help>
      </Notes>
    </Group>
  );
}
