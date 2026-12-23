// "Watch lists": the lists the user keeps of players, and what happened to them as the game's days went by. On the left
// the notices and the lists, each a button; beside them the one picked. A list is filled by hand or keeps itself: the
// club's loanees, its contracts that end within a year, a club's youngsters. Everything here is the app's own: nothing
// of it is written to the game.

import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { call } from "./api";
import { describeError, formatDate, formatNumber, formatPercent } from "./format";
import { positionLabel, scoutingText } from "./labels";
import { PlayerSearch } from "./PlayerSearch";
import { ClubLine, PlayerName, RowActions, shortMoney, signed } from "./ScoutParts";
import type { PlayerSummary, WatchedRow, WatchList, WatchNotice } from "./types";
import { deleteWatchList, readNotices, renameWatchList, useWatch, watchPlayers } from "./watch";
import { NewListDialog } from "./WatchMenu";

const text = scoutingText.watch;

/** The longest name a list takes (see WatchMenu.tsx). */
const LONGEST_NAME = 60;

/** A contract that ends within this many days stands out: the days a notice tells of (see watch.rs). */
const ENDING = 183;

/** How many of its players a notice names; the rest are counted. */
const NAMED = 10;

/** What is shown beside the lists: the notices, or a list by its number. */
export type WatchShown = "notices" | number;

interface ScoutWatchProps {
  version: number;
  shown: WatchShown;
  onShow: (shown: WatchShown) => void;
  onOpen: (player: PlayerSummary) => void;
  onOpenUid: (uid: number) => void;
  onSimilar: (player: PlayerSummary) => void;
  onPlan: (player: PlayerSummary) => void;
}

export function ScoutWatch({ version, shown, onShow, onOpen, onOpenUid, onSimilar, onPlan }: ScoutWatchProps) {
  const { lists, notices, unread, kept } = useWatch();
  const [making, setMaking] = useState(false);
  const list = lists.find((one) => one.id === shown);

  if (!kept) {
    return <p className="note">{text.noCareer}</p>;
  }
  return (
    <div className="scout-watch">
      <nav className="watch-nav" aria-label={text.nav}>
        <button
          type="button"
          data-list="notices"
          aria-pressed={list === undefined}
          onClick={() => onShow("notices")}
        >
          <span>{text.notices}</span>
          {unread > 0 && <span className="scout-badge watch-unread">{formatNumber(unread)}</span>}
        </button>
        <h3>{text.lists}</h3>
        {lists.map((one) => (
          <button
            key={one.id}
            type="button"
            data-list={one.id}
            aria-pressed={one === list}
            onClick={() => onShow(one.id)}
          >
            <span>{one.name}</span>
            <span className="scout-badge">{formatNumber(one.count)}</span>
          </button>
        ))}
        <button type="button" className="watch-new" aria-haspopup="dialog" onClick={() => setMaking(true)}>
          {text.newList}
        </button>
      </nav>
      <div className="watch-side">
        {list === undefined ? (
          <Notices notices={notices} lists={lists} unread={unread} onOpen={onOpenUid} onList={onShow} />
        ) : (
          <ListView
            key={list.id}
            list={list}
            version={version}
            onOpen={onOpen}
            onSimilar={onSimilar}
            onPlan={onPlan}
            onGone={() => onShow("notices")}
          />
        )}
      </div>
      {making && (
        <NewListDialog
          onClose={(made) => {
            setMaking(false);
            if (made !== null) {
              onShow(made);
            }
          }}
        />
      )}
    </div>
  );
}

