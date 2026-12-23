// "Youth quality": where the best young players come from. The nations by the game's own youth rating, or the clubs by
// what they put into their youngsters (facilities, coaching and recruitment), each with how many players of 19 or
// younger with a great potential it has now, and the best of them. A row's count looks for them among the wonderkids.

import { useEffect, useRef, useState } from "react";
import { describeError, formatNumber } from "./format";
import { InfoTip } from "./InfoTip";
import { CLUB_FACILITY_LABELS, fieldLabel, scoutingText } from "./labels";
import { ClubLogo, NationFlag, PICTURE_SIZE, WithPicture } from "./Picture";
import { youthQuality } from "./scoutApi";
import type { Talent, YouthQuality } from "./types";

const text = scoutingText.quality;

export type QualityView = "nations" | "clubs";

export const QUALITY_VIEWS: readonly QualityView[] = ["nations", "clubs"];

const PAGE = 50;

interface ScoutQualityProps {
  version: number;
  hidden: boolean;
  view: QualityView;
  onView: (view: QualityView) => void;
  /** The user's club and its nation, whose rows stand out. */
  club: number;
  nation: number | null;
  /** Looks for the wonderkids of a nation or of a club. */
  onFind: (from: { nation: number } | { club: { uid: number; name: string } }) => void;
  onOpenPlayer: (uid: number) => void;
}

export function ScoutQuality({
  version,
  hidden,
  view,
  onView,
  club,
  nation,
  onFind,
  onOpenPlayer,
}: ScoutQualityProps) {
  const [quality, setQuality] = useState<YouthQuality | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [shown, setShown] = useState(PAGE);
  useEffect(() => setShown(PAGE), [view]);

  // Read when the section is first shown, and again when it is shown after the game was read again.
  const readAt = useRef<string | null>(null);
  useEffect(() => {
    const now = `${version}:${club}`;
    if (hidden || readAt.current === now) {
      return;
    }
    readAt.current = now;
    youthQuality().then(
      (read) => {
        if (readAt.current === now) {
          setQuality(read);
          setError(null);
        }
      },
      (e) => {
        if (readAt.current === now) {
          readAt.current = null;
          setQuality(null);
          setError(describeError(e));
        }
      },
    );
  }, [version, club, hidden]);

  const rows = quality === null ? [] : quality[view];
  return (
    <div className="scout-quality" hidden={hidden}>
      <div className="scout-toolbar">
        <div className="scout-segmented" role="group" aria-label={text.views.label}>
          {QUALITY_VIEWS.map((option) => (
            <button
              key={option}
              type="button"
              data-view={option}
              aria-pressed={view === option}
              onClick={() => onView(option)}
            >
              {text.views[option]}
            </button>
          ))}
        </div>
        <span className="scout-how">
          <InfoTip label={text.how.label} note={text.how.note} />
          <span className="muted">{text.how.label}</span>
        </span>
      </div>
      {error && <div className="banner scout-banner">{error}</div>}
      {quality === null && error === null && <p className="empty">{scoutingText.reading}</p>}
      {quality !== null && view === "nations" && (
        <table className="grid scout-grid quality-grid">
          <thead>
            <tr>
              <th className="scout-col-rank">{scoutingText.columns.rank}</th>
              <th className="col-name">{text.columns.nation}</th>
              <th>{fieldLabel("nationalTeam", "youth_rating")}</th>
              <th className="num" title={text.talentsTitle}>
                {text.columns.talents}
              </th>
              <th>{text.columns.best}</th>
            </tr>
          </thead>
          <tbody>
            {quality.nations.slice(0, shown).map((row, index) => (
              <tr key={row.nationUid} data-uid={row.nationUid} data-own={row.nationUid === nation || undefined}>
                <td className="scout-col-rank">{formatNumber(index + 1)}</td>
                <td className="col-name">
                  <WithPicture picture={<NationFlag uid={row.nationUid} />}>{row.name}</WithPicture>
                </td>
                <td>
                  <span className="scout-fit">
                    <span className="scout-bar" aria-hidden="true">
                      <span className="quality-bar" style={{ width: `${Math.min(100, row.rating / 2)}%` }} />
                    </span>
                    <span className="num">{formatNumber(row.rating)}</span>
                  </span>
                </td>
                <Count count={row.talents} name={row.name} onFind={() => onFind({ nation: row.nationUid })} />
                <Best talents={row.best} onOpen={onOpenPlayer} />
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {quality !== null && view === "clubs" && (
        <table className="grid scout-grid quality-grid">
          <thead>
            <tr>
              <th className="scout-col-rank">{scoutingText.columns.rank}</th>
              <th className="col-name">{text.columns.club}</th>
              <th className="num">{CLUB_FACILITY_LABELS.youth_facilities}</th>
              <th className="num">{CLUB_FACILITY_LABELS.youth_coaching}</th>
              <th className="num">{CLUB_FACILITY_LABELS.youth_recruitment}</th>
              <th className="num" title={text.talentsTitle}>
                {text.columns.talents}
              </th>
              <th>{text.columns.best}</th>
            </tr>
          </thead>
          <tbody>
            {quality.clubs.slice(0, shown).concat(quality.clubs.slice(shown).filter((row) => row.uid === club)).map((row) => (
              <tr key={row.uid} data-uid={row.uid} data-own={row.uid === club || undefined}>
                <td className="scout-col-rank">{formatNumber(row.place)}</td>
                <td className="col-name">
                  <WithPicture picture={<ClubLogo uid={row.uid} name={row.name} size={PICTURE_SIZE.clubRowLogo} open />}>
                    <span>{row.name}</span>
                    {row.nation !== null && <span className="sub">{row.nation}</span>}
                  </WithPicture>
                </td>
                {[row.facilities, row.coaching, row.recruitment].map((value, i) => (
                  <td key={i} className="num">
                    {formatNumber(value)}
                  </td>
                ))}
                <Count
                  count={row.talents}
                  name={row.name}
                  onFind={() => onFind({ club: { uid: row.uid, name: row.name } })}
                />
                <Best talents={row.best} onOpen={onOpenPlayer} />
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {rows.length > shown && (
        <button type="button" className="scout-more" onClick={() => setShown(shown + PAGE)}>
          {scoutingText.moreRows(Math.min(PAGE, rows.length - shown))}
        </button>
      )}
    </div>
  );
}

/** How many talents a row has: a button that lists them. */
function Count({ count, name, onFind }: { count: number; name: string; onFind: () => void }) {
  return (
    <td className="num">
      {count === 0 ? (
        <span className="muted">0</span>
      ) : (
        <button type="button" className="name-link" aria-label={text.find(name)} title={text.find(name)} onClick={onFind}>
          {formatNumber(count)}
        </button>
      )}
    </td>
  );
}

/** The best talents of a row, each with his potential: buttons to their profiles. */
function Best({ talents, onOpen }: { talents: readonly Talent[]; onOpen: (uid: number) => void }) {
  return (
    <td className="quality-best">
      {talents.length === 0 && <span className="muted">{scoutingText.none}</span>}
      {talents.map((talent) => (
        <span key={talent.uid}>
          <button
            type="button"
            className="name-link"
            aria-haspopup="dialog"
            data-mini={`player:${talent.uid}`}
            title={scoutingText.openProfile}
            onClick={() => onOpen(talent.uid)}
          >
            {talent.name}
          </button>{" "}
          <span className="muted">{talent.potential}</span>
        </span>
      ))}
    </td>
  );
}
