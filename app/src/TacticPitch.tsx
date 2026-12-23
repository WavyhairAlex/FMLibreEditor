// The eleven places of a tactic on a pitch, attack at the top: a circle with how well the place's player fits it, and
// his name under it. A place is a button: the transfer plan and the Best XI section show beside the pitch what they
// have on the one picked.

import type { CSSProperties } from "react";
import { formatNumber } from "./format";
import { positionLabel, scoutingText as text } from "./labels";
import { fitBand } from "./ScoutParts";
import type { Line, TacticSlot } from "./types";

/** Where each position stands on a pitch of five columns, attack at the top: [first column, columns, row]. */
const CELLS: Record<string, readonly [number, number, number]> = {
  st: [2, 3, 1],
  aml: [1, 1, 2],
  amc: [2, 3, 2],
  amr: [5, 1, 2],
  ml: [1, 1, 3],
  mc: [2, 3, 3],
  mr: [5, 1, 3],
  wbl: [1, 1, 4],
  dm: [2, 3, 4],
  wbr: [5, 1, 4],
  dl: [1, 1, 5],
  dc: [2, 3, 5],
  dr: [5, 1, 5],
  gk: [2, 3, 6],
};

/** The row of a place whose position is not known, from its line; it then stands in the middle. */
const LINE_ROWS: Record<Line, number> = {
  striker: 1,
  attackingMidfield: 2,
  wide: 2,
  centralMidfield: 3,
  defensiveMidfield: 4,
  wingBack: 4,
  fullBack: 5,
  centreBack: 5,
  goalkeeper: 6,
};

/** A place of the tactic in a word: its position, or its line where the position is not known. */
export const placeName = (place: Pick<TacticSlot, "position" | "line">): string =>
  place.position !== null ? positionLabel(place.position) : place.line !== null ? text.lines[place.line] : "?";

/** The longest name shown whole under a circle that has a column of the pitch to itself, and under one with more room:
    a longer one keeps its first letter. */
const LONGEST_NAME = { narrow: 11, wide: 13 } as const;

/** "Christian Kongai" as "C. Kongai", where the name is too long for its place on the pitch. */
function pitchName(name: string, longest: number): string {
  const [first, ...rest] = name.split(" ");
  return name.length <= longest || rest.length === 0 ? name : `${[...first][0]}. ${rest.join(" ")}`;
}

/** A place as the pitch draws it. */
export interface PitchSpot {
  index: number;
  position: string | null;
  line: Line | null;
  /** Who has it; null for nobody. */
  name: string | null;
  /** How well he fits it, 0–100. */
  fit: number | null;
  /** Whether he is the signing being planned. */
  planned?: boolean;
}

interface TacticPitchProps {
  label: string;
  spots: readonly PitchSpot[];
  /** The index of the place picked; null for none. */
  picked: number | null;
  /** Left out where the places cannot be picked. */
  onPick?: (index: number) => void;
}

export function TacticPitch({ label, spots, picked, onPick }: TacticPitchProps) {
  // The places of one cell side by side, in the tactic's order.
  const cells = new Map<string, { at: readonly [number, number, number]; spots: PitchSpot[] }>();
  for (const spot of spots) {
    const known = spot.position === null ? undefined : CELLS[spot.position];
    const at = known ?? ([2, 3, spot.line === null ? 3 : LINE_ROWS[spot.line]] as const);
    const cell = cells.get(at.join(":")) ?? { at, spots: [] };
    cell.spots.push(spot);
    cells.set(at.join(":"), cell);
  }
  return (
    <div className="scout-big-pitch tactic-pitch" role="group" aria-label={label}>
      <svg className="scout-pitch-lines" viewBox="0 0 300 420" preserveAspectRatio="none" aria-hidden="true">
        <rect x="6" y="6" width="288" height="408" rx="2" />
        <line x1="6" y1="210" x2="294" y2="210" />
        <circle cx="150" cy="210" r="34" />
        <rect x="70" y="6" width="160" height="58" />
        <rect x="112" y="6" width="76" height="22" />
        <rect x="70" y="356" width="160" height="58" />
        <rect x="112" y="392" width="76" height="22" />
      </svg>
      {[...cells.values()].map(({ at: [column, span, row], spots: here }) => {
        const longest = LONGEST_NAME[here.length < span ? "wide" : "narrow"];
        return (
          <div
            key={`${row}:${column}`}
            className="tactic-pitch-cell"
            style={{ gridColumn: `${column} / span ${span}`, gridRow: row } as CSSProperties}
          >
            {here.map((spot) => (
              <button
                key={spot.index}
                type="button"
                className="tactic-spot"
                data-index={spot.index}
                data-planned={spot.planned || undefined}
                data-empty={spot.name === null || undefined}
                aria-pressed={onPick === undefined ? undefined : spot.index === picked}
                disabled={onPick === undefined}
                title={spot.name === null ? undefined : `${placeName(spot)} · ${spot.name}`}
                onClick={() => onPick?.(spot.index)}
              >
                <span className="tactic-spot-fit" data-band={spot.fit === null ? undefined : fitBand(spot.fit)}>
                  {spot.fit === null ? "–" : formatNumber(Math.round(spot.fit))}
                </span>
                <span className="tactic-spot-name">
                  {spot.name === null ? text.tactic.nobody : pitchName(spot.name, longest)}
                </span>
                <span className="tactic-spot-place">{placeName(spot)}</span>
              </button>
            ))}
          </div>
        );
      })}
    </div>
  );
}