/** What happened to the players of the lists, the newest first. */
function Notices({
  notices,
  lists,
  unread,
  onOpen,
  onList,
}: {
  notices: readonly WatchNotice[];
  lists: readonly WatchList[];
  unread: number;
  onOpen: (uid: number) => void;
  onList: (list: number) => void;
}) {
  const [failure, setFailure] = useState<string | null>(null);
  const mark = (ids: number[] | null, clear = false) =>
    readNotices(ids, clear).then(
      () => setFailure(null),
      (e) => setFailure(describeError(e)),
    );
  return (
    <>
      <div className="watch-head">
        <h3>{text.notices}</h3>
        <div className="watch-tools">
          <button type="button" disabled={unread === 0} onClick={() => void mark(null)}>
            {text.markRead}
          </button>
          <button type="button" disabled={notices.length === 0} onClick={() => void mark(null, true)}>
            {text.clear}
          </button>
        </div>
      </div>
      {failure !== null && <div className="banner scout-banner">{failure}</div>}
      {notices.length === 0 ? (
        <div className="watch-empty">
          <p>{text.noNotices}</p>
          <p className="muted">{text.noNoticesHint}</p>
        </div>
      ) : (
        <ol className="watch-notices">
          {notices.map((notice) => {
            const words = text.kinds[notice.kind];
            const [first] = notice.players;
            const list = lists.find((one) => one.id === notice.list);
            const single = notice.count === 1 && first !== undefined;
            return (
              <li key={notice.id} data-kind={notice.kind} data-unread={!notice.read || undefined}>
                <div className="watch-notice-head">
                  <strong>
                    {single
                      ? words.one(shownAmount(notice.kind, first.amount), first.club ?? "")
                      : words.many(formatNumber(notice.count), first === undefined ? "" : formatNumber(first.amount))}
                  </strong>
                  <span className="muted">
                    {formatDate(notice.date)}
                    {list !== undefined && (
                      <>
                        {" · "}
                        <button type="button" className="link-button" onClick={() => onList(list.id)}>
                          {list.name}
                        </button>
                      </>
                    )}
                  </span>
                  {!notice.read && (
                    <button type="button" className="watch-read" onClick={() => void mark([notice.id])}>
                      {text.read}
                    </button>
                  )}
                </div>
                <p className="watch-notice-players">
                  {notice.players.slice(0, NAMED).map((player) => (
                    <span key={player.uid}>
                      <button
                        type="button"
                        className="name-link"
                        aria-haspopup="dialog"
                        data-mini={`player:${player.uid}`}
                        onClick={() => onOpen(player.uid)}
                      >
                        {player.name}
                      </button>
                      {!single && (
                        <span className="muted">
                          {" "}
                          {[
                            notice.kind === "moved" ? null : words.amount(shownAmount(notice.kind, player.amount)),
                            player.club,
                          ]
                            .filter(Boolean)
                            .join(" · ")}
                        </span>
                      )}
                    </span>
                  ))}
                  {notice.count > Math.min(NAMED, notice.players.length) && (
                    <span className="muted">
                      {text.andMore(notice.count - Math.min(NAMED, notice.players.length))}
                    </span>
                  )}
                </p>
              </li>
            );
          })}
        </ol>
      )}
      <p className="scout-note muted">{text.note}</p>
    </>
  );
}

/** A notice's amount as its words take it: a percentage for a value, a number for the rest. */
const shownAmount = (kind: WatchNotice["kind"], amount: number) =>
  kind === "valueUp" || kind === "valueDown" ? formatPercent(Math.abs(amount)) : formatNumber(amount);

/** A list: its name, its players with what changed since each was added, and what is done with it. */
function ListView({
  list,
  version,
  onOpen,
  onSimilar,
  onPlan,
  onGone,
}: {
  list: WatchList;
  version: number;
  onOpen: (player: PlayerSummary) => void;
  onSimilar: (player: PlayerSummary) => void;
  onPlan: (player: PlayerSummary) => void;
  onGone: () => void;
}) {
  const [rows, setRows] = useState<WatchedRow[] | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [leaving, setLeaving] = useState(false);
  const { revision } = useWatch();
  const seq = useRef(0);
  useEffect(() => {
    const mine = ++seq.current;
    call<WatchedRow[]>("watch_list", { list: list.id }).then(
      (read) => {
        if (mine === seq.current) {
          setRows(read);
          setFailure(null);
        }
      },
      (e) => mine === seq.current && setFailure(describeError(e)),
    );
    return () => {
      seq.current += 1;
    };
  }, [list.id, version, revision]);
  const run = (task: Promise<unknown>, then?: () => void) =>
    task.then(
      () => {
        setFailure(null);
        then?.();
      },
      (e) => setFailure(describeError(e)),
    );
  const own = useMemo(() => new Set(list.uids), [list.uids]);

  return (
    <>
      <div className="watch-head">
        {renaming === null ? (
          <h3>{list.name}</h3>
        ) : (
          <form
            className="watch-rename"
            onSubmit={(event) => {
              event.preventDefault();
              void run(renameWatchList(list.id, renaming), () => setRenaming(null));
            }}
          >
            <input
              autoFocus
              aria-label={text.name}
              value={renaming}
              maxLength={LONGEST_NAME}
              data-takes-escape=""
              onChange={(event) => setRenaming(event.currentTarget.value)}
              onKeyDown={(event) => event.key === "Escape" && setRenaming(null)}
            />
            <button type="submit" className="primary" disabled={renaming.trim() === ""}>
              {text.save}
            </button>
          </form>
        )}
        <div className="watch-tools">
          {renaming === null && (
            <button type="button" onClick={() => setRenaming(list.name)}>
              {text.rename}
            </button>
          )}
          <button
            type="button"
            className="danger"
            onBlur={() => setLeaving(false)}
            onClick={() => (leaving ? void run(deleteWatchList(list.id), onGone) : setLeaving(true))}
          >
            {leaving ? text.deleteSure : text.delete}
          </button>
        </div>
      </div>
      {list.keeps === null ? (
        <div className="watch-add">
          <PlayerSearch
            label={text.add}
            placeholder={text.add}
            onPick={(player) => void run(watchPlayers(list.id, [player.uid], "add"))}
          />
        </div>
      ) : (
        <p className="muted watch-kept">{text.keeps[list.keeps.of](list.club ?? "")}</p>
      )}
      {failure !== null && <div className="banner scout-banner">{failure}</div>}
      {rows === null && failure === null && <p className="empty">{scoutingText.reading}</p>}
      {rows !== null && rows.length === 0 && <p className="empty">{list.keeps === null ? text.empty : text.emptyKept}</p>}
      {rows !== null && rows.length > 0 && (
        <table className="grid scout-grid watch-grid">
          <thead>
            <tr>
              <th className="col-name">{scoutingText.columns.player}</th>
              <th>{scoutingText.opportunities.columns.position}</th>
              <th className="num" title={text.sinceTitle}>
                {scoutingText.columns.ca}
              </th>
              <th className="num">{scoutingText.columns.pa}</th>
              <th className="num" title={text.latelyTitle}>
                {text.columns.lately}
              </th>
              <th className="num" title={text.sinceTitle}>
                {scoutingText.columns.value}
              </th>
              <th className="num">{scoutingText.departures.columns.contract}</th>
              <th className="scout-col-actions">
                <span className="sr-only">{scoutingText.actions.column}</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <ListRow
                key={row.uid}
                row={row}
                onOpen={onOpen}
                onSimilar={onSimilar}
                onPlan={onPlan}
                onRemove={
                  own.has(row.uid) ? () => void run(watchPlayers(list.id, [row.uid], "remove")) : undefined
                }
              />
            ))}
          </tbody>
        </table>
      )}
    </>
  );
}

