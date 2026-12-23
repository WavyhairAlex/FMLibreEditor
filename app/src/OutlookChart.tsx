// What a player may become, drawn as his development is (see PlayerProgress.tsx): the ability expected of him over the
// next five years as a line that ends in its number, the likely range as a band around it, and his potential as a
// dashed line over it. A point tells its year's figures on hover. The figures stand in a table beside it as well.

import { formatNumber } from "./format";
import { profileText, scoutingText } from "./labels";
import type { Outlook } from "./types";

const text = scoutingText.future;

/** The drawing's size in its own units, near the pixels it gets: beside others in a table, and by itself. */
const EDGES = { left: 34, right: 34, top: 14, bottom: 24 };
const SMALL = { ...EDGES, width: 320, height: 158 };
const LARGE = { ...EDGES, width: 480, height: 212 };

/** The least and the most a chart shows. */
export type AbilityScale = readonly [number, number];

/** What the charts of these players run between, so that they can be read side by side. */
export function scaleOf(players: readonly { now: number; potential: number; outlook: Outlook }[]): AbilityScale {
  const all = players.flatMap(({ now, potential, outlook }) => [
    now,
    potential,
    ...outlook.years.flatMap((year) => [year.low, year.high]),
  ]);
  return [Math.max(0, Math.min(...all) - 6), Math.min(200, Math.max(...all) + 6)];
}

interface OutlookChartProps {
  /** Whose it is, for assistive technology. */
  name: string;
  now: number;
  potential: number;
  outlook: Outlook;
  scale: AbilityScale;
  /** The year picked beside it, marked on the line; left out for none. */
  picked?: number;
  /** Whether it stands by itself: larger, with the names of the line, the band and the dashes under it. */
  alone?: boolean;
}

export function OutlookChart({ name, now, potential, outlook, scale: [low, high], picked, alone }: OutlookChartProps) {
  const last = outlook.years[outlook.years.length - 1];
  if (last === undefined) {
    return null;
  }
  const CHART = alone ? LARGE : SMALL;
  const points = [{ years: 0, expected: now, low: now, high: now }, ...outlook.years];
  const x = (years: number) => CHART.left + (years / last.years) * (CHART.width - CHART.left - CHART.right);
  const y = (value: number) =>
    CHART.top + (1 - (value - low) / Math.max(1, high - low)) * (CHART.height - CHART.top - CHART.bottom);
  const at = (years: number, value: number) => `${x(years).toFixed(1)},${y(value).toFixed(1)}`;
  const ticks = [low, (low + high) / 2, high].map(Math.round);
  const told = (year: (typeof points)[number]) =>
    year.years === 0 ? text.nowIs(year.expected) : text.yearIs(year.years, year.expected, year.low, year.high);

  return (
    <figure className="progress-chart outlook-chart">
      <svg viewBox={`0 0 ${CHART.width} ${CHART.height}`} role="img" aria-label={`${name}: ${told(last)}`}>
        {ticks.map((tick) => (
          <g key={tick} className="progress-grid">
            <line x1={CHART.left} x2={CHART.width - CHART.right} y1={y(tick)} y2={y(tick)} />
            <text x={CHART.left - 8} y={y(tick)} dy="0.32em" textAnchor="end">
              {tick}
            </text>
          </g>
        ))}
        <g className="progress-axis">
          {points.map(({ years }) => (
            <text key={years} x={x(years)} y={CHART.height - 6} textAnchor="middle">
              {years === 0 ? text.now : `+${formatNumber(years)}`}
            </text>
          ))}
        </g>
        <polygon
          className="progress-band"
          points={[...points.map((p) => at(p.years, p.high)), ...[...points].reverse().map((p) => at(p.years, p.low))].join(" ")}
        />
        <g className="progress-line potential">
          <polyline points={`${at(0, potential)} ${at(last.years, potential)}`} />
        </g>
        <g className="progress-line current">
          <polyline points={points.map((p) => at(p.years, p.expected)).join(" ")} />
          {points.map((point) => (
            <circle
              key={point.years}
              cx={x(point.years)}
              cy={y(point.expected)}
              r={point.years === picked ? 4.5 : 3}
              data-picked={point.years === picked || undefined}
            >
              <title>{told(point)}</title>
            </circle>
          ))}
        </g>
        <text className="outlook-end" x={x(last.years) + 8} y={y(last.expected)} dy="0.32em">
          {last.expected}
        </text>
      </svg>
      {alone && (
        <figcaption>
          <span className="progress-key current">
            <span className="progress-swatch" aria-hidden="true" />
            {text.expected}
          </span>
          <span className="progress-key editor" title={text.rangeTitle}>
            <span className="progress-swatch" aria-hidden="true" />
            {text.range}
          </span>
          <span className="progress-key potential">
            <span className="progress-swatch" aria-hidden="true" />
            {profileText.potentialAbility}
          </span>
        </figcaption>
      )}
    </figure>
  );
}
