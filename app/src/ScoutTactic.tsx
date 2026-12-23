// "Best XI": the squad for the tactic the first team plays, read through the game's tactics manager. The best eleven or
// the second one on a pitch, by its fit overall, with the ball or without it; beside it, everyone who can play the
// place picked, best first, with what would raise his fit there; then the players of neither eleven, and the formations
// that would suit the squad best. A formation picked shows its own eleven on the pitch, each in the roles that suit
// him.
//
// It is asked for when shown and again when the club is read again. Fits are the editor's estimates: it says so.

import { useEffect, useMemo, useState, type ReactNode } from "react";
import { describeError, errorCode } from "./format";
import { ATTRIBUTE_LABELS, type AttributeKey, positionLabel, scoutingText as text, squadText } from "./labels";
import { FitBar, oneDecimal, roleName, signedDecimal } from "./ScoutParts";
import { squadPlan } from "./scoutApi";
import { placeName, type PitchSpot, TacticPitch } from "./TacticPitch";
import type { Averages, ElevenPick, FormationFit, PlayerSummary, SquadPlan, SquadReport, TacticSlot } from "./types";

const words = text.tactic;

/** Which eleven the pitch shows, and which of its fits. */
export type ElevenShown = "first" | "second";
type Phase = "fit" | "fitIn" | "fitOut";

const ELEVENS: readonly ElevenShown[] = ["first", "second"];
const PHASES: readonly Phase[] = ["fit", "fitIn", "fitOut"];

/** How many players of a place, how many formations and how many players of neither eleven are listed at first. */
const RANKED = 6;
const FORMATIONS = 6;
const SPARE = 12;

/** The roles of a place in words: "Inside Forward · Tracking Winger". */
const rolesText = (roles: readonly (string | null)[]) =>
  roles
    .filter((key): key is string => key !== null)
    .map(roleName)
    .join(" · ");

interface ScoutTacticProps {
  /** The squad as the overview read it: a new one means the club was read again. */
  report: SquadReport;
  onOpen: (player: PlayerSummary) => void;
  /** Plans a signing for the place. */
  onPlan: (place: number) => void;
}

