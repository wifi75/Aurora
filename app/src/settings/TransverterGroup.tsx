import type { CatConfig } from '../api/client';
import { useT } from '../i18n';
import { BAND_NAMES } from '../lib/format';
import { TRANSVERTER_MAX_BANDS, TRANSVERTER_OFF, mhz, newTransverterBand, transverterPreview, type TransverterBand } from '../lib/transverter';
import { Check } from './common';
import { Actions, Cells, Field, Group, Message } from './layout';

/**
 * «Transverter» nella scheda Radio: interruttore (spento di fabbrica) e, per ogni banda, banda della radio usata come IF, oscillatore
 * locale in kHz e segno, con l'anteprima della conversione. La conversione la fa il core, al confine del CAT.
 */
export function TransverterGroup({ config, set }: { config: CatConfig; set(change: Partial<CatConfig>): void }) {
  const t = useT();
  const x = config.transverter ?? TRANSVERTER_OFF;
  const using = x.use_band ?? '';
  // il transverter in uso segue la sua riga: se la riga sparisce (o si spegne tutto) la scelta si toglie
  const put = (bands: TransverterBand[], enabled = x.enabled, use = using) =>
    set({ transverter: { enabled, bands, use_band: enabled && bands.some((b) => b.band === use) ? use : '' } });
  const edit = (i: number, change: Partial<TransverterBand>) => {
    const old = x.bands[i]?.band;
    put(x.bands.map((b, j) => (j === i ? { ...b, ...change } : b)), x.enabled, change.band !== undefined && old === using ? change.band : using);
  };
  return (
    <Group title={t('cat.xvtr.title')}>
      <Cells min={14}>
        <Check label={t('cat.xvtr.on')} hint={t('tip.cat.xvtr.on')} checked={x.enabled} onChange={(v) => put(v && x.bands.length === 0 ? [newTransverterBand([])] : x.bands, v)} />
      </Cells>
      {x.enabled ? (
        <>
          {x.bands.map((b, i) => {
            const preview = transverterPreview(b);
            return (
              <div key={i}>
                <Cells min={10}>
                  <Field label={t('cat.xvtr.band')} hint={t('tip.cat.xvtr.band')}>
                    <select value={b.band} onChange={(e) => edit(i, { band: e.target.value })}>
                      {BAND_NAMES.map((n) => (
                        <option key={n} value={n} disabled={n !== b.band && x.bands.some((o) => o.band === n)}>
                          {n}
                        </option>
                      ))}
                    </select>
                  </Field>
                  <Field label={t('cat.xvtr.if')} hint={t('tip.cat.xvtr.if')}>
                    <select value={b.if_band} onChange={(e) => edit(i, { if_band: e.target.value })}>
                      {BAND_NAMES.map((n) => (
                        <option key={n} value={n}>
                          {n}
                        </option>
                      ))}
                    </select>
                  </Field>
                  <Field label={t('cat.xvtr.lo')} hint={t('tip.cat.xvtr.lo')}>
                    <input
                      type="number"
                      min={1}
                      step={0.001}
                      value={b.lo_hz / 1000}
                      aria-invalid={!(b.lo_hz > 0)}
                      onChange={(e) => edit(i, { lo_hz: Math.round(Number(e.target.value) * 1000) })}
                    />
                  </Field>
                  <Field label={t('cat.xvtr.sign')} hint={t('tip.cat.xvtr.sign')}>
                    <select value={b.inverted ? 'minus' : 'plus'} onChange={(e) => edit(i, { inverted: e.target.value === 'minus' })}>
                      <option value="plus">{t('cat.xvtr.plus')}</option>
                      <option value="minus">{t('cat.xvtr.minus')}</option>
                    </select>
                  </Field>
                </Cells>
                {preview ? (
                  <Message kind={preview.inBand ? 'note' : 'alert'}>
                    {preview.operatingHz !== null
                      ? t('cat.xvtr.preview', { radio: mhz(preview.ifHz), on: mhz(preview.operatingHz) })
                      : t('cat.xvtr.invalid')}
                    {preview.operatingHz !== null && !preview.inBand ? ` — ${t('cat.xvtr.outside', { band: b.band })}` : ''}
                  </Message>
                ) : null}
                <Cells min={14}>
                  <Check label={t('cat.xvtr.use')} hint={t('tip.cat.xvtr.use')} checked={using === b.band} onChange={(v) => put(x.bands, x.enabled, v ? b.band : '')} />
                </Cells>
                <Actions>
                  <button type="button" className="glass" onClick={() => put(x.bands.filter((_, j) => j !== i))}>
                    {t('cat.xvtr.remove')}
                  </button>
                </Actions>
              </div>
            );
          })}
          <Actions>
            <button type="button" className="glass" disabled={x.bands.length >= TRANSVERTER_MAX_BANDS} onClick={() => put([...x.bands, newTransverterBand(x.bands.map((b) => b.band))])}>
              {t('cat.xvtr.add')}
            </button>
          </Actions>
          <Message kind="muted">{t('cat.xvtr.note')}</Message>
        </>
      ) : null}
    </Group>
  );
}
