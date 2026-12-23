// The career's watch lists and their notices, as the app last answered them (see `watch_lists`): kept in this module, so
// that the Scouting tab, its badge, the profiles and the menus that put a player in a list all show the same, and each
// is drawn again when they change. The app looks for news as the game's days go by; the window asks now and then whether
// there are any.

import { useEffect, useSyncExternalStore } from "react";
import { call } from "./api";
import type { WatchKeeps, WatchView } from "./types";

/** No lists: before the app has asked, and in a save with no human manager. */
const NONE: WatchView = { lists: [], notices: [], unread: 0, revision: 0, kept: false };

/** How often the app is asked whether there is news. */
const POLL_MS = 10_000;

/** Something to tell the user at the foot of the window: a line, or how many notices came while they played. */
export type Said = { line: string } | { fresh: number };

let view: WatchView = NONE;
let said: Said | null = null;
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((listener) => listener());

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** The lists and the notices as the app last answered them. */
export function useWatch(): WatchView {
  return useSyncExternalStore(subscribe, () => view);
}

/** What is to be told now (see `WatchToast`); null for nothing. */
export function useSaid(): Said | null {
  return useSyncExternalStore(subscribe, () => said);
}

/** Tells the user `line` at the foot of the window; null puts what is told there away. */
export function saySomething(line: string | null): void {
  said = line === null ? null : { line };
  changed();
}

function keep(next: WatchView): void {
  view = next;
  changed();
}

/** Asks for the lists; with `news`, the notices that came since they were last asked for are told of. */
async function load(news = false): Promise<void> {
  try {
    const next = await call<WatchView>("watch_lists");
    const known = Math.max(0, ...view.notices.map((notice) => notice.id));
    const fresh = next.notices.filter((notice) => !notice.read && notice.id > known).length;
    if (news && fresh > 0) {
      said = { fresh };
    }
    keep(next);
  } catch {
    // Without a connection there is no career to keep anything for.
    keep(NONE);
  }
}

/** Asks for the lists again: another career's were opened. */
export const reloadWatch = () => void load();

/**
 * Keeps the lists up to date while `connected`: read when the game was read (`version`), and again whenever the app has
 * changed them by itself.
 */
export function useWatchNews(connected: boolean, version: number): void {
  useEffect(() => {
    if (!connected) {
      keep(NONE);
      return;
    }
    void load();
    const timer = window.setInterval(() => {
      call<{ unread: number; revision: number }>("watch_news").then(
        (news) => {
          if (news.revision !== view.revision || news.unread !== view.unread) {
            void load(true);
          }
        },
        // No answer: the next question may get one.
        () => undefined,
      );
    }, POLL_MS);
    return () => window.clearInterval(timer);
  }, [connected, version]);
}

/** Runs a command that changes the lists and shows what it answered. Fails as the command does. */
async function change(command: string, args: Record<string, unknown>): Promise<WatchView> {
  const next = await call<WatchView>(command, args);
  keep(next);
  return next;
}

/** Makes a list, with the players `uids` in it or one that keeps itself; answers with its number. */
export async function createWatchList(name: string, keeps: WatchKeeps | null, uids: number[]): Promise<number | null> {
  const before = new Set(view.lists.map((list) => list.id));
  const { lists } = await change("create_watch_list", { name, keeps, uids });
  return lists.find((list) => !before.has(list.id))?.id ?? null;
}

export const renameWatchList = (list: number, name: string) => change("rename_watch_list", { list, name });

export const deleteWatchList = (list: number) => change("delete_watch_list", { list });

/** Puts the players `uids` in the list, or takes them out. */
export const watchPlayers = (list: number, uids: number[], step: "add" | "remove") =>
  change("watch_players", { list, uids, step });

/** Marks the notices `ids` as read, or all of them; `clear` forgets them all. */
export const readNotices = (ids: number[] | null, clear = false) => change("read_notices", { ids, clear });
