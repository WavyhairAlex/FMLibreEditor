// The watch lists and their notices: a copy of the app on an empty data folder makes lists, by hand and ones that keep
// themselves, which hold whom they should and tell nothing yet of values and clubs. What it kept is then changed as if
// the app had last looked a hundred days ago: a witness was worth more, was at another club and had less ability, and
// a youngster was not in the save. A copy started on the same folder, as after a restart, tells of all of it, once.
// The lists are the editor's own: nothing is written to the game.
import { readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { gunzipSync, gzipSync } from "node:zlib";

import { App, sleep } from "../lib/app.mjs";
import { openSection } from "../lib/scouting.mjs";
import { clubPlayers, humanClubs, topClubs } from "../lib/witness.mjs";

export const name = "watch";
export const writes = false;

const DAYS_BACK = 100;
const GAINED = 8;
/** A list of contracts holds those that end within a year, and a notice tells of those that end within half a one. */
const YEAR = 365;
const HALF = 183;

const days = (from, to) => (Date.UTC(to.year, to.month - 1, to.day) - Date.UTC(from.year, from.month - 1, from.day)) / 864e5;
const NAV = (id) => `document.querySelector('.watch-nav [data-list="${id}"]')`;
const BADGE = `[...document.querySelectorAll("nav.tabs button")].find((b) => b.firstChild.textContent === "Scouting")?.querySelector("small")`;

export async function run({ app, report }) {
  const today = (await app.must("current_connection")).gameDate;
  const [mine] = await humanClubs(app);
  if (mine === undefined || today == null) {
    report.skip("the watch lists", "the user manages no club in this save, or it has no date");
    return;
  }
  const [club] = await topClubs(app, 1);
  const rich = (await clubPlayers(app, club, 40)).find((p) => p.value > 1e6 && p.currentAbility > 100);
  const ending = (await app.must("search_players", { query: "", limit: 1000, order: { by: "contractExpires", ascending: true }, filter: { women: false } }))
    .rows.find((p) => p.contractExpires && days(today, p.contractExpires) >= 0 && days(today, p.contractExpires) <= HALF);
  const young = (await app.must("search_players", {
    query: "", limit: 200, order: { by: "potentialAbility", ascending: false },
    filter: { maxAge: 19, minPotentialAbility: 160, madeByGame: true, women: false },
  })).rows.find((p) => p.clubUid !== mine);
  report.note(`witnesses: ${rich.name} of ${club.name}; ${ending?.name ?? "nobody"} by his contract; ${young?.name ?? "nobody"} as a new player`);

  const data = join(app.folder, "watch-data");
  rmSync(data, { recursive: true, force: true });
  const fileIn = (folder, ends) => {
    const at = join(data, folder);
    const file = readdirSync(at).find((one) => one.endsWith(ends));
    return join(at, file);
  };

  let first;
  let second;
  try {
    first = await App.start({ exe: app.exe, port: app.port + 2, folder: join(app.folder, "watch-first"), env: { FMLIBRE_DATA: data } });
    await first.connect();
    const none = await first.must("watch_lists");
    report.check("a career starts with no lists and no notices", none.kept && none.lists.length === 0 && none.notices.length === 0,
      JSON.stringify(none));

    // One made by hand in the window, with its name typed.
    await openSection(first, "watch");
    await first.click(`document.querySelector(".watch-new")`, "New watch list");
    await first.waitFor(`document.querySelector(".watch-dialog .name-input")`, "the dialog");
    await first.setInput(`document.querySelector(".watch-dialog .name-input")`, "January targets");
    await first.click(`document.querySelector(".watch-dialog button.primary")`, "Create");
    await first.waitFor(`!document.querySelector(".watch-dialog") && document.querySelectorAll(".watch-nav [data-list]").length === 2`, "the list");
    const [made] = (await first.must("watch_lists")).lists;
    report.check("a list made in the window is kept", made?.name === "January targets" && made.count === 0, JSON.stringify(made));
    const put = [rich, ...(ending && ending.uid !== rich.uid ? [ending] : [])].map((p) => p.uid);
    const added = await first.must("watch_players", { list: made.id, uids: put, step: "add" });
    report.check("players are put in it", added.lists[0].count === put.length, `${added.lists[0].count} of ${put.length}`);

    // Lists that keep themselves, against what the players' own search finds.
    const lists = {};
    for (const [key, keeps] of Object.entries({ loans: { of: "loans" }, contracts: { of: "contracts" }, youth: { of: "youth", club: club.uid } })) {
      const view = await first.must("create_watch_list", { name: key, keeps, uids: [] });
      lists[key] = view.lists.at(-1);
    }
    const youngsters = (await first.must("search_players", { query: "", limit: 1, filter: { clubUid: club.uid, maxAge: 19 } })).total;
    report.check("a list of a club's youngsters holds them all", lists.youth.count === Math.min(youngsters, 500), `${lists.youth.count} of ${youngsters}`);
    const contracts = await first.must("watch_list", { list: lists.contracts.id });
    report.check("a list of contracts holds those that end within a year, the first to end first",
      contracts.every((row, i) => row.contractDays !== null && row.contractDays <= YEAR && (i === 0 || row.contractDays >= contracts[i - 1].contractDays)),
      `${contracts.length} players: ${contracts.slice(0, 6).map((row) => row.contractDays).join(", ")} days`);
    const loans = await first.must("watch_list", { list: lists.loans.id });
    const teams = (await first.must("club_squads", { uid: mine })).filter((team) => team.clubUid === mine);
    const lent = new Set(teams.flatMap((team) => team.players).filter((p) => p.loan === "out").map((p) => p.uid));
    report.check("a list of loans holds whom the club has lent out", loans.length === lent.size && loans.every((row) => lent.has(row.uid)),
      `${loans.length} of ${lent.size}`);

    // Only the contracts that end soon are told of at once.
    const early = (await first.must("watch_lists")).notices;
    const about = early.filter((notice) => notice.kind === "contracts");
    report.check("the first look tells of contracts alone", early.length === about.length, early.map((n) => `${n.kind} ${n.count}`).join(", ") || "nothing");
    report.check("each with half a year left or less", about.every((n) => n.players.every((p) => p.amount >= 0 && p.amount <= HALF)) &&
      (!ending || about.some((n) => n.list === made.id && n.players.some((p) => p.uid === ending.uid))), JSON.stringify(about.map((n) => n.players[0])));
    await first.must("reload");
    report.check("and once", (await first.must("watch_lists")).notices.length === early.length, `${early.length} notices`);
    await openSection(first, "watch");
    await first.waitFor(NAV(made.id), "the list");
    await first.click(NAV(made.id), "January targets");
    await first.waitFor(`document.querySelectorAll(".watch-grid tbody tr").length === ${put.length}`, "its players");
    await first.shot("watch-list");
    await first.must("read_notices", { ids: null, clear: false });
    report.check("no errors in the first copy's console", first.consoleProblems.length === 0, first.consoleProblems.slice(0, 3).join(" || "));
    first.close();
    first = null;

    // A hundred days ago: the record of the players' development, and what was last told of the witness.
    const then = new Date(Date.UTC(today.year, today.month - 1, today.day - DAYS_BACK));
    const back = { year: then.getUTCFullYear(), month: then.getUTCMonth() + 1, day: then.getUTCDate() };
    const recordFile = fileIn("timeline", ".jsonl.gz");
    const record = JSON.parse(gunzipSync(readFileSync(recordFile)).toString("utf8"));
    const ability = record.fields.indexOf("current_ability");
    const pairs = record.players.find(([uid]) => uid === rich.uid)[1];
    const at = pairs.findIndex((value, index) => index % 2 === 0 && value === ability) + 1;
    pairs[at] -= GAINED;
    if (young) record.players = record.players.filter(([uid]) => uid !== young.uid);
    record.date = back;
    writeFileSync(recordFile, gzipSync(`${JSON.stringify(record)}\n`));
    const watchFile = fileIn("watch", ".json");
    const kept = JSON.parse(readFileSync(watchFile, "utf8"));
    kept.followed[rich.uid].value = Math.round(kept.followed[rich.uid].value * 1.6);
    kept.followed[rich.uid].club = mine;
    kept.checked = back;
    kept.made = back;
    writeFileSync(watchFile, JSON.stringify(kept));

    second = await App.start({ exe: app.exe, port: app.port + 4, folder: join(app.folder, "watch-second"), env: { FMLIBRE_DATA: data } });
    await second.connect();
    const view = await second.must("watch_lists");
    const fresh = view.notices.filter((notice) => !notice.read);
    const told = (kind, uid) => fresh.find((n) => n.kind === kind)?.players.find((p) => p.uid === uid);
    report.check("the lists are there after a restart", view.lists.length === 4, view.lists.map((l) => `${l.name} ${l.count}`).join(", "));
    report.check("a value that fell is told, in percent", told("valueDown", rich.uid)?.amount === 37 || told("valueDown", rich.uid)?.amount === 38,
      JSON.stringify(told("valueDown", rich.uid)));
    report.check("ability gained in three months is told", told("grew", rich.uid)?.amount === GAINED, JSON.stringify(told("grew", rich.uid)));
    report.check("a new club is told, by its name", told("moved", rich.uid)?.club === rich.club, JSON.stringify(told("moved", rich.uid)));
    if (young) {
      report.check("a player the game made is told, with his potential", told("newgens", young.uid)?.amount === young.potentialAbility,
        JSON.stringify(told("newgens", young.uid)));
    } else {
      report.skip("a player the game made", "nobody of 19 or younger with a potential of 160");
    }
    report.check("and nothing else", fresh.length === (young ? 4 : 3), fresh.map((n) => `${n.kind} ${n.count}`).join(", "));

    // The window: how many are new on the tab, the notices themselves, and none new once they are read.
    await second.waitFor(BADGE, "the count on the tab", 30000);
    report.check("the Scouting tab says how many are new", (await second.js(`${BADGE}.textContent`)) === String(view.unread), `${view.unread}`);
    await openSection(second, "watch");
    await second.waitFor(`document.querySelectorAll(".watch-notices [data-unread]").length > 0`, "the notices", 30000);
    const shown = await second.js(`[...document.querySelectorAll(".watch-notices [data-unread]")].map((li) => li.dataset.kind)`);
    report.check("the section shows the new ones", shown.sort().join() === fresh.map((n) => n.kind).sort().join(), shown.join(", "));
    await second.shot("watch-notices");
    await second.click(`document.querySelector(".watch-head .watch-tools button")`, "Mark all as read");
    await second.waitFor(`!document.querySelector(".watch-notices [data-unread]")`, "them read");
    await sleep(300);
    report.check("read, they count no more", (await second.must("watch_news")).unread === 0 && (await second.js(`!${BADGE}`)));
    const after = await second.must("delete_watch_list", { list: made.id });
    report.check("a list deleted takes its notices with it", after.lists.length === 3 && after.notices.every((n) => n.list !== made.id),
      `${after.lists.length} lists, ${after.notices.length} notices`);
    report.check("no errors in the second copy's console", second.consoleProblems.length === 0, second.consoleProblems.slice(0, 3).join(" || "));
  } finally {
    first?.close();
    second?.close();
  }
}
