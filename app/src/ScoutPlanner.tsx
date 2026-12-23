// "Transfer planner": a signing tried out before it is made. The first team's eleven for its tactic is on a pitch; a
// place picked on it lists whom to sign there, and the one picked is put in: how much better the place and the eleven
// get, whose place he takes, what is left of the budgets, what he costs over three years, how the squad then stands
// against its league's limits, whom to leave out to make room, and who would do nearly as well for less.
//
// Nothing here writes to the game. The other ten are the same whoever is signed for a place, so trying another one asks
// the game nothing. The league's rules take a second or two to read, once a connection: the plan is there before them.

import { memo, type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { toPounds, toShown } from "./currency";
import { currencySymbol, describeError, errorCode, formatMoney, formatNumber, formatPercent, formatWage } from "./format";
import { competitionsText, positionLabel, scoutingText as text, wagePerPeriodShort } from "./labels";
import { PlayerSearch } from "./PlayerSearch";
import { placePlan, readSquadLimits, transferPlan } from "./scoutApi";
import {
  chanceOf,
  ClubLine,
  type CompareAsk,
  FitBar,
  oneDecimal,
  PlayerName,
  type ReportAsk,
  roleName,
  RowActions,
  shortMoney,
  shortWage,
  signedDecimal,
} from "./ScoutParts";
import { limitWord, ruleName } from "./squadRules";
import { placeName, type PitchSpot, TacticPitch } from "./TacticPitch";
import type { Candidate, LimitCount, PlacePlan, PlayerSummary, TransferPlan } from "./types";
import { wageToPounds, wageToShown } from "./wagePeriod";

const words = text.planner;

/** The weeks a signing's wages are counted for: three years of 52. */
const PLANNED_WEEKS = 156;

/** How many players a limit offers to leave out. */
const MOST_OFFERED = 3;

/** What the planner is asked for, kept as typed while other sections are on show. */
export interface PlannerBrief {
  withinBudget: boolean;
  better: boolean;
  maxAge: string;
}

export const DEFAULT_PLANNER_BRIEF: PlannerBrief = { withinBudget: true, better: true, maxAge: "" };

/** A player or a place another part of the app asks the planner to try. Each ask is an object of its own. */
export type PlanAsk = { uid: number } | { place: number };

/** The place the plan is for, or null for the one where the first of `uids` adds most; and whom to weigh besides. */
interface Asked {
  place: number | null;
  uids: number[];
}

/** What the user offers for a player, as typed: the scout's estimate where a box is empty. */
interface Offer {
  fee: string;
  wage: string;
}

/** An amount as typed in pounds, or `estimate` where nothing or no number was typed. */
const typedOr = (typed: string | undefined, estimate: number | null, inPounds: (shown: number) => number) => {
  const amount = typed === undefined || typed.trim() === "" ? NaN : Number(typed);
  return Number.isFinite(amount) ? inPounds(Math.max(0, amount)) : estimate;
};

/** Whether the limit counts players for their passport: those of another nation, or from outside the EU. */
export const foreignLimit = ({ name }: LimitCount): "foreign" | "nonEu" | null =>
  name.startsWith("non_eec") ? "nonEu" : /^(all_foreign|foreign|international)_/.test(name) ? "foreign" : null;

/** How a limit stands with so many of its players: broken, or not. What a match squad may hold at most says nothing. */
const broken = (limit: LimitCount, count: number) =>
  limit.atMost ? limit.scope !== "matchSquad" && count > limit.value : count < limit.value;

interface ScoutPlannerProps {
  version: number;
  hidden: boolean;
  brief: PlannerBrief;
  onBrief: (patch: Partial<PlannerBrief>) => void;
  /** What to try, from another section; null for nothing. */
  ask: PlanAsk | null;
  /** The squad against its league's limits, once they are read: for the figures over the sections. */
  onLimits: (limits: LimitCount[]) => void;
  onOpen: (player: PlayerSummary) => void;
  onCompare: (ask: CompareAsk) => void;
  onSimilar: (player: PlayerSummary) => void;
  onReport: (ask: ReportAsk) => void;
}

export function ScoutPlanner(props: ScoutPlannerProps) {
  const { version, hidden, brief, onBrief, ask, onLimits, onOpen, onCompare, onSimilar, onReport } = props;
  const [plan, setPlan] = useState<TransferPlan | null>(null);
  const [failure, setFailure] = useState<{ reason: string; noTactic: boolean } | null>(null);
  // Whether the league's rules are being read, or could not be; null for neither. Once they are read, the plan is asked
  // for again: another round of it.
  const [rules, setRules] = useState<"reading" | "unknown" | null>(null);
  const [round, setRound] = useState(0);
  // Game data read again may have found another save: its rules are to be read too.
  useEffect(() => setRules(null), [version]);

  const tellLimits = useRef(onLimits);
  tellLimits.current = onLimits;
  const planSeq = useRef(0);
  const plannedAt = useRef<string | null>(null);
  useEffect(() => {
    const now = `${version}:${round}`;
    if (hidden || plannedAt.current === now) {
      return;
    }
    plannedAt.current = now;
    const mine = ++planSeq.current;
    transferPlan().then(
      (read) => {
        if (mine === planSeq.current) {
          setPlan(read);
          setFailure(null);
          if (read.limits !== null) {
            tellLimits.current(read.limits);
          }
        }
      },
      (e) => {
        if (mine === planSeq.current) {
          plannedAt.current = null;
          setPlan(null);
          setFailure({ reason: describeError(e), noTactic: errorCode(e) === "scouting.noTactic" });
        }
      },
    );
  }, [version, hidden, round]);

  // The league's rules, once the plan is on show without them.
  const waiting = !hidden && plan !== null && plan.limits === null && rules === null;
  useEffect(() => {
    if (!waiting) {
      return;
    }
    setRules("reading");
    readSquadLimits().then(
      (read) => {
        setRules(read ? null : "unknown");
        if (read) {
          setRound((old) => old + 1);
        }
      },
      () => setRules("unknown"),
    );
  }, [waiting]);

  const [asked, setAsked] = useState<Asked>({ place: null, uids: [] });
  useEffect(() => {
    if (ask !== null) {
      setAsked("uid" in ask ? { place: null, uids: [ask.uid] } : { place: ask.place, uids: [] });
      setChosen("uid" in ask ? ask.uid : null);
      setWithHim(true);
    }
  }, [ask]);

  // Until a place is picked, the one whose player fits it worst.
  const weakest = useMemo(() => {
    const fits = plan?.places.map(({ pick }) => pick?.fit ?? -1) ?? [];
    return fits.length === 0 ? null : fits.indexOf(Math.min(...fits));
  }, [plan]);
  const place = asked.place ?? (asked.uids.length > 0 ? null : weakest);
  const maxAge = brief.maxAge.trim() === "" || !Number.isFinite(Number(brief.maxAge)) ? null : Number(brief.maxAge);
  const request = { place, withinBudget: brief.withinBudget, better: brief.better, maxAge, uids: asked.uids };
  const requestKey = JSON.stringify(request);

  // Answers are kept for as long as the plan they belong to, so going back to a place is at once.
  const answers = useRef(new Map<string, PlacePlan>());
  const answersOf = useRef<TransferPlan | null>(null);
  if (answersOf.current !== plan) {
    answers.current.clear();
    answersOf.current = plan;
  }
  const [found, setFound] = useState<PlacePlan | null>(null);
  const [searching, setSearching] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const seq = useRef(0);
  useEffect(() => {
    if (hidden || plan === null) {
      return;
    }
    const mine = ++seq.current;
    const show = (answer: PlacePlan) => {
      setFound(answer);
      setError(null);
      setSearching(false);
    };
    const known = answers.current.get(requestKey);
    if (known) {
      show(known);
      return;
    }
    setSearching(true);
    placePlan(request).then(
      (answer) => {
        if (mine === seq.current) {
          answers.current.set(requestKey, answer);
          show(answer);
        }
      },
      (e) => {
        if (mine === seq.current) {
          setFound(null);
          setError(describeError(e));
          setSearching(false);
        }
      },
    );
    // `requestKey` stands for `request`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [requestKey, plan, hidden]);

  const [chosen, setChosen] = useState<number | null>(null);
  const [withHim, setWithHim] = useState(true);
  const [offers, setOffers] = useState<Readonly<Partial<Record<number, Offer>>>>({});
  const [leftOut, setLeftOut] = useState<ReadonlySet<number>>(new Set());
  const choose = useCallback((uid: number) => {
    setChosen(uid);
    setWithHim(true);
  }, []);

  if (failure !== null) {
    return (
      <div className="planner" hidden={hidden}>
        {failure.noTactic ? (
          <p className="note">{failure.reason}</p>
        ) : (
          <div className="banner scout-banner">{failure.reason}</div>
        )}
      </div>
    );
  }
  if (plan === null) {
    return (
      <p className="empty" hidden={hidden}>
        {text.reading}
      </p>
    );
  }

  const candidates = found?.candidates ?? [];
  const candidate = candidates.find((one) => one.player.uid === chosen) ?? candidates[0] ?? null;
  const at = place ?? found?.place ?? 0;
  const slot = plan.places[at]?.place ?? null;
  const limits = found?.limits ?? plan.limits;

  const pickPlace = (index: number) => {
    setAsked({ place: index, uids: [] });
    setChosen(null);
    setWithHim(true);
  };

  // The pitch: the eleven as it is, or the other ten with the signing among them.
  const planned = withHim && candidate !== null && found !== null;
  const spots: PitchSpot[] = plan.places.map(({ place: spot, pick }, index) => {
    const signing = planned && index === found.place;
    const now = planned ? (signing ? candidate.pick : found.others[index]) : pick;
    return {
      index,
      position: spot.position,
      line: spot.line,
      name: now?.name ?? null,
      fit: now?.fit ?? null,
      planned: signing,
    };
  });

  return (
    <div className="planner" hidden={hidden}>
      <div className="planner-eleven">
        <div className="planner-head">
          <h3>{words.eleven}</h3>
          <div className="scout-segmented" role="group" aria-label={words.sides.label}>
            {([false, true] as const).map((after) => (
              <button
                key={String(after)}
                type="button"
                data-side={after ? "after" : "now"}
                aria-pressed={planned === after}
                disabled={after && candidate === null}
                onClick={() => setWithHim(after)}
              >
                {after ? words.sides.after : words.sides.now}
              </button>
            ))}
          </div>
        </div>
        <TacticPitch label={words.eleven} spots={spots} picked={at} onPick={pickPlace} />
        <p className="scout-note muted">{words.hint}</p>
      </div>

      <div className="planner-side">
        <div className="planner-head">
          <h3>
            {slot && placeName(slot)}
            {slot && (
              <span className="planner-roles">
                {[slot.inPossession, slot.outOfPossession]
                  .filter((key): key is string => key !== null)
                  .map(roleName)
                  .join(" · ")}
              </span>
            )}
          </h3>
          <span className="muted" aria-live="polite">
            {searching ? text.searching : words.candidates(candidates.length)}
          </span>
        </div>
        <div className="scout-filterbar planner-filters">
          <label className="scout-check">
            <input
              type="checkbox"
              name="within-budget"
              checked={brief.withinBudget}
              onChange={(e) => onBrief({ withinBudget: e.currentTarget.checked })}
            />
            {words.withinBudget}
          </label>
          <label className="scout-check">
            <input
              type="checkbox"
              name="better"
              checked={brief.better}
              onChange={(e) => onBrief({ better: e.currentTarget.checked })}
            />
            {words.better}
          </label>
          <label className="scout-check planner-age">
            {text.brief.maxAge}
            <input
              type="number"
              min={15}
              max={45}
              value={brief.maxAge}
              onChange={(e) => onBrief({ maxAge: e.currentTarget.value })}
            />
          </label>
          <PlayerSearch
            label={words.weigh}
            placeholder={words.weigh}
            onPick={(player) => {
              setAsked({ place: at, uids: [player.uid] });
              setChosen(player.uid);
              setWithHim(true);
            }}
          />
        </div>
        {error && <div className="banner scout-banner">{error}</div>}
        {found !== null &&
          (candidates.length === 0 ? (
            <p className="empty planner-empty">{words.empty}</p>
          ) : (
            <CandidateTable
              found={found}
              position={slot?.position ?? ""}
              chosen={candidate?.player.uid ?? null}
              limits={limits}
              onChoose={choose}
              onOpen={onOpen}
              onCompare={onCompare}
              onSimilar={onSimilar}
              onReport={onReport}
            />
          ))}
        {candidate !== null && found !== null && (
          <AfterSigning
            plan={plan}
            found={found}
            candidate={candidate}
            limits={limits}
            rules={rules}
            offer={offers[candidate.player.uid]}
            onOffer={(patch) =>
              setOffers((old) => ({
                ...old,
                [candidate.player.uid]: { fee: "", wage: "", ...old[candidate.player.uid], ...patch },
              }))
            }
            leftOut={leftOut}
            onLeaveOut={(uid, out) =>
              setLeftOut((old) => {
                const next = new Set(old);
                if (out) {
                  next.add(uid);
                } else {
                  next.delete(uid);
                }
                return next;
              })
            }
            onChoose={setChosen}
            onMove={(index) => setAsked({ place: index, uids: [candidate.player.uid] })}
          />
        )}
        <p className="scout-note muted">{words.note}</p>
      </div>
    </div>
  );
}

interface CandidateTableProps {
  found: PlacePlan;
  /** The place's position. */
  position: string;
  /** The UID of the one picked. */
  chosen: number | null;
  limits: LimitCount[] | null;
  onChoose: (uid: number) => void;
  onOpen: (player: PlayerSummary) => void;
  onCompare: (ask: CompareAsk) => void;
  onSimilar: (player: PlayerSummary) => void;
  onReport: (ask: ReportAsk) => void;
}

/** Whom to sign for the place, best first: the one picked is in the eleven on the pitch. */
const CandidateTable = memo(function CandidateTable(props: CandidateTableProps) {
  const { found, position, chosen, limits, onChoose, onOpen, onCompare, onSimilar, onReport } = props;
  const { candidates, starter } = found;
  const compare = useCallback(
    (one: Candidate) =>
      onCompare({
        position,
        starter,
        picks: [{ suggestion: one, position }],
        pool: candidates.map((suggestion) => ({ suggestion, position })),
      }),
    [candidates, starter, position, onCompare],
  );
  const report = useCallback(
    (one: Candidate) => onReport({ pick: { suggestion: one, position } }),
    [position, onReport],
  );
  return (
    <div className="planner-list" tabIndex={-1}>
      <table className="grid scout-grid planner-grid">
        <thead>
          <tr>
            <th className="planner-col-pick">
              <span className="sr-only">{words.choose}</span>
            </th>
            <th className="col-name">{text.columns.player}</th>
            <th>{text.columns.fit}</th>
            <th className="num planner-col-gain" title={text.gainTitle}>
              {text.columns.gain}
            </th>
            <th className="num planner-col-chance" title={text.probabilityInfo}>
              {text.columns.probability}
            </th>
            <th className="num">{text.columns.money}</th>
            <th className="num planner-col-cost" title={words.rows.cost}>
              {words.threeYears}
            </th>
            <th className="scout-col-actions">
              <span className="sr-only">{text.actions.column}</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {candidates.map((one) => (
            <CandidateRow
              key={one.player.uid}
              one={one}
              picked={one.player.uid === chosen}
              passport={limits?.map(foreignLimit).find((kind, i) => kind !== null && one.counts[i]) ?? null}
              onChoose={onChoose}
              onOpen={onOpen}
              onCompare={compare}
              onSimilar={onSimilar}
              onReport={report}
            />
          ))}
        </tbody>
      </table>
    </div>
  );
});

interface CandidateRowProps {
  one: Candidate;
  picked: boolean;
  /** Whether a limit of the league counts him as a foreigner, or as one from outside the EU. */
  passport: "foreign" | "nonEu" | null;
  onChoose: (uid: number) => void;
  onOpen: (player: PlayerSummary) => void;
  onCompare: (one: Candidate) => void;
  onSimilar: (player: PlayerSummary) => void;
  onReport: (one: Candidate) => void;
}

const CandidateRow = memo(function CandidateRow(props: CandidateRowProps) {
  const { one, picked, passport, onChoose, onOpen, onCompare, onSimilar, onReport } = props;
  const { player } = one;
  const owner =
    one.ownerClub !== null && one.ownerClubUid !== null ? { uid: one.ownerClubUid, name: one.ownerClub } : null;
  return (
    <tr className={picked ? "selected" : undefined} data-uid={player.uid} onClick={() => onChoose(player.uid)}>
      <td className="planner-col-pick">
        <input
          type="radio"
          name="planner-candidate"
          aria-label={player.name}
          checked={picked}
          onChange={() => onChoose(player.uid)}
        />
      </td>
      <td className="col-name">
        <PlayerName
          player={player}
          onOpen={onOpen}
          sub={
            <span className="planner-sub">
              <span>
                {[player.age === null ? null : text.compare.age(player.age), passport && words[passport]]
                  .filter((part) => part !== null)
                  .join(" · ")}
              </span>
              <ClubLine player={player} owner={owner} />
            </span>
          }
        />
      </td>
      <td>
        <FitBar fit={one.pick.fit} />
      </td>
      <td className="num planner-col-gain">{one.gain == null ? text.none : signedDecimal(one.gain)}</td>
      <td
        className={`num planner-col-chance scout-probability ${{ likely: "good", possible: "ok", hard: "poor" }[chanceOf(one.probability)]}`}
      >
        {formatPercent(one.probability)}
      </td>
      <td className="num scout-money">
        <span className="scout-fee">{one.fee === null ? text.none : shortMoney(one.fee)}</span>
        <span className="sub">{one.wage === null ? text.none : `${shortWage(one.wage)}${wagePerPeriodShort}`}</span>
      </td>
      <td className="num planner-col-cost">{one.cost === null ? text.none : shortMoney(one.cost)}</td>
      <td className="scout-col-actions">
        <RowActions
          player={player}
          compact
          onCompare={() => onCompare(one)}
          onSimilar={() => onSimilar(player)}
          onReport={() => onReport(one)}
        />
      </td>
    </tr>
  );
});

interface AfterSigningProps {
  plan: TransferPlan;
  found: PlacePlan;
  candidate: Candidate;
  limits: LimitCount[] | null;
  rules: "reading" | "unknown" | null;
  offer: Offer | undefined;
  onOffer: (patch: Partial<Offer>) => void;
  /** The squad's players left out of the squad to make room, by UID. */
  leftOut: ReadonlySet<number>;
  onLeaveOut: (uid: number, out: boolean) => void;
  onChoose: (uid: number) => void;
  /** Plans him for another place. */
  onMove: (place: number) => void;
}

/** What the signing changes: the place and the eleven, the budgets, the cost, the squad's limits, and what else to do. */
function AfterSigning(props: AfterSigningProps) {
  const { plan, found, candidate, limits, rules, offer, onOffer, leftOut, onLeaveOut, onChoose, onMove } = props;
  const { player, pick } = candidate;
  const holder = plan.places[found.place]?.pick ?? null;
  const placed = plan.places[found.place]?.place;
  const fee = typedOr(offer?.fee, candidate.fee, toPounds);
  const wage = typedOr(offer?.wage, candidate.wage, wageToPounds);
  const cost = fee === null || wage === null ? null : fee + wage * PLANNED_WEEKS;
  const budget = plan.transferBudget === null || fee === null ? null : plan.transferBudget - fee;
  const room = plan.wageRoom === null || wage === null ? null : plan.wageRoom - wage;
  const squad = new Map(plan.squad.map((member) => [member.uid, member]));
  // Against what he costs on the terms on show, not the estimate they began from.
  const cheaper = candidate.alternatives.flatMap((uid) => {
    const one = found.candidates.find((other) => other.player.uid === uid);
    const less = cost === null || one === undefined || one.cost === null ? 0 : cost - one.cost;
    return one !== undefined && less > 0 ? [{ one, less }] : [];
  });

  /** How many players a limit counts with him signed and those left out gone. */
  const counted = (limit: LimitCount, index: number) =>
    limit.members.filter((uid) => limit.scope === "eleven" || !leftOut.has(uid)).length +
    (candidate.counts[index] ? 1 : 0);
  // Whom to leave out for a limit with too many: the least needed of those it counts, and whoever is left out already.
  const offered = new Set<number>(leftOut);
  limits?.forEach((limit, index) => {
    if (limit.scope === "squad" && limit.atMost && broken(limit, counted(limit, index) + ticked(limit, leftOut))) {
      found.spare
        .filter((uid) => limit.members.includes(uid))
        .slice(0, MOST_OFFERED)
        .forEach((uid) => offered.add(uid));
    }
  });
  const short = limits?.some((limit, index) => limit.atMost && broken(limit, counted(limit, index)));

  return (
    <section className="planner-after" aria-label={words.after}>
      <header>
        <h3>{words.after}</h3>
        <p className="muted">{words.instead(player.name, found.replaced?.name ?? null)}</p>
      </header>
      <dl>
        <Row label={words.rows.place(placed ? placeName(placed) : "")}>
          <Change from={holder?.fit ?? null} to={pick.fit} />
        </Row>
        {pick.fitIn !== null && pick.fitOut !== null && (
          <Row label={words.rows.phases} quiet>
            {`${oneDecimal(pick.fitIn)} / ${oneDecimal(pick.fitOut)}`}
          </Row>
        )}
        <Row label={words.rows.eleven}>
          <Change from={plan.average.fit} to={candidate.average.fit} />
        </Row>
        <Row label={words.rows.budget} bad={budget !== null && budget < 0}>
          <Money pounds={budget} />
        </Row>
        <Row label={words.rows.wages} bad={room !== null && room < 0}>
          {room === null ? text.none : <span title={formatWage(room)}>{`${shortWage(room)}${wagePerPeriodShort}`}</span>}
        </Row>
        <Row label={words.rows.cost}>
          <Money pounds={cost} />
        </Row>
        {limits?.map((limit, index) => {
          const count = counted(limit, index);
          const { who } = ruleName(limit.name, limit.kind);
          return (
            <Row
              key={`${limit.kind}:${String(limit.atMost)}`}
              label={who}
              hint={limit.scope === "squad" ? undefined : competitionsText.scopes[limit.scope]}
              bad={broken(limit, count)}
              limit={limit.name}
            >
              <span title={`${limitWord(limit.atMost ? -1 : 1)} ${formatNumber(limit.value)}`}>
                {!limit.atMost && <span className="muted">{limitWord(1)} </span>}
                {`${formatNumber(count)} / ${formatNumber(limit.value)}`}
              </span>
            </Row>
          );
        })}
      </dl>

      <div className="planner-answers">
        <div className="planner-offer">
          <label className="scout-field">
            <span>
              {text.columns.money} ({currencySymbol})
            </span>
            <input
              type="number"
              min={0}
              step="any"
              name="fee"
              placeholder={candidate.fee === null ? undefined : String(toShown(candidate.fee))}
              value={offer?.fee ?? ""}
              onChange={(e) => onOffer({ fee: e.currentTarget.value })}
            />
          </label>
          <label className="scout-field">
            <span>
              {text.columns.wage} ({currencySymbol}
              {wagePerPeriodShort})
            </span>
            <input
              type="number"
              min={0}
              step="any"
              name="wage"
              placeholder={candidate.wage === null ? undefined : String(wageToShown(candidate.wage))}
              value={offer?.wage ?? ""}
              onChange={(e) => onOffer({ wage: e.currentTarget.value })}
            />
          </label>
          <p className="scout-note muted">{words.offer}</p>
        </div>

        {limits === null && rules !== null && <p className="muted planner-line">{words.limits[rules]}</p>}
        {limits !== null && limits.length === 0 && <p className="muted planner-line">{words.limits.none}</p>}
        {short && (
          <p className="planner-line planner-warning" role="status">
            {words.overLimit}
          </p>
        )}
        {offered.size > 0 && (
          <div className="planner-leave" role="group" aria-label={words.overLimit}>
            {[...offered].flatMap((uid) => {
              const member = squad.get(uid);
              return member
                ? [
                    <label key={uid} className="scout-check">
                      <input
                        type="checkbox"
                        value={uid}
                        checked={leftOut.has(uid)}
                        onChange={(e) => onLeaveOut(uid, e.currentTarget.checked)}
                      />
                      <span>
                        {words.leaveOut(member.name)} <span className="muted">{positionLabel(member.position)}</span>
                      </span>
                    </label>,
                  ]
                : [];
            })}
          </div>
        )}

        {found.moves.length > 0 && (
          <p className="muted planner-line">
            {found.moves
              .map((move) =>
                words.moves(
                  move.name,
                  placeName(plan.places[move.from].place),
                  placeName(plan.places[move.to].place),
                ),
              )
              .join(" ")}
          </p>
        )}
        {candidate.betterAt !== null && plan.places[candidate.betterAt] && (
          <p className="planner-line">
            {words.betterAt(placeName(plan.places[candidate.betterAt].place))}{" "}
            <button type="button" className="link-button" onClick={() => onMove(candidate.betterAt ?? 0)}>
              {words.planThere}
            </button>
          </p>
        )}
        {cheaper.length > 0 && (
          <div className="planner-cheaper">
            <h4>{words.cheaper}</h4>
            <div className="scout-quick-list">
              {cheaper.map(({ one, less }) => (
                <button
                  key={one.player.uid}
                  type="button"
                  className="scout-quick-pick"
                  data-uid={one.player.uid}
                  onClick={() => onChoose(one.player.uid)}
                >
                  <span className="scout-quick-name">{one.player.name}</span>
                  <span>
                    {words.cheaperBy(formatNumber(Math.round(one.pick.fit)), shortMoney(less))}
                  </span>
                </button>
              ))}
            </div>
          </div>
        )}
      </div>
    </section>
  );
}

/** How many of a limit's players are left out now: without them it would count that many more. */
const ticked = (limit: LimitCount, leftOut: ReadonlySet<number>) =>
  limit.members.filter((uid) => leftOut.has(uid)).length;

function Row({
  label,
  hint,
  bad,
  quiet,
  limit,
  children,
}: {
  label: string;
  hint?: string;
  /** Whether what it says is over a budget or a limit. */
  bad?: boolean;
  quiet?: boolean;
  /** The limit it tells of, by the game's name. */
  limit?: string;
  children: ReactNode;
}) {
  return (
    <div className={quiet ? "quiet" : undefined} data-bad={bad || undefined} data-limit={limit}>
      <dt>
        {label}
        {hint && <span className="muted"> · {hint}</span>}
      </dt>
      <dd>{children}</dd>
    </div>
  );
}

/** How a fit changes, "63.4 → 67.6 +4.2"; the new one alone where there was none. */
function Change({ from, to }: { from: number | null; to: number }) {
  if (from === null) {
    return <>{oneDecimal(to)}</>;
  }
  const by = Math.round((to - from) * 10) / 10;
  return (
    <>
      {oneDecimal(from)} <span aria-hidden="true">→</span> {oneDecimal(to)}{" "}
      <span className={`scout-delta ${by > 0 ? "up" : by < 0 ? "down" : ""}`}>{signedDecimal(by)}</span>
    </>
  );
}

const Money = ({ pounds }: { pounds: number | null }) =>
  pounds === null ? <>{text.none}</> : <span title={formatMoney(pounds)}>{shortMoney(pounds)}</span>;
