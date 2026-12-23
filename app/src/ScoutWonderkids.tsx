// "Wonderkids": the young players with the most to come. Each with where he stands among those of his age, how likely
// he is to come near his potential and where he may be in five years, how fast he has grown lately, the character that
// decides it, his injury risk, what he costs against others like him, and what a sale in three years may bring. Up to
// three of them can be ticked and weighed against each other (see `ScoutProspects`).
//
// Potential, ability and character are the game's; the rest are the editor's estimates.

import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ClubSearch } from "./ClubSearch";
import { nationList } from "./fieldTables";
import { describeError, formatDate, formatMoney, formatPercent } from "./format";
import { InfoTip } from "./InfoTip";
import { positionLabel, scoutingText, traitLabel } from "./labels";
import { tierClass } from "./ProfileParts";
import { findWonderkids } from "./scoutApi";
import { ClubLine, PlayerName, RowActions, shortMoney, signed } from "./ScoutParts";
import { ScoutProspects } from "./ScoutProspects";
import type {
  Character,
  Nation,
  PlayerSummary,
  ScoutingOverview,
  Wonderkid,
  WonderkidOrder,
  WonderkidRequest,
  Wonderkids,
} from "./types";

const text = scoutingText.wonderkids;

export const WONDERKID_ORDERS: readonly WonderkidOrder[] = [
  "expected",
  "chance",
  "potential",
  "ability",
  "gained",
  "profit",
  "price",
];

/** What the user looks for; the numbers are kept as typed. */
export interface WonderkidBrief {
  position: string;
  maxAge: string;
  minPotential: string;
  nation: number | null;
  club: { uid: number; name: string } | null;
  withinBudget: boolean;
  onlyNew: boolean;
  order: WonderkidOrder;
}

export const DEFAULT_WONDERKID_BRIEF: WonderkidBrief = {
  position: "",
  maxAge: "21",
  minPotential: "140",
  nation: null,
  club: null,
  withinBudget: false,
  onlyNew: false,
  order: "expected",
};

const DEBOUNCE_MS = 250;
const PAGE = 50;
const MOST = 500;

/** The most players weighed against each other. */
const WEIGHED = 3;

/** A whole number from what was typed, or null when it is empty or not a number. */
function wholeNumber(typed: string): number | null {
  const number = typed.trim() === "" ? NaN : Number(typed);
  return Number.isFinite(number) ? Math.max(0, Math.round(number)) : null;
}

/** How prone a player is to injuries, in three steps. */
export const injuryRisk = ({ injuryProneness }: Character): "low" | "normal" | "high" =>
  injuryProneness <= 6 ? "low" : injuryProneness >= 12 ? "high" : "normal";

/** A share of a hundred by whether it is good, middling or poor. */
export const chanceLevel = (chance: number) => (chance >= 60 ? "good" : chance >= 30 ? "ok" : "poor");

/** The same of a pace: a hundred is a typical prospect's. */
const paceLevel = (pace: number | null) => (pace === null ? "" : pace >= 115 ? "good" : pace <= 85 ? "poor" : "");

interface ScoutWonderkidsProps {
  overview: ScoutingOverview;
  version: number;
  brief: WonderkidBrief;
  onBrief: (patch: Partial<WonderkidBrief>) => void;
  onOpen: (player: PlayerSummary) => void;
  /** Opens a player's profile at what he may become. */
  onFuture: (player: PlayerSummary) => void;
  onSimilar: (player: PlayerSummary) => void;
  onPlan: (player: PlayerSummary) => void;
  hidden: boolean;
}

