// Fixtures for the watch lists: three lists the user filled or let fill themselves, and notices of every kind, as if he
// had played on for a while with the app open. They change as the real ones do for as long as the page is open.
//
// `?watch=none` starts without lists and notices, `?watch=off` is a save with no manager of the user's, and
// `?watch=news` brings a notice a few seconds after connecting.

import type { FmDate, PlayerSummary, WatchedRow, WatchKeeps, WatchList, WatchNotice, WatchView } from "../types";
import { humanClub, type ScoutingFixtures } from "./mockScouting";

const asked = new URLSearchParams(window.location.search).get("watch");

interface MockList {
  id: number;
  name: string;
  keeps: WatchKeeps | null;
  uids: number[];
}

interface MockWatch {
  lists: MockList[];
  notices: WatchNotice[];
  revision: number;
  /** How often the window asked for news. */
  polls: number;
}

let watch: MockWatch | null = null;

/** What the lists are worked out from besides the players. */
export interface WatchFixtures extends ScoutingFixtures {
  today: FmDate;
  /** Whether a player of the human manager's club plays elsewhere on loan. */
  isLoanedOut: (player: PlayerSummary) => boolean;
  gainedIn: (player: PlayerSummary, months: number) => number | null;
}

const dayNumber = ({ year, month, day }: FmDate) => Date.UTC(year, month - 1, day) / 86_400_000;

const isYoung = (p: PlayerSummary) => (p.age ?? 99) <= 19;

/** The players a list keeps by itself, or those the user put in it. */
function playersOf(f: WatchFixtures, list: MockList): PlayerSummary[] {
  const club = humanClub(f).uid;
  const { keeps } = list;
  if (keeps === null) {
    return list.uids.flatMap((uid) => f.players.find((p) => p.uid === uid) ?? []);
  }
  if (keeps.of === "youth") {
    return f.players.filter((p) => p.clubUid === keeps.club && isYoung(p));
  }
  if (keeps.of === "loans") {
    return f.players.filter(f.isLoanedOut);
  }
  const today = dayNumber(f.today);
  return f.players.filter(
    (p) => p.clubUid === club && p.contractExpires !== null && dayNumber(p.contractExpires) - today <= 365,
  );
}

function start(f: WatchFixtures): MockWatch {
  if (asked === "none" || asked === "off") {
    return { lists: [], notices: [], revision: 0, polls: 0 };
  }
  const men = f.players.filter((p) => !f.women.has(p.uid));
  const kids = men
    .filter((p) => (p.age ?? 99) <= 20 && p.clubUid !== humanClub(f).uid)
    .sort((a, b) => b.potentialAbility - a.potentialAbility);
  const targets = men.filter((p) => p.clubUid !== null && p.clubUid !== humanClub(f).uid && p.currentAbility > 140);
  const academy = men
    .filter((p) => p.clubUid === humanClub(f).uid && (p.age ?? 99) <= 17)
    .sort((a, b) => b.potentialAbility - a.potentialAbility);
  const uids = (players: PlayerSummary[]) => players.map((p) => p.uid);
  const lists: MockList[] = [
    { id: 1, name: "Future stars", keeps: null, uids: uids(kids.slice(0, 6)) },
    { id: 2, name: "January targets", keeps: null, uids: [...uids(targets.slice(0, 5)), 77] },
    { id: 3, name: "Contracts ending", keeps: { of: "contracts" }, uids: [] },
    { id: 4, name: "My loanees", keeps: { of: "loans" }, uids: [] },
    { id: 5, name: "Atlético Riverside: youngsters", keeps: { of: "youth", club: 507 }, uids: [] },
  ];
  const told = (p: PlayerSummary, amount: number, club?: string) => ({
    uid: p.uid,
    name: p.name,
    amount,
    ...(club === undefined ? {} : { club }),
  });
  const own = men.filter((p) => p.clubUid === humanClub(f).uid);
  const notices: WatchNotice[] = [
    { id: 8, date: { year: 2026, month: 7, day: 17 }, kind: "contracts", list: 2, players: targets.slice(0, 4).map((p) => told(p, 167)), count: 4, read: false },
    { id: 7, date: { year: 2026, month: 7, day: 14 }, kind: "valueDown", list: 2, players: [told(targets[2], -28)], count: 1, read: false },
    { id: 6, date: { year: 2026, month: 7, day: 9 }, kind: "grew", list: 4, players: [told(own[3], 8)], count: 1, read: false },
    { id: 5, date: { year: 2026, month: 7, day: 1 }, kind: "moved", list: 1, players: [told(kids[1], 0, "FC Lindenau"), told(kids[3], 0, "")], count: 2, read: true },
    { id: 4, date: { year: 2026, month: 6, day: 12 }, kind: "valueUp", list: 1, players: kids.slice(0, 3).map((p, i) => told(p, 31 + i * 9)), count: 3, read: true },
    { id: 3, date: { year: 2026, month: 3, day: 11 }, kind: "youth", players: academy.slice(0, 1).map((p) => told(p, 176)), count: 1, read: true },
    { id: 2, date: { year: 2026, month: 3, day: 11 }, kind: "newgens", players: kids.slice(0, 20).map((p, i) => told(p, 186 - i, p.club ?? undefined)), count: 34, read: true },
  ];
  return { lists, notices, revision: 0, polls: 0 };
}

