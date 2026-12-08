import type { AwardStats } from '../api/client';
import type { AlertItem, AlertKind } from './model';

/** Un anello di avanzamento animato (SVG): `value` su `max`. */
function Ring({ value, max, label, color, size = 112 }: { value: number; max: number; label: string; color: string; size?: number }) {
  const r = size / 2 - 9;
  const c = 2 * Math.PI * r;
  const f = max > 0 ? Math.min(1, value / max) : 0;
  return (
    <div className="lor-ring" style={{ width: size }}>
      <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`} aria-hidden="true">
        <circle cx={size / 2} cy={size / 2} r={r} className="lor-ring-bg" />
        <circle cx={size / 2} cy={size / 2} r={r} className="lor-ring-fg" style={{ stroke: color, strokeDasharray: c, strokeDashoffset: c * (1 - f) }} transform={`rotate(-90 ${size / 2} ${size / 2})`} />
      </svg>
      <span className="lor-ring-num">
        {value}
        <small>/{max}</small>
      </span>
      <span className="lor-ring-label">{label}</span>
    </div>
  );
}

export interface BoardLabels {
  was: string;
  ve: string;
  dxcc: string;
  waz: string;
  itu: string;
  grids: string;
  qsos: string;
  session: string;
  bandDxcc: string;
  stations: string;
  kind(k: AlertKind): string;
  noStats: string;
}

interface Props {
  stats: AwardStats | null;
  items: readonly AlertItem[];
  /** Stazioni comparse nella sessione per tipo (anche quelle gia' uscite dall'elenco). */
  session: ReadonlyMap<AlertKind, number>;
  colors: Record<AlertKind, string>;
  labels: BoardLabels;
}

/** La plancia: premi dal log (anelli), DXCC per banda (barre) e i contatori vivi della sessione. */
export function BoardView({ stats, items, session, colors, labels }: Props) {
  const bands = stats?.bands.filter((b) => b.dxcc > 0) ?? [];
  const maxBand = Math.max(1, ...bands.map((b) => b.dxcc));
  const nowPerBand = new Map<string, number>();
  for (const a of items) if (a.band) nowPerBand.set(a.band, (nowPerBand.get(a.band) ?? 0) + 1);
  return (
    <div className="lor-board">
      {stats ? (
        <div className="lor-board-rings">
          <Ring value={stats.dxcc_worked} max={stats.dxcc_total} label={labels.dxcc} color={colors.dxcc} />
          <Ring value={stats.cq_zones_worked} max={stats.cq_zones_total} label={labels.waz} color={colors.zone} />
          <Ring value={stats.itu_zones_worked} max={stats.itu_zones_total} label={labels.itu} color={colors.itu} />
          {stats.was_total ? <Ring value={stats.was_worked ?? 0} max={stats.was_total} label={labels.was} color={colors.state} /> : null}
          {stats.ve_total ? <Ring value={stats.ve_worked ?? 0} max={stats.ve_total} label={labels.ve} color={colors.stateBand} /> : null}
          <div className="lor-board-count">
            <b>{stats.grids}</b>
            <span>{labels.grids}</span>
            <b>{stats.qsos}</b>
            <span>{labels.qsos}</span>
          </div>
        </div>
      ) : (
        <p className="lor-empty">{labels.noStats}</p>
      )}
      {bands.length > 0 ? (
        <div className="lor-board-bands" aria-label={labels.bandDxcc}>
          <span className="lor-board-title">{labels.bandDxcc}</span>
          <div className="lor-board-bars">
            {bands.map((b) => (
              <div key={b.band} className="lor-board-band" title={`${b.band}: ${b.dxcc} DXCC`}>
                <span className="lor-board-n">{b.dxcc}</span>
                <span className="lor-board-bar" style={{ height: `${(b.dxcc / maxBand) * 100}%` }} />
                {nowPerBand.get(b.band) ? <span className="lor-board-live">{nowPerBand.get(b.band)}</span> : null}
                <span>{b.band}</span>
              </div>
            ))}
          </div>
        </div>
      ) : null}
      <div className="lor-board-session">
        <span className="lor-board-title">{labels.session}</span>
        <div className="lor-board-tiles">
          {[...session.entries()].map(([k, n]) => (
            <div key={k} className="lor-tile" style={{ '--k': colors[k] } as React.CSSProperties}>
              <b>{n}</b>
              <span>{labels.kind(k)}</span>
            </div>
          ))}
          <div className="lor-tile" style={{ '--k': 'var(--accent)' } as React.CSSProperties}>
            <b>{items.length}</b>
            <span>{labels.stations}</span>
          </div>
        </div>
      </div>
    </div>
  );
}
