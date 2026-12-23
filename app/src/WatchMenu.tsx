// Putting players in watch lists: the menu with the career's lists, each ticked while the players are in it, and the
// small dialog that makes a new list. The rows of the Scouting tab open the menu from their three dots, and a profile
// from the button after its star.

import { useEffect, useId, useRef, useState, type FormEvent, type MouseEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { ClubSearch } from "./ClubSearch";
import { describeError } from "./format";
import { moveText, scoutingText } from "./labels";
import { RowMenu, type RowMenuItem } from "./RowMenu";
import type { WatchKeeps } from "./types";
import { useModal } from "./useModal";
import { createWatchList, saySomething, useWatch, watchPlayers } from "./watch";

const text = scoutingText.watch;

/** The longest name a list takes, as a career's name does (see `clean_name` in careers.rs). */
const LONGEST_NAME = 60;

/** A player the menu is for. */
export interface Watchable {
  uid: number;
  name: string;
}

/** Where a menu opens, in the window's coordinates. */
interface Point {
  x: number;
  y: number;
}

interface ListsMenuProps extends Point {
  players: readonly Watchable[];
  items: readonly RowMenuItem[];
  onNew: () => void;
  onClose: (refocus: boolean) => void;
}

/** What the menu offers besides, then the lists the user fills, and a new one; those that keep themselves are left out. */
function ListsMenu({ x, y, players, items, onNew, onClose }: ListsMenuProps) {
  const { lists, kept } = useWatch();
  const uids = players.map((player) => player.uid);
  const own = lists.filter((list) => list.keeps === null);
  const put = async (list: number, name: string, held: boolean) => {
    try {
      await watchPlayers(list, uids, held ? "remove" : "add");
      saySomething(held ? text.takenOut(name) : text.putIn(name));
    } catch (e) {
      saySomething(describeError(e));
    }
  };
  return (
    <RowMenu
      x={x}
      y={y}
      label={text.menu}
      items={[
        ...items,
        ...own.map((list, at): RowMenuItem => {
          const held = uids.every((uid) => list.uids.includes(uid));
          return {
            id: `list-${list.id}`,
            label: list.name,
            checked: held,
            heading: at === 0 ? text.menu : undefined,
            run: () => void put(list.id, list.name, held),
          };
        }),
        {
          id: "new-list",
          label: text.addToNew,
          title: kept ? undefined : text.noCareer,
          waiting: !kept,
          dialog: true,
          heading: own.length === 0 ? text.menu : undefined,
          run: onNew,
        },
      ]}
      onClose={onClose}
    />
  );
}

/**
 * The menu of the watch lists: `open` shows it at a point for some players, with what else it offers first, and
 * `element` is drawn with whatever opens it. Closed, it gives the focus back to what had it.
 */
export function useWatchMenu() {
  const [opened, setOpened] = useState<(Point & { players: readonly Watchable[]; items: readonly RowMenuItem[] }) | null>(
    null,
  );
  const [naming, setNaming] = useState<readonly Watchable[] | null>(null);
  const before = useRef<HTMLElement | null>(null);
  const refocus = () => before.current?.focus();

  const element: ReactNode = (
    <>
      {opened && (
        <ListsMenu
          {...opened}
          onNew={() => setNaming(opened.players)}
          onClose={(back) => {
            setOpened(null);
            if (back) {
              refocus();
            }
          }}
        />
      )}
      {naming && (
        <NewListDialog
          players={naming}
          onClose={() => {
            setNaming(null);
            refocus();
          }}
        />
      )}
    </>
  );
  return {
    isOpen: opened !== null,
    open: (at: Point, players: readonly Watchable[], items: readonly RowMenuItem[] = []) => {
      before.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      setOpened({ ...at, players, items });
    },
    element,
  };
}

/** Under a button, at its start: where its menu opens. */
const below = (event: MouseEvent<HTMLElement>): Point => {
  const { left, bottom } = event.currentTarget.getBoundingClientRect();
  return { x: left, y: bottom + 2 };
};

/** The three dots at the end of a row: `items`, and the watch lists. */
export function MoreButton({ player, items }: { player: Watchable; items: readonly RowMenuItem[] }) {
  const menu = useWatchMenu();
  return (
    <>
      <button
        type="button"
        className="icon-button"
        data-action="more"
        aria-haspopup="menu"
        aria-expanded={menu.isOpen}
        aria-label={text.moreLabel(player.name)}
        title={text.more}
        onClick={(event) => menu.open(below(event), [player], items)}
      >
        <svg className="filled" viewBox="0 0 20 20" aria-hidden="true">
          <circle cx="4.5" cy="10" r="1.6" />
          <circle cx="10" cy="10" r="1.6" />
          <circle cx="15.5" cy="10" r="1.6" />
        </svg>
      </button>
      {menu.element}
    </>
  );
}

/** The button after the star of a player's profile: the watch lists. */
export function WatchButton({ player }: { player: Watchable }) {
  const menu = useWatchMenu();
  const { lists } = useWatch();
  const watched = lists.some((list) => list.uids.includes(player.uid));
  return (
    <>
      <button
        type="button"
        className="icon-button watch-button"
        aria-haspopup="menu"
        aria-expanded={menu.isOpen}
        aria-label={text.menu}
        data-tip={text.menu}
        data-on={watched || undefined}
        onClick={(event) => menu.open(below(event), [player])}
      >
        <svg viewBox="0 0 20 20" aria-hidden="true">
          <path d="M3 5.5h9M3 10h6M3 14.5h6M14.5 9.5v7M11 13h7" />
        </svg>
      </button>
      {menu.element}
    </>
  );
}

/** What can fill a new list: the user, or the list itself. */
type Filled = "hand" | WatchKeeps["of"];

const FILLED: readonly Filled[] = ["hand", "contracts", "loans", "youth"];

interface NewListDialogProps {
  /** The players it starts with: then it is one the user fills, and the dialog asks for its name alone. */
  players?: readonly Watchable[];
  /** Called with the number of the list made, if one was. */
  onClose: (made: number | null) => void;
}

/** The New watch list dialog: what fills the list, and its name. */
export function NewListDialog({ players = [], onClose }: NewListDialogProps) {
  const base = useId();
  const id = (part: string) => `${base}-${part}`;
  const dialog = useRef<HTMLDivElement>(null);
  const nameInput = useRef<HTMLInputElement>(null);
  const alive = useRef(true);
  const [filled, setFilled] = useState<Filled>("hand");
  const [club, setClub] = useState<Watchable | null>(null);
  // The name as typed; until it is, the one that goes with what fills the list.
  const [typed, setTyped] = useState<string | null>(null);
  const [making, setMaking] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);

  useModal(dialog, !making, () => onClose(null));
  useEffect(() => {
    alive.current = true;
    nameInput.current?.focus();
    return () => {
      alive.current = false;
    };
  }, []);

  const usual =
    filled === "hand" ? "" : filled === "youth" ? (club === null ? "" : text.names.youth(club.name)) : text.names[filled];
  const name = typed ?? usual;
  const ready = name.trim() !== "" && (filled !== "youth" || club !== null);

  const make = async (event: FormEvent) => {
    event.preventDefault();
    if (making || !ready) {
      return;
    }
    setMaking(true);
    setFailure(null);
    const keeps: WatchKeeps | null =
      filled === "hand" ? null : filled === "youth" ? { of: filled, club: club?.uid ?? 0 } : { of: filled };
    try {
      onClose(
        await createWatchList(
          name.trim(),
          keeps,
          players.map((player) => player.uid),
        ),
      );
    } catch (e) {
      if (alive.current) {
        setFailure(describeError(e));
        setMaking(false);
      }
    }
  };

  return createPortal(
    // A click beside the dialog does nothing, and keeps focus where it is.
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
        className="modal move-dialog watch-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={id("title")}
        aria-busy={making || undefined}
        tabIndex={-1}
      >
        <header className="modal-head">
          <h2 id={id("title")}>{text.newList}</h2>
        </header>
        <form id={id("form")} className="modal-body name-form" onSubmit={(event) => void make(event)}>
          {players.length === 0 && (
            <fieldset className="watch-fills">
              <legend>{text.fills}</legend>
              {FILLED.map((kind) => (
                <label key={kind} className="scout-check">
                  <input
                    type="radio"
                    name={id("fills")}
                    value={kind}
                    checked={filled === kind}
                    onChange={() => setFilled(kind)}
                  />
                  {text.filledBy[kind]}
                </label>
              ))}
            </fieldset>
          )}
          {filled === "youth" &&
            (club === null ? (
              <ClubSearch label={text.youthClub} onPick={(picked) => setClub(picked)} onCancel={() => setFilled("hand")} />
            ) : (
              <p className="watch-club">
                {club.name}
                <button type="button" className="link-button" onClick={() => setClub(null)}>
                  {text.otherClub}
                </button>
              </p>
            ))}
          <div className="name-field">
            <label htmlFor={id("name")}>{text.name}</label>
            <input
              ref={nameInput}
              id={id("name")}
              className="name-input"
              value={name}
              maxLength={LONGEST_NAME}
              autoComplete="off"
              spellCheck={false}
              onChange={(event) => setTyped(event.currentTarget.value)}
            />
          </div>
          {filled === "hand" && (
            <div className="scout-quick-list">
              {text.ideas.map((idea) => (
                <button key={idea} type="button" className="scout-quick-pick" onClick={() => setTyped(idea)}>
                  {idea}
                </button>
              ))}
            </div>
          )}
          {players.length > 0 && <p className="name-hint">{text.startsWith(players[0].name, players.length)}</p>}
          {failure !== null && (
            <p className="name-error" role="alert">
              {failure}
            </p>
          )}
        </form>
        <footer className="modal-foot">
          <button type="button" disabled={making} onClick={() => onClose(null)}>
            {moveText.cancel}
          </button>
          <button type="submit" form={id("form")} className="primary" disabled={making || !ready}>
            {text.make}
          </button>
        </footer>
      </div>
    </div>,
    document.body,
  );
}
