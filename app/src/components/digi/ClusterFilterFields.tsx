import { useT, type Key } from '../../i18n';
import { SPOTTER_CONTINENTS, useSharedClusterFilters } from '../../lib/clusterFilters';
import { readOpenModePage, writeOpenModePage } from '../../lib/spotOptions';
import { useState } from 'react';

/**
 * I filtri del cluster che non stanno nella barra del riquadro (chi manda lo spot, i miei spot, senza skimmer, apri la pagina del modo):
 * nella finestra «Opzioni del DX Cluster», per lasciare piu' spazio agli spot (#226). Banda, modo e «solo nuovi» restano nella barra.
 */
export function ClusterFilterFields() {
  const t = useT();
  const [filters, change] = useSharedClusterFilters();
  const [openPage, setOpenPage] = useState(readOpenModePage);
  const spotters = filters.spotters ?? [];
  const toggleSpotter = (value: string, on: boolean) => {
    const next = on ? [...spotters, value] : spotters.filter((s) => s !== value);
    change({ ...filters, spotters: next });
  };
  const choices: { value: string; label: string }[] = [
    { value: 'mine', label: t('cluster.filter.spotterMine') },
    ...SPOTTER_CONTINENTS.map((c) => ({ value: c, label: t(`cont.${c}` as Key) })),
  ];
  return (
    <fieldset>
      <legend>{t('cop.filters')}</legend>
      <div className="cop-sub">{t('cluster.filter.spotter')}</div>
      <div className="cop-cols">
        {choices.map((c) => (
          <label key={c.value} className="cop-radio">
            <input type="checkbox" checked={spotters.includes(c.value)} onChange={(e) => toggleSpotter(c.value, e.target.checked)} />
            <span>{c.label}</span>
          </label>
        ))}
      </div>
      <label className="cop-radio" title={t('tip.cluster.showOwn')}>
        <input type="checkbox" checked={filters.showOwn === true} onChange={(e) => change({ ...filters, showOwn: e.target.checked })} />
        <span>{t('cluster.filter.showOwn')}</span>
      </label>
      <label className="cop-radio" title={t('tip.cluster.hideSkimmers')}>
        <input type="checkbox" checked={filters.hideSkimmers === true} onChange={(e) => change({ ...filters, hideSkimmers: e.target.checked })} />
        <span>{t('cluster.filter.hideSkimmers')}</span>
      </label>
      <label className="cop-radio" title={t('tip.cluster.openPage')}>
        <input
          type="checkbox"
          checked={openPage}
          onChange={(e) => {
            writeOpenModePage(e.target.checked);
            setOpenPage(e.target.checked);
          }}
        />
        <span>{t('cluster.openPage')}</span>
      </label>
    </fieldset>
  );
}