function ListRow({
  row,
  onOpen,
  onSimilar,
  onPlan,
  onRemove,
}: {
  row: WatchedRow;
  onOpen: (player: PlayerSummary) => void;
  onSimilar: (player: PlayerSummary) => void;
  onPlan: (player: PlayerSummary) => void;
  onRemove?: () => void;
}) {
  const { player } = row;
  const remove: ReactNode = onRemove && (
    <button
      type="button"
      className="icon-button"
      data-action="remove"
      aria-label={text.removeLabel(row.name)}
      title={text.remove}
      onClick={onRemove}
    >
      <svg viewBox="0 0 20 20" aria-hidden="true">
        <path d="M5.5 5.5l9 9M14.5 5.5l-9 9" />
      </svg>
    </button>
  );
  if (player === null) {
    return (
      <tr data-uid={row.uid}>
        <td className="col-name muted">{row.name}</td>
        <td colSpan={6} className="muted">
          {text.goneFromSave}
        </td>
        <td className="scout-col-actions">
          <div className="scout-row-actions">{remove}</div>
        </td>
      </tr>
    );
  }
  return (
    <tr data-uid={row.uid}>
      <td className="col-name">
        <PlayerName
          player={player}
          onOpen={onOpen}
          sub={
            <span className="planner-sub">
              {player.age !== null && <span>{scoutingText.compare.age(player.age)}</span>}
              <ClubLine player={player} owner={null} />
            </span>
          }
        />
      </td>
      <td className="scout-youth-positions">{player.positions.slice(0, 2).map(positionLabel).join(" ")}</td>
      <td className="num scout-ca">
        {player.currentAbility}
        <Delta points={row.gained} shown={signed} />
      </td>
      <td className="num">{player.potentialAbility}</td>
      <td className="num">{row.gainedLately === null ? scoutingText.none : row.gainedLately === 0 ? "0" : signed(row.gainedLately)}</td>
      <td className="num">
        {player.value === null || player.value <= 0 ? scoutingText.none : shortMoney(player.value)}
        <Delta points={row.valueChange} shown={(percent) => formatPercent(percent, { signDisplay: "exceptZero" })} />
      </td>
      <td className="num" data-risk={row.contractDays !== null && row.contractDays <= ENDING ? "high" : undefined}>
        {player.contractExpires === null ? scoutingText.none : formatDate(player.contractExpires)}
      </td>
      <td className="scout-col-actions">
        <div className="scout-row-actions">
          <RowActions player={player} compact onSimilar={() => onSimilar(player)} onPlan={row.own ? undefined : () => onPlan(player)} />
          {remove}
        </div>
      </td>
    </tr>
  );
}

/** What a figure moved by since the player was added; nothing while it has not, or where it is not known. */
function Delta({ points, shown }: { points: number | null; shown: (points: number) => string }) {
  return points === null || points === 0 ? null : (
    <span className={`scout-delta ${points > 0 ? "up" : "down"}`} title={text.sinceTitle}>
      {shown(points)}
    </span>
  );
}