export function ScoutTactic({ report, onOpen, onPlan }: ScoutTacticProps) {
  const [withUnavailable, setWithUnavailable] = useState(false);
  const [plan, setPlan] = useState<SquadPlan | null>(null);
  const [failure, setFailure] = useState<{ reason: string; noTactic: boolean } | null>(null);
  const [shown, setShown] = useState<ElevenShown>("first");
  const [phase, setPhase] = useState<Phase>("fit");
  const [picked, setPicked] = useState<number | null>(null);
  // The formation tried on the pitch, by its place in the list; null for the tactic's own.
  const [tried, setTried] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    squadPlan(withUnavailable).then(
      (read) => {
        if (live) {
          setPlan(read);
          setFailure(null);
        }
      },
      (e) => {
        if (live) {
          setPlan(null);
          setFailure({ reason: describeError(e), noTactic: errorCode(e) === "scouting.noTactic" });
        }
      },
    );
    return () => {
      live = false;
    };
  }, [report, withUnavailable]);

  // The squad's players as the report has them, for their profiles.
  const players = useMemo(
    () => new Map(report.lines.flatMap((line) => [...line.players, ...line.cover]).map((d) => [d.player.uid, d.player])),
    [report],
  );

  if (failure !== null) {
    return failure.noTactic ? (
      <p className="note">{failure.reason}</p>
    ) : (
      <div className="banner scout-banner">{failure.reason}</div>
    );
  }
  if (plan === null) {
    return <p className="empty">{text.reading}</p>;
  }

  const formation = plan.formations.find((one) => formationKey(one) === tried) ?? null;
  const elevenOf = (one: SquadPlan["places"][number]): ElevenPick | null => (shown === "first" ? one.first : one.second);
  // Until a place is picked, the one whose player fits it worst.
  const weakest = plan.places.reduce(
    (worst, { first }, index) => ((first?.fit ?? -1) < (plan.places[worst]?.first?.fit ?? -1) ? index : worst),
    0,
  );
  const at = Math.min(picked ?? weakest, plan.places.length - 1);
  const spots: PitchSpot[] =
    formation === null
      ? plan.places.map((one, index) => {
          const pick = elevenOf(one);
          return {
            index,
            position: one.place.position,
            line: one.place.line,
            name: pick?.name ?? null,
            fit: pick === null ? null : pick[phase],
          };
        })
      : formation.positions.map((position, index) => ({
          index,
          position,
          line: null,
          name: formation.players[index]?.name ?? null,
          fit: formation.players[index]?.fit ?? null,
        }));
  const average = shown === "first" ? plan.average : plan.secondAverage;

  const name = (pick: { uid: number; name: string }) => <SquadName pick={pick} players={players} onOpen={onOpen} />;

  return (
    <div className="planner tactic">
      <div className="planner-eleven">
        <div className="planner-head">
          <h3>
            {formation === null ? (plan.formation ?? words.pitch) : formationName(formation)}
            {formation !== null && (
              <button type="button" className="link-button" onClick={() => setTried(null)}>
                {words.back}
              </button>
            )}
          </h3>
          {formation === null && (
            <div className="scout-segmented" role="group" aria-label={words.elevens.label}>
              {ELEVENS.map((one) => (
                <button
                  key={one}
                  type="button"
                  data-eleven={one}
                  aria-pressed={shown === one}
                  onClick={() => setShown(one)}
                >
                  {words.elevens[one]}
                </button>
              ))}
            </div>
          )}
        </div>
        <TacticPitch
          label={formation === null ? words.elevens[shown] : formationName(formation)}
          spots={spots}
          picked={formation === null ? at : null}
          onPick={formation === null ? setPicked : undefined}
        />
        {formation === null ? (
          <AveragesRow average={average} phase={phase} onPhase={setPhase} />
        ) : (
          <p className="scout-note muted">{words.ownRoles}</p>
        )}
        <div className="tactic-foot">
          <label className="scout-check">
            <input
              type="checkbox"
              checked={withUnavailable}
              onChange={(e) => setWithUnavailable(e.currentTarget.checked)}
            />
            {words.withUnavailable}
          </label>
          {plan.leftOut.length > 0 && (
            <p className="muted">{words.leftOut(plan.leftOut.map((one) => `${one.name} (${why(one)})`).join(", "))}</p>
          )}
        </div>
      </div>

      <div className="planner-side">
        {formation === null ? (
          <PlaceRanking plan={plan} at={at} name={name} onPlan={onPlan} />
        ) : (
          <FormationEleven formation={formation} name={name} />
        )}
        <Formations plan={plan} tried={formation === null ? null : tried} onTry={setTried} />
        <Rotation plan={plan} name={name} />
        <p className="scout-note muted">{words.note}</p>
      </div>
    </div>
  );
}

/** A formation is told from the others by its positions: two shapes of a midfield can share the name. */
const formationKey = (one: FormationFit) => one.positions.join("-");

/** "4-2-3-1", with "DM" where its two midfielders sit in front of the defence. */
const formationName = (one: FormationFit) => (one.holding ? `${one.name} ${positionLabel("dm")}` : one.name);

/** Why a player was left out, in the squad's words: "injured, banned". */
const why = ({ injured, banned }: { injured: boolean; banned: boolean }) =>
  [injured && squadText.injured, banned && squadText.banned]
    .filter((word): word is string => typeof word === "string")
    .map((word) => word.toLocaleLowerCase())
    .join(", ");

/** A player of the squad by name: a button to his profile where the overview has him. */
function SquadName({
  pick,
  players,
  onOpen,
}: {
  pick: { uid: number; name: string };
  players: ReadonlyMap<number, PlayerSummary>;
  onOpen: (player: PlayerSummary) => void;
}) {
  const player = players.get(pick.uid);
  return player === undefined ? (
    <span className="tactic-name">{pick.name}</span>
  ) : (
    <button
      type="button"
      className="name-link tactic-name"
      aria-haspopup="dialog"
      title={text.openProfile}
      data-mini={`player:${pick.uid}`}
      onClick={() => onOpen(player)}
    >
      {pick.name}
    </button>
  );
}

