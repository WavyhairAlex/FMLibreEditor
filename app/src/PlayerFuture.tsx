// "Future" in a player's Development tab: what he may be in one to five years. His ability, value and attributes now,
// if he develops slowly, as expected, and with his potential reached, side by side for the year picked; how likely he
// is to come near his potential, and what his character adds or takes. The editor's estimates (see outlook.rs), and
// said to be: the game decides as it goes.

import { Fragment, useEffect, useMemo, useState } from "react";
import { describeError, formatMoney, formatPercent } from "./format";
import { ATTRIBUTE_LABELS, profileText, progressText, scoutingText, traitLabel } from "./labels";
import { OutlookChart, scaleOf } from "./OutlookChart";
import { GOALKEEPING, MENTAL, PHYSICAL, TECHNICAL } from "./playerAttributes";
import { tierClass } from "./ProfileParts";
import { playerFuture } from "./scoutApi";
import { signed, signedDecimal } from "./ScoutParts";
import { SkeletonBlocks } from "./Skeleton";
import type { FutureProfile, Scenario } from "./types";

const text = scoutingText.future;

/** The year shown at first. */
const DEFAULT_YEARS = 3;

const COLUMNS = ["now", "low", "expected", "potential"] as const;
type Column = (typeof COLUMNS)[number];

interface PlayerFutureProps {
  uid: number;
  name: string;
  /** Whether his goalkeeping attributes are shown rather than his technical ones. */
  goalkeeper: boolean;
  /** Changes when the profile is read again: the estimate is made again then. */
  reread: unknown;
}