const current = (f: WatchFixtures) => (watch ??= start(f));

export function watchLists(f: WatchFixtures): WatchView {
  const now = current(f);
  return {
    lists: now.lists.map(
      (list): WatchList => ({
        id: list.id,
        name: list.name,
        keeps: list.keeps,
        club:
          list.keeps?.of === "youth"
            ? (f.clubs.find((club) => list.keeps?.of === "youth" && club.uid === list.keeps.club)?.name ?? null)
            : null,
        count: list.keeps === null ? list.uids.length : playersOf(f, list).length,
        uids: [...list.uids],
      }),
    ),
    notices: now.notices.map((notice) => ({ ...notice })),
    unread: now.notices.filter((notice) => !notice.read).length,
    revision: now.revision,
    kept: asked !== "off",
  };
}

export function watchNews(f: WatchFixtures): { unread: number; revision: number } {
  const now = current(f);
  now.polls += 1;
  if (asked === "news" && now.polls === 1) {
    const [star] = playersOf(f, now.lists[0]);
    now.notices.unshift({
      id: 9,
      date: f.today,
      kind: "valueUp",
      list: 1,
      players: [{ uid: star.uid, name: star.name, amount: 41 }],
      count: 1,
      read: false,
    });
    now.revision += 1;
  }
  return { unread: now.notices.filter((notice) => !notice.read).length, revision: now.revision };
}

export function watchedRows(f: WatchFixtures, id: number): WatchedRow[] | null {
  const list = current(f).lists.find((one) => one.id === id);
  if (list === undefined) {
    return null;
  }
  const today = dayNumber(f.today);
  const rows = playersOf(f, list).map(
    (player): WatchedRow => ({
      uid: player.uid,
      name: player.name,
      player,
      added: list.keeps === null ? { year: 2026, month: 3, day: 20 } : null,
      gained: list.keeps === null ? player.uid % 9 : null,
      valueChange: list.keeps === null ? (player.uid % 60) - 20 : null,
      gainedLately: f.gainedIn(player, 3),
      contractDays: player.contractExpires === null ? null : dayNumber(player.contractExpires) - today,
      own: list.keeps?.of === "loans" || player.clubUid === humanClub(f).uid,
    }),
  );
  const gone = list.uids
    .filter((uid) => !rows.some((row) => row.uid === uid))
    .map((uid): WatchedRow => ({
      uid,
      name: "Pavel Novotný",
      player: null,
      added: { year: 2026, month: 3, day: 20 },
      gained: null,
      valueChange: null,
      gainedLately: null,
      contractDays: null,
      own: false,
    }));
  return [...rows, ...gone];
}

/** Changes the lists as the command of that name does; null for a list there is none of. */
export function changeWatch(
  f: WatchFixtures,
  command: string,
  args: Record<string, unknown> | undefined,
): WatchView | null {
  const now = current(f);
  const list = now.lists.find((one) => one.id === args?.list);
  const uids = (args?.uids as number[] | undefined) ?? [];
  switch (command) {
    case "create_watch_list":
      now.lists.push({
        id: Math.max(0, ...now.lists.map((one) => one.id)) + 1,
        name: String(args?.name),
        keeps: (args?.keeps as WatchKeeps | null) ?? null,
        uids: [...uids],
      });
      break;
    case "rename_watch_list":
      if (list === undefined) return null;
      list.name = String(args?.name);
      break;
    case "delete_watch_list":
      if (list === undefined) return null;
      now.lists = now.lists.filter((one) => one !== list);
      now.notices = now.notices.filter((notice) => notice.list !== list.id);
      break;
    case "watch_players":
      if (list === undefined) return null;
      list.uids = args?.step === "remove" ? list.uids.filter((uid) => !uids.includes(uid)) : [...new Set([...list.uids, ...uids])];
      break;
    case "read_notices": {
      const ids = (args?.ids as number[] | null) ?? null;
      now.notices =
        args?.clear === true
          ? []
          : now.notices.map((notice) => (ids === null || ids.includes(notice.id) ? { ...notice, read: true } : notice));
      break;
    }
  }
  now.revision += 1;
  return watchLists(f);
}
