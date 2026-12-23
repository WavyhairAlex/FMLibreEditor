// Wonderkids weighed against each other: up to three side by side, each with the ability expected of him over the next
// five years and the band it may fall in, how likely he is to come near his potential, and what his character adds or
// takes; over them, in words, who is likely to be the better one and what the greater potential of another is up
// against. The figures are the editor's estimates, for the training ground of the user's club.

import { type CSSProperties, useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Ability } from "./Ability";
import { describeError, formatPercent } from "./format";
import { positionLabel, scoutingText, traitLabel } from "./labels";
import { OutlookChart, scaleOf } from "./OutlookChart";
import { ClubLogo, PersonFace, PICTURE_SIZE, WithPicture } from "./Picture";
import { weighProspects } from "./scoutApi";
import { CompareCell as Cell, CompareHeading as Heading, CompareRow as Row } from "./ScoutCompare";
import { oneDecimal, shortMoney, signed, signedDecimal } from "./ScoutParts";
import { chanceLevel, injuryRisk } from "./ScoutWonderkids";
import type { Outlook, WeighedProspect, Wonderkid } from "./types";
import { useModal } from "./useModal";

const text = scoutingText.prospects;
const words = scoutingText.wonderkids;
const future = scoutingText.future;

/** What decides a player's growth, in the order the table tells it: as an effect names it, and as his character does. */
const TRAITS = [
  ["professionalism", "professionalism"],
  ["determination", "determination"],
  ["ambition", "ambition"],
  ["natural_fitness", "naturalFitness"],
] as const;

/** A trait that costs or adds less than this in five years is not worth a sentence. */
const WORTH_TELLING = 2;

/** Of two whose odds lie this near to even, neither is called the better one. */
const EVEN = 5;

/** The greater potential of a player is told against his chance of it when that is this much smaller than the other's. */
const LESS_LIKELY = 10;

interface Entry {
  kid: Wonderkid;
  weighed: WeighedProspect;
}

/** The ability expected of a player at the end of the years looked ahead. */
const expectedOf = ({ years }: Outlook) => years[years.length - 1]?.expected ?? 0;