/** The eleven's fit overall, with the ball and without it: each a button that shows the pitch by it. */
function AveragesRow({
  average,
  phase,
  onPhase,
}: {
  average: Averages;
  phase: Phase;
  onPhase: (phase: Phase) => void;
}) {
  return (
    <div className="tactic-phases" role="group" aria-label={words.phases.label}>
      {PHASES.map((one) => {
        const value = average[one];
        return (
          <button key={one} type="button" data-phase={one} aria-pressed={phase === one} onClick={() => onPhase(one)}>
            <span>{words.phases[one]}</span>
            <strong>{value === null ? text.none : oneDecimal(value)}</strong>
          </button>
        );
      })}
    </div>
  );
}

type Named = (pick: { uid: number; name: string }) => ReactNode;

/** Everyone who can play the place, best first: his fit with the ball and without it, where he plays, what would help. */
function PlaceRanking({
  plan,
  at,
  name,
  onPlan,
}: {
  plan: SquadPlan;
  at: number;
  name: Named;
  onPlan: (place: number) => void;
}) {
  const [all, setAll] = useState(false);
  const place: TacticSlot | undefined = plan.places[at]?.place;
  if (place === undefined) {
    return null;
  }
  const ranked = plan.ranked[at] ?? [];
  const listed = all ? ranked : ranked.slice(0, RANKED);
  const roles = rolesText([place.inPossession, place.outOfPossession]);
  return (
    <section className="tactic-place" data-index={at}>
      <div className="planner-head">
        <h3>
          {placeName(place)}
          {roles !== "" && <span className="planner-roles">{roles}</span>}
        </h3>
        <button type="button" className="scout-advice-button" onClick={() => onPlan(at)}>
          {words.sign}
        </button>
      </div>
      {ranked.length === 0 ? (
        <p className="empty planner-empty">{words.nobodyFits}</p>
      ) : (
        <table className="grid scout-grid tactic-grid">
          <thead>
            <tr>
              <th className="col-name">{text.columns.player}</th>
              <th>{text.columns.fit}</th>
              <th className="num tactic-col-phase" title={words.phases.fitIn}>
                {words.columns.fitIn}
              </th>
              <th className="num tactic-col-phase" title={words.phases.fitOut}>
                {words.columns.fitOut}
              </th>
              <th>{words.columns.plays}</th>
              <th title={words.raisesTitle}>{words.columns.raises}</th>
            </tr>
          </thead>
          <tbody>
            {listed.map((pick) => (
              <tr key={pick.uid} data-uid={pick.uid}>
                <td className="col-name">{name(pick)}</td>
                <td>
                  <FitBar fit={pick.fit} />
                </td>
                <td className="num tactic-col-phase">{pick.fitIn === null ? text.none : oneDecimal(pick.fitIn)}</td>
                <td className="num tactic-col-phase">{pick.fitOut === null ? text.none : oneDecimal(pick.fitOut)}</td>
                <td className="tactic-col-plays">
                  <Plays plan={plan} at={at} firstAt={pick.firstAt} secondAt={pick.secondAt} />
                </td>
                <td className="tactic-raises">
                  {pick.raises.map((raise) => (
                    <span key={raise.key} title={words.raise(attributeName(raise.key), raise.value, signedDecimal(raise.gain))}>
                      {attributeName(raise.key)} <span className="muted">{raise.value}</span>
                    </span>
                  ))}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {ranked.length > listed.length && (
        <button type="button" className="scout-more" onClick={() => setAll(true)}>
          {text.moreRows(ranked.length - listed.length)}
        </button>
      )}
    </section>
  );
}

const attributeName = (key: string) => ATTRIBUTE_LABELS[key as AttributeKey] ?? key;

/** Where a player plays in the elevens: in ink where it is here. */
function Plays({
  plan,
  at,
  firstAt,
  secondAt,
}: {
  plan: SquadPlan;
  at: number;
  firstAt: number | null;
  secondAt: number | null;
}) {
  const place = firstAt ?? secondAt;
  if (place === null) {
    return <span className="muted">{text.none}</span>;
  }
  const eleven = firstAt !== null ? words.elevens.first : words.elevens.second;
  return place === at ? (
    <span className="tactic-plays">{eleven}</span>
  ) : (
    <span className="muted">{`${eleven} · ${placeName(plan.places[place].place)}`}</span>
  );
}

/** A formation's best eleven, each with the roles that suit him best there. */
function FormationEleven({ formation, name }: { formation: FormationFit; name: Named }) {
  return (
    <section className="tactic-place">
      <div className="planner-head">
        <h3>{words.elevenOf(formationName(formation))}</h3>
      </div>
      <table className="grid scout-grid tactic-grid">
        <thead>
          <tr>
            <th>{text.opportunities.columns.position}</th>
            <th className="col-name">{text.columns.player}</th>
            <th>{text.columns.fit}</th>
            <th>{words.columns.roles}</th>
          </tr>
        </thead>
        <tbody>
          {formation.positions.map((position, index) => {
            const pick = formation.players[index];
            return (
              <tr key={index}>
                <td>{positionLabel(position)}</td>
                <td className="col-name">{pick === null ? <span className="muted">{words.nobody}</span> : name(pick)}</td>
                <td>{pick === null ? text.none : <FitBar fit={pick.fit} />}</td>
                <td className="tactic-roles">{pick === null ? "" : rolesText([pick.inPossession, pick.outOfPossession])}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </section>
  );
}

/** The formations by how well they suit the squad, best first; the one in use is marked. A click tries one. */
function Formations({
  plan,
  tried,
  onTry,
}: {
  plan: SquadPlan;
  tried: string | null;
  onTry: (key: string | null) => void;
}) {
  const [all, setAll] = useState(false);
  const current = plan.formations.findIndex((one) => one.current);
  // The one in use is listed whatever its place.
  const listed = plan.formations.filter((_, index) => all || index < FORMATIONS || index === current);
  const best = plan.formations[0];
  if (best === undefined) {
    return null;
  }
  return (
    <section className="tactic-formations">
      <h3>{words.formations}</h3>
      <p className="muted">
        {best.current ? words.formationKept(formationName(best)) : words.formationBest(formationName(best))}{" "}
        {words.ownRoles}
      </p>
      <ol>
        {listed.map((one) => {
          const key = formationKey(one);
          return (
            <li key={key}>
              <button type="button" data-formation={key} aria-pressed={tried === key} onClick={() => onTry(tried === key ? null : key)}>
                <span className="tactic-formation-name">
                  {formationName(one)}
                  {one.current && <span className="tag">{words.current}</span>}
                </span>
                <FitBar fit={one.average} />
                <span className="muted tactic-formation-second">{words.secondAverage(oneDecimal(one.secondAverage))}</span>
              </button>
            </li>
          );
        })}
      </ol>
      {listed.length < plan.formations.length && (
        <button type="button" className="scout-more" onClick={() => setAll(true)}>
          {text.moreRows(plan.formations.length - listed.length)}
        </button>
      )}
    </section>
  );
}

/** The players in neither eleven, each with the places he can play. */
function Rotation({ plan, name }: { plan: SquadPlan; name: Named }) {
  const [all, setAll] = useState(false);
  if (plan.rotation.length === 0) {
    return null;
  }
  const listed = all ? plan.rotation : plan.rotation.slice(0, SPARE);
  return (
    <section className="tactic-rotation">
      <h3>{words.rotation}</h3>
      <ul>
        {listed.map((one) => (
          <li key={one.uid} data-uid={one.uid}>
            {name(one)}
            <span className="muted">
              {one.places.length === 0
                ? words.noPlace
                : [...new Set(one.places.map((index) => placeName(plan.places[index].place)))].join(", ")}
            </span>
            {one.places.length > 0 && <FitBar fit={one.fit} />}
          </li>
        ))}
      </ul>
      {listed.length < plan.rotation.length && (
        <button type="button" className="scout-more" onClick={() => setAll(true)}>
          {text.moreRows(plan.rotation.length - listed.length)}
        </button>
      )}
    </section>
  );
}