export function ScoutWonderkids({
  overview,
  version,
  brief,
  onBrief,
  onOpen,
  onFuture,
  onSimilar,
  onPlan,
  hidden,
}: ScoutWonderkidsProps) {
  const briefKey = JSON.stringify(brief);
  const [limit, setLimit] = useState(PAGE);
  useEffect(() => setLimit(PAGE), [briefKey]);
  const request: WonderkidRequest = useMemo(
    () => ({
      maxAge: wholeNumber(brief.maxAge),
      minPotential: wholeNumber(brief.minPotential),
      position: brief.position || null,
      nation: brief.nation,
      club: brief.club?.uid ?? null,
      withinBudget: brief.withinBudget,
      onlyNew: brief.onlyNew,
      order: brief.order,
      limit,
    }),
    [brief, limit],
  );
  const requestKey = JSON.stringify(request);

  const [result, setResult] = useState<Wonderkids | null>(null);
  const [searching, setSearching] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const seq = useRef(0);
  // What was found last: the same ask of the same game is not made again when the section is shown again.
  const askedFor = useRef<string | null>(null);
  useEffect(() => {
    if (hidden) {
      return;
    }
    const asked = `${version}:${overview.club.uid}:${requestKey}`;
    const mine = ++seq.current;
    const known = askedFor.current === asked;
    setSearching(!known);
    if (known) {
      return;
    }
    const timer = window.setTimeout(
      () => {
        findWonderkids(request).then(
          (found) => {
            if (mine === seq.current) {
              askedFor.current = asked;
              setResult(found);
              setError(null);
              setSearching(false);
            }
          },
          (e) => {
            if (mine === seq.current) {
              askedFor.current = null;
              setResult(null);
              setError(describeError(e));
              setSearching(false);
            }
          },
        );
      },
      askedFor.current === null ? 0 : DEBOUNCE_MS,
    );
    return () => window.clearTimeout(timer);
    // `requestKey` stands for `request`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [requestKey, overview, version, hidden]);

  const [nations, setNations] = useState<Nation[]>([]);
  useEffect(() => {
    if (!hidden) {
      nationList().then(
        (list) => setNations([...list].sort((a, b) => a.name.localeCompare(b.name))),
        () => undefined,
      );
    }
  }, [hidden, version]);

  const [pickingClub, setPickingClub] = useState(false);
  // The players ticked to be weighed against each other, in the order they were ticked.
  const [ticked, setTicked] = useState<readonly Wonderkid[]>([]);
  const [weighing, setWeighing] = useState(false);
  useEffect(() => setTicked([]), [version]);
  const isTicked = (uid: number) => ticked.some((kid) => kid.player.uid === uid);
  const tick = useCallback(
    (kid: Wonderkid) =>
      setTicked((old) =>
        old.some((one) => one.player.uid === kid.player.uid)
          ? old.filter((one) => one.player.uid !== kid.player.uid)
          : [...old, kid].slice(-WEIGHED),
      ),
    [],
  );

  const players = result?.players ?? [];
  const more = result !== null && players.length >= limit && limit < MOST && result.found > limit;

  return (
    <div className="scout-wonderkids" hidden={hidden}>
      <div className="scout-filterbar">
        <label className="scout-field">
          <span>{scoutingText.opportunities.position}</span>
          <select value={brief.position} onChange={(e) => onBrief({ position: e.currentTarget.value })}>
            <option value="">{scoutingText.opportunities.anyPosition}</option>
            {overview.positions.map((p) => (
              <option key={p.key} value={p.key}>
                {positionLabel(p.key)}
              </option>
            ))}
          </select>
        </label>
        <label className="scout-field scout-field-short">
          <span>{scoutingText.brief.maxAge}</span>
          <input
            type="number"
            name="max-age"
            min={14}
            max={30}
            value={brief.maxAge}
            onChange={(e) => onBrief({ maxAge: e.currentTarget.value })}
          />
        </label>
        <label className="scout-field scout-field-short">
          <span>{text.minPotential}</span>
          <input
            type="number"
            name="min-potential"
            min={0}
            max={200}
            value={brief.minPotential}
            onChange={(e) => onBrief({ minPotential: e.currentTarget.value })}
          />
        </label>
        <label className="scout-field">
          <span>{text.nation}</span>
          <select
            name="nation"
            value={brief.nation ?? ""}
            onChange={(e) => onBrief({ nation: e.currentTarget.value === "" ? null : Number(e.currentTarget.value) })}
          >
            <option value="">{text.anyNation}</option>
            {nations.map(
              (nation) =>
                nation.uid !== null && (
                  <option key={nation.uid} value={nation.uid}>
                    {nation.name}
                  </option>
                ),
            )}
          </select>
        </label>
        <div className="scout-field">
          <span id="wonderkid-club">{text.club}</span>
          <button
            type="button"
            className="wonderkid-club"
            aria-labelledby="wonderkid-club"
            onClick={() => (brief.club === null ? setPickingClub(true) : onBrief({ club: null }))}
          >
            {brief.club === null ? text.anyClub : brief.club.name}
            {brief.club !== null && <span aria-hidden="true">×</span>}
          </button>
        </div>
        <label className="scout-field">
          <span>{text.order}</span>
          <select
            name="order"
            value={brief.order}
            onChange={(e) => onBrief({ order: e.currentTarget.value as WonderkidOrder })}
          >
            {WONDERKID_ORDERS.map((order) => (
              <option key={order} value={order}>
                {text.orders[order]}
              </option>
            ))}
          </select>
        </label>
        <label className="scout-check">
          <input
            type="checkbox"
            name="within-budget"
            checked={brief.withinBudget}
            onChange={(e) => onBrief({ withinBudget: e.currentTarget.checked })}
          />
          {scoutingText.planner.withinBudget}
        </label>
        <label className="scout-check" data-tip={text.onlyNewTitle}>
          <input
            type="checkbox"
            name="only-new"
            checked={brief.onlyNew}
            onChange={(e) => onBrief({ onlyNew: e.currentTarget.checked })}
          />
          {text.onlyNew}
        </label>
      </div>
      {pickingClub && (
        <div className="scout-youth-search">
          <ClubSearch
            label={text.club}
            women={overview.club.women}
            onPick={(club) => {
              setPickingClub(false);
              onBrief({ club: { uid: club.uid, name: club.name } });
            }}
            onCancel={() => setPickingClub(false)}
          />
        </div>
      )}

      {error && <div className="banner scout-banner">{error}</div>}

      <div className="scout-toolbar">
        <span className="scout-summary muted" aria-live="polite">
          {result ? text.summary(result.found, players.length) : searching ? scoutingText.searching : ""}
          {result && searching && ` · ${scoutingText.searching}`}
        </span>
        <span className="scout-how">
          <InfoTip label={text.how.label} note={text.how.note} />
          <span className="muted">{text.how.label}</span>
        </span>
        <button type="button" className="wonderkid-weigh" disabled={ticked.length === 0} onClick={() => setWeighing(true)}>
          {text.weigh(ticked.length)}
        </button>
      </div>

      {result &&
        (players.length === 0 ? (
          <p className="empty">{scoutingText.opportunities.emptyWonderkids}</p>
        ) : (
          <table className="grid scout-grid wonderkid-grid">
            <thead>
              <tr>
                <th className="wonderkid-col-tick">
                  <span className="sr-only">{text.tick}</span>
                </th>
                <th className="col-name">{scoutingText.columns.player}</th>
                <th className="num" title={text.peersTitle}>
                  {text.columns.ability}
                </th>
                <th className="num" title={text.chanceTitle}>
                  {text.columns.chance}
                </th>
                <th className="num" title={text.paceTitle}>
                  {text.columns.pace}
                </th>
                <th className="num wonderkid-col-gained" title={text.gainedTitle}>
                  {text.columns.gained}
                </th>
                <th>{text.columns.character}</th>
                <th>{text.columns.injury}</th>
                <th className="num" title={text.priceTitle}>
                  {scoutingText.columns.money}
                </th>
                <th className="num" title={text.profitTitle}>
                  {text.columns.profit}
                </th>
                <th className="scout-col-actions">
                  <span className="sr-only">{scoutingText.actions.column}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {players.map((kid) => (
                <Row
                  key={kid.player.uid}
                  kid={kid}
                  ticked={isTicked(kid.player.uid)}
                  onTick={tick}
                  onOpen={onOpen}
                  onFuture={onFuture}
                  onSimilar={onSimilar}
                  onPlan={onPlan}
                />
              ))}
            </tbody>
          </table>
        ))}
      {more && (
        <button type="button" className="scout-more" onClick={() => setLimit(Math.min(MOST, limit + PAGE))}>
          {scoutingText.moreRows(PAGE)}
        </button>
      )}
      <p className="scout-note muted">
        {result !== null && !result.recorded && `${text.notRecorded} `}
        {text.note}
      </p>
      {weighing && ticked.length > 0 && <ScoutProspects kids={ticked} onClose={() => setWeighing(false)} />}
    </div>
  );
}

interface RowProps {
  kid: Wonderkid;
  ticked: boolean;
  onTick: (kid: Wonderkid) => void;
  onOpen: (player: PlayerSummary) => void;
  onFuture: (player: PlayerSummary) => void;
  onSimilar: (player: PlayerSummary) => void;
  onPlan: (player: PlayerSummary) => void;
}

const Row = memo(function Row({ kid, ticked, onTick, onOpen, onFuture, onSimilar, onPlan }: RowProps) {
  const { player, outlook, character, gained } = kid;
  const last = outlook.years[outlook.years.length - 1];
  const risk = injuryRisk(character);
  const top = formatPercent(Math.max(1, 100 - kid.betterThanPeers));
  const grew = [gained.three, gained.six, gained.twelve];
  const grown = grew.every((points) => points === null)
    ? scoutingText.none
    : grew.map((points) => (points === null ? "–" : points === 0 ? "0" : signed(points))).join(" / ");
  return (
    <tr data-uid={player.uid} className={ticked ? "wonderkid-ticked" : undefined}>
      <td className="wonderkid-col-tick">
        <input type="checkbox" aria-label={text.tickLabel(player.name)} checked={ticked} onChange={() => onTick(kid)} />
      </td>
      <td className="col-name">
        <PlayerName
          player={player}
          onOpen={onOpen}
          sub={
            <span className="planner-sub">
              <span>
                {[player.age === null ? null : scoutingText.compare.age(player.age), positionLabel(kid.position)]
                  .filter(Boolean)
                  .join(" · ")}
              </span>
              {kid.arrived !== null && (
                <span className="tag" title={text.arrived(formatDate(kid.arrived))}>
                  {text.newcomer}
                </span>
              )}
              <ClubLine player={player} owner={null} />
            </span>
          }
        />
      </td>
      <td className="num">
        <span className="wonderkid-main">
          {player.currentAbility} <span className="muted">/ {player.potentialAbility}</span>
        </span>
        <span className="sub wonderkid-words">{text.forAge(top)}</span>
        <span className="sub wonderkid-short">{text.forAgeShort(top)}</span>
      </td>
      <td className="num">
        <span className={`wonderkid-main scout-probability ${chanceLevel(outlook.chance)}`}>
          {formatPercent(outlook.chance)}
        </span>
        {last !== undefined && <span className="sub">{text.inYears(last.years, last.expected)}</span>}
      </td>
      <td className="num">
        <span className={`wonderkid-main scout-probability ${paceLevel(outlook.pace)}`}>
          {outlook.pace === null ? scoutingText.none : formatPercent(outlook.pace)}
        </span>
        <span className="sub wonderkid-short wonderkid-gained" title={text.gainedTitle}>
          {grown}
        </span>
      </td>
      <td className="num wonderkid-col-gained">{grown}</td>
      <td className="wonderkid-character">
        {(["professionalism", "determination"] as const).map((key) => (
          <span key={key}>
            {traitLabel(key)} <b className={`value ${tierClass(character[key])}`}>{character[key]}</b>
          </span>
        ))}
      </td>
      <td>
        <span data-risk={risk} title={`${traitLabel("injury_proneness")} ${character.injuryProneness}`}>
          {text.injury[risk]}
        </span>
      </td>
      <td className="num scout-money">
        <span className="scout-fee">
          {kid.own ? text.own : kid.fee === null ? scoutingText.none : shortMoney(kid.fee)}
        </span>
        {!kid.own && kid.price !== null && (
          <span className="sub" data-price={kid.price <= -10 ? "low" : kid.price >= 10 ? "high" : undefined}>
            {Math.abs(kid.price) < 10 ? (
              text.usualPrice
            ) : (
              <>
                <span className="wonderkid-words">
                  {text.priceAgainst(formatPercent(Math.abs(kid.price)), kid.price < 0)}
                </span>
                <span className="wonderkid-short">{formatPercent(kid.price, { signDisplay: "always" })}</span>
              </>
            )}
          </span>
        )}
      </td>
      <td className="num scout-money">
        <span className="scout-fee" title={kid.profit === null ? undefined : formatMoney(kid.profit)}>
          {kid.profit === null ? scoutingText.none : `${kid.profit > 0 ? "+" : ""}${shortMoney(kid.profit)}`}
        </span>
        {kid.valueAhead !== null && (
          <span className="sub wonderkid-words">{text.worth(shortMoney(kid.valueAhead))}</span>
        )}
      </td>
      <td className="scout-col-actions">
        <RowActions
          player={player}
          compact
          onFuture={() => onFuture(player)}
          onSimilar={() => onSimilar(player)}
          onPlan={kid.own ? undefined : () => onPlan(player)}
        />
      </td>
    </tr>
  );
});