export function ScoutProspects({ kids, onClose }: { kids: readonly Wonderkid[]; onClose: () => void }) {
  const titleId = useId();
  const dialog = useRef<HTMLDivElement>(null);
  useModal(dialog, true, onClose);
  useEffect(() => {
    dialog.current?.focus();
  }, []);

  const [weighed, setWeighed] = useState<WeighedProspect[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const key = kids.map((kid) => kid.player.uid).join(",");
  useEffect(() => {
    let live = true;
    weighProspects(key.split(",").map(Number)).then(
      (read) => live && setWeighed(read),
      (e) => live && setError(describeError(e)),
    );
    return () => {
      live = false;
    };
  }, [key]);

  const entries: Entry[] = kids.flatMap((kid) => {
    const found = weighed?.find((one) => one.uid === kid.player.uid);
    return found === undefined ? [] : [{ kid, weighed: found }];
  });
  const scale = scaleOf(
    entries.map(({ kid: { player }, weighed: { outlook } }) => ({
      now: player.currentAbility,
      potential: player.potentialAbility,
      outlook,
    })),
  );

  return createPortal(
    <div
      className="modal-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) {
          event.preventDefault();
        }
      }}
    >
      <div
        ref={dialog}
        className="modal compare-dialog scout-compare prospects"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        aria-busy={(weighed === null && error === null) || undefined}
        tabIndex={-1}
      >
        <header className="modal-head">
          <h2 id={titleId}>{text.title}</h2>
        </header>
        <div className="modal-body">
          {error && <div className="banner scout-banner">{error}</div>}
          {weighed === null && error === null && <p className="compare-status">{scoutingText.compare.loading}</p>}
          {entries.length > 0 && (
            <>
              <Verdict entries={entries} order={weighed?.map((one) => one.uid) ?? []} />
              <div className="compare-wrap" role="region" aria-label={text.title} tabIndex={0}>
                <table
                  className="compare-grid scout-compare-grid"
                  style={{ "--columns": entries.length } as CSSProperties}
                >
                  <thead>
                    <tr>
                      <td className="compare-corner" />
                      {entries.map(({ kid }) => (
                        <Head key={kid.player.uid} kid={kid} />
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    <tr>
                      <th scope="row">{text.ahead}</th>
                      {entries.map(({ kid: { player }, weighed: { outlook } }) => (
                        <Cell key={player.uid}>
                          <OutlookChart
                            name={player.name}
                            now={player.currentAbility}
                            potential={player.potentialAbility}
                            outlook={outlook}
                            scale={scale}
                          />
                        </Cell>
                      ))}
                    </tr>
                    <Row label={text.inFive}>
                      {entries.map(({ kid: { player }, weighed: { outlook } }) => {
                        const last = outlook.years[outlook.years.length - 1];
                        return (
                          <Cell key={player.uid} best={expectedOf(outlook) === Math.max(...entries.map((e) => expectedOf(e.weighed.outlook)))}>
                            <span className="compare-figure">{last?.expected ?? scoutingText.none}</span>
                            {last && <span className="sub">{text.between(last.low, last.high)}</span>}
                          </Cell>
                        );
                      })}
                    </Row>
                    <Row label={text.chance} title={words.chanceTitle}>
                      {entries.map(({ kid: { player }, weighed: { outlook } }) => (
                        <Cell key={player.uid}>
                          <span className={`scout-probability ${chanceLevel(outlook.chance)}`}>
                            {formatPercent(outlook.chance)}
                          </span>
                        </Cell>
                      ))}
                    </Row>
                    <Row label={text.pace}>
                      {entries.map(({ kid: { player }, weighed: { outlook } }) => (
                        <Cell key={player.uid}>{outlook.pace === null ? scoutingText.none : formatPercent(outlook.pace)}</Cell>
                      ))}
                    </Row>
                  </tbody>
                  <tbody>
                    <Heading title={text.decides} span={entries.length + 1} />
                    {TRAITS.map(([key, trait]) => (
                      <Row key={key} label={traitLabel(key)}>
                        {entries.map(({ kid: { player }, weighed: { character, outlook } }) => (
                          <Cell key={player.uid}>
                            <span className="compare-figure">{character[trait]}</span>
                            <Points points={outlook.effects.find((effect) => effect.key === key)?.points ?? 0} />
                          </Cell>
                        ))}
                      </Row>
                    ))}
                    {entries.some(({ weighed: { outlook } }) => outlook.recent !== null) && (
                      <Row label={future.recent} title={future.recentTitle}>
                        {entries.map(({ kid: { player }, weighed: { outlook: { recent } } }) => (
                          <Cell key={player.uid}>
                            {recent === null ? (
                              scoutingText.none
                            ) : (
                              <>
                                <span className="compare-figure">{future.gainedIn(signed(recent.gained), recent.months)}</span>
                                <Points points={recent.points} />
                              </>
                            )}
                          </Cell>
                        ))}
                      </Row>
                    )}
                    <Row label={words.columns.injury}>
                      {entries.map(({ kid: { player }, weighed: { character } }) => {
                        const risk = injuryRisk(character);
                        return (
                          <Cell key={player.uid}>
                            <span data-risk={risk}>{words.injury[risk]}</span>{" "}
                            <span className="muted">{character.injuryProneness}</span>
                          </Cell>
                        );
                      })}
                    </Row>
                  </tbody>
                  <tbody>
                    <Heading title={text.money} span={entries.length + 1} />
                    <Row label={scoutingText.columns.fee}>
                      {entries.map(({ kid }) => (
                        <Cell key={kid.player.uid}>
                          {kid.own ? words.own : kid.fee === null ? scoutingText.none : shortMoney(kid.fee)}
                        </Cell>
                      ))}
                    </Row>
                    <Row label={text.worthThen}>
                      {entries.map(({ kid }) => (
                        <Cell key={kid.player.uid}>
                          {kid.valueAhead === null ? scoutingText.none : shortMoney(kid.valueAhead)}
                        </Cell>
                      ))}
                    </Row>
                    <Row label={words.columns.profit}>
                      {entries.map(({ kid }) => (
                        <Cell key={kid.player.uid}>
                          {kid.profit === null
                            ? scoutingText.none
                            : `${kid.profit > 0 ? "+" : ""}${shortMoney(kid.profit)}`}
                        </Cell>
                      ))}
                    </Row>
                  </tbody>
                </table>
              </div>
              <p className="scout-note muted">{words.note}</p>
            </>
          )}
        </div>
        <footer className="modal-foot">
          <button type="button" onClick={onClose}>
            {scoutingText.compare.close}
          </button>
        </footer>
      </div>
    </div>,
    document.body,
  );
}

/** What a trait adds or takes in five years, after its value. */
function Points({ points }: { points: number }) {
  return Math.abs(points) < 0.05 ? null : (
    <span className={`scout-delta ${points > 0 ? "up" : "down"}`} title={text.pointsTitle}>
      {signedDecimal(points)}
    </span>
  );
}

/** The players in words: who is likely the better one, and what stands between another and his greater potential. */
function Verdict({ entries, order }: { entries: Entry[]; order: number[] }) {
  const [best, ...others] = [...entries].sort((a, b) => expectedOf(b.weighed.outlook) - expectedOf(a.weighed.outlook));
  const outlook = best.weighed.outlook;
  const last = outlook.years[outlook.years.length - 1];
  const years = last?.years ?? 0;
  /** The trait that costs him most, or adds most, in a sentence; nothing where none is worth one. */
  const trait = ({ kid, weighed }: Entry, most: "costs" | "adds") => {
    const signedBy = most === "costs" ? -1 : 1;
    const effect = [...weighed.outlook.effects].sort((a, b) => signedBy * (b.points - a.points))[0];
    return effect === undefined || signedBy * effect.points < WORTH_TELLING
      ? null
      : text[most](
          kid.player.name,
          traitLabel(effect.key),
          effect.value,
          oneDecimal(Math.abs(effect.points)),
        );
  };
  // A paragraph for each he is weighed against.
  const told =
    others.length === 0
      ? [
          [
            last && text.alone(years, last.expected, last.low, last.high),
            text.reaches(formatPercent(outlook.chance), best.kid.player.potentialAbility),
            trait(best, "costs"),
            trait(best, "adds"),
          ],
        ]
      : others.map((other) => {
          const odds = best.weighed.better[order.indexOf(other.kid.player.uid)] ?? null;
          // The one with the greater potential, and the one he is weighed against.
          const [greater, lesser] =
            other.kid.player.potentialAbility > best.kid.player.potentialAbility ? [other, best] : [best, other];
          const more = greater.kid.player.potentialAbility - lesser.kid.player.potentialAbility;
          const [chance, against] = [greater.weighed.outlook.chance, lesser.weighed.outlook.chance];
          const risky = more > 0 && against - chance >= LESS_LIKELY;
          return [
            text.versus(
              years,
              `${best.kid.player.name} ${expectedOf(outlook)}`,
              `${other.kid.player.name} ${expectedOf(other.weighed.outlook)}`,
            ),
            odds !== null &&
              (Math.abs(odds - 50) <= EVEN
                ? text.even
                : text.odds(best.kid.player.name, other.kid.player.name, formatPercent(odds))),
            risky &&
              text.risk(
                greater.kid.player.name,
                more,
                formatPercent(chance),
                lesser.kid.player.name,
                formatPercent(against),
              ),
            trait(risky ? greater : other, "costs"),
            risky && trait(lesser, "adds"),
          ];
        });
  return (
    <div className="prospects-verdict">
      {told.map((sentences, at) => (
        <p key={at}>{sentences.filter((sentence) => typeof sentence === "string").join(" ")}</p>
      ))}
    </div>
  );
}

function Head({ kid: { player, position } }: { kid: Wonderkid }) {
  return (
    <th scope="col" className="compare-head">
      <div className="compare-head-box">
        <PersonFace uid={player.uid} name={player.name} size={PICTURE_SIZE.columnFace} shirt club={player.clubUid} />
        <div className="compare-name">{player.name}</div>
        <div className="compare-club">
          {player.club === null || player.clubUid === null ? (
            <span className="muted">{scoutingText.freeAgent}</span>
          ) : (
            <WithPicture inline picture={<ClubLogo uid={player.clubUid} name={player.club} size={PICTURE_SIZE.textLogo} />}>
              {player.club}
            </WithPicture>
          )}
        </div>
        <div className="compare-age">
          {[player.age === null ? null : scoutingText.compare.age(player.age), positionLabel(position)]
            .filter(Boolean)
            .join(" · ")}
        </div>
        <div className="compare-abilities">
          <abbr title={scoutingText.sortNames.ca}>{scoutingText.columns.ca}</abbr>
          <Ability value={player.currentAbility} />
          <abbr title={scoutingText.sortNames.pa}>{scoutingText.columns.pa}</abbr>
          <Ability value={player.potentialAbility} />
        </div>
      </div>
    </th>
  );
}