export function PlayerFuture({ uid, name, goalkeeper, reread }: PlayerFutureProps) {
  const [future, setFuture] = useState<FutureProfile | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [years, setYears] = useState(DEFAULT_YEARS);
  const [all, setAll] = useState(false);
  useEffect(() => {
    let live = true;
    playerFuture(uid).then(
      (read) => {
        if (live) {
          setFuture(read);
          setError(null);
        }
      },
      (e) => {
        if (live) {
          setFuture(null);
          setError(describeError(e));
        }
      },
    );
    return () => {
      live = false;
    };
  }, [uid, reread]);

  const year = future?.years.find((one) => one.years === years) ?? future?.years[future.years.length - 1];
  const at = useMemo(() => new Map(future?.keys.map((key, i) => [key, i]) ?? []), [future]);

  if (error !== null) {
    return (
      <div className="banner" role="alert">
        {error}
      </div>
    );
  }
  if (future === null || year === undefined) {
    return <SkeletonBlocks count={2} />;
  }
  const { outlook, now } = future;
  const potential = future.years[future.years.length - 1].potential.ability;
  const of: Record<Column, Scenario> = {
    now,
    low: year.low,
    expected: year.expected,
    potential: year.potential,
  };
  const effects = outlook.effects.filter((effect) => Math.abs(effect.points) >= 1);

  /** The attribute's value in a scenario; none where the profile has no such attribute. */
  function valueOf(scenario: Scenario, key: string): number | null {
    const index = at.get(key);
    return index === undefined ? null : (scenario.attributes[index] ?? null);
  }
  const changes = (key: string) => COLUMNS.some((column) => valueOf(of[column], key) !== valueOf(now, key));
  const groups = [
    goalkeeper
      ? { title: profileText.goalkeeping, keys: GOALKEEPING }
      : { title: profileText.technical, keys: TECHNICAL },
    { title: profileText.mental, keys: MENTAL },
    { title: profileText.physical, keys: PHYSICAL },
  ].map((group) => ({
    ...group,
    keys: group.keys.filter((key) => at.has(key) && (all || changes(key))),
  }));
  const hidden = groups.every((group) => group.keys.length === 0);

  return (
    <div className="future">
      <div className="future-course">
        <p className="future-warning note">{text.warning}</p>
        <div className="squad-teams" role="group" aria-label={text.yearsLabel}>
          {future.years.map((one) => (
            <button key={one.years} type="button" aria-pressed={one === year} onClick={() => setYears(one.years)}>
              {text.years(one.years)}
            </button>
          ))}
        </div>
        <OutlookChart
          name={name}
          now={now.ability}
          potential={potential}
          outlook={outlook}
          scale={scaleOf([{ now: now.ability, potential, outlook }])}
          picked={year.years}
          alone
        />
        <p className="future-summary">
          {outlook.chance === 100 ? text.near : text.reach(formatPercent(outlook.chance))}
          {effects.length > 0 && ` ${text.effects}`}
          {effects.map((effect, i) => (
            <Fragment key={effect.key}>
              {" "}
              <span>
                {traitLabel(effect.key)} {effect.value} <Points points={effect.points} />
                {i < effects.length - 1 && ","}
              </span>
            </Fragment>
          ))}
        </p>
        {outlook.recent && Math.abs(outlook.recent.points) >= 0.05 && (
          <p className="future-summary" title={text.recentTitle}>
            {text.recentIs(signed(outlook.recent.gained), outlook.recent.months)}{" "}
            <Points points={outlook.recent.points} />
          </p>
        )}
      </div>

      <div className="future-table">
        <table className="grid future-grid">
          <thead>
            <tr>
              <th scope="col">
                <span className="sr-only">{progressText.attributesTitle}</span>
              </th>
              {COLUMNS.map((column) => (
                <th key={column} scope="col" className="num" data-column={column} title={text.columnTitles[column]}>
                  {text.columns[column]}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            <tr>
              <th scope="row">{scoutingText.columns.age}</th>
              {COLUMNS.map((column) => (
                <td key={column} className="num" data-column={column}>
                  {column === "now" ? year.age - year.years : year.age}
                </td>
              ))}
            </tr>
            <tr>
              <th scope="row">{profileText.currentAbility}</th>
              {COLUMNS.map((column) => (
                <td key={column} className="num" data-column={column}>
                  <strong>{of[column].ability}</strong>
                </td>
              ))}
            </tr>
            <tr>
              <th scope="row">{progressText.valueTitle}</th>
              {COLUMNS.map((column) => (
                <td key={column} className="num" data-column={column}>
                  <Value pounds={of[column].value} />
                </td>
              ))}
            </tr>
          </tbody>
          {groups.map(
            (group) =>
              group.keys.length > 0 && (
                <tbody key={group.title}>
                  <tr>
                    <th scope="rowgroup" colSpan={COLUMNS.length + 1} className="future-group">
                      {group.title}
                    </th>
                  </tr>
                  {group.keys.map((key) => (
                    <tr key={key} data-attribute={key}>
                      <th scope="row">{ATTRIBUTE_LABELS[key]}</th>
                      {COLUMNS.map((column) => (
                        <Rating
                          key={column}
                          column={column}
                          value={valueOf(of[column], key)}
                          before={column === "now" ? null : valueOf(now, key)}
                        />
                      ))}
                    </tr>
                  ))}
                </tbody>
              ),
          )}
        </table>
        {hidden && !all && <p className="muted">{text.noChanges}</p>}
        <label className="scout-check">
          <input type="checkbox" checked={all} onChange={(event) => setAll(event.currentTarget.checked)} />
          {text.allAttributes}
        </label>
      </div>
    </div>
  );
}

/** The points of ability something adds or takes in five years. */
function Points({ points }: { points: number }) {
  return (
    <span className={`scout-delta ${points > 0 ? "up" : points < 0 ? "down" : ""}`}>{signedDecimal(points)}</span>
  );
}

function Value({ pounds }: { pounds: number | null }) {
  return pounds === null ? (
    <>{scoutingText.none}</>
  ) : (
    <span title={formatMoney(pounds)}>{formatMoney(pounds, { notation: "compact", maximumFractionDigits: 1 })}</span>
  );
}

/** An attribute in one scenario: quiet where it is as it is now, with an arrow where it is not. */
function Rating({ column, value, before }: { column: Column; value: number | null; before: number | null }) {
  const moved = value !== null && before !== null && value !== before;
  return (
    <td className="num" data-column={column} data-same={(before !== null && !moved) || undefined}>
      {value === null ? (
        scoutingText.none
      ) : (
        <>
          {moved && (
            <span className={`trend ${value > before ? "good" : "bad"}`} aria-hidden="true">
              {value > before ? "▲" : "▼"}
            </span>
          )}
          <span className={`value ${tierClass(value)}`}>{value}</span>
        </>
      )}
    </td>
  );
}
