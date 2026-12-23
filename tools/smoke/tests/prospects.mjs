// The young players with the most to come: the Wonderkids section's list and its orders, two of them weighed against
// each other, the nations and clubs that bring players up best, and what a player may be in one to five years, in his
// Development tab. The estimates are the editor's: what is checked is that they hold together, and that the window
// shows them. Writes nothing to the game.
import { sleep, VIS } from "../lib/app.mjs";
import { openSection } from "../lib/scouting.mjs";
import { humanClubs } from "../lib/witness.mjs";

export const name = "prospects";
export const writes = false;

/** The longest one of these commands may take, in milliseconds. */
const SOON = 500;

const MONTHS = ["three", "six", "twelve"];
/** What the menu of a player's row calls his future. */
const FUTURE = "What he may become";
/** By order, the figure it goes by, and which way; the players without one come last. */
const ORDERS = {
  expected: (kid) => kid.outlook.years.at(-1)?.expected,
  chance: (kid) => kid.outlook.chance,
  potential: (kid) => kid.player.potentialAbility,
  ability: (kid) => kid.player.currentAbility,
  profit: (kid) => kid.profit,
  price: (kid) => (kid.price === null ? null : -kid.price),
};

export async function run({ app, report }) {
  if ((await humanClubs(app)).length === 0) {
    report.skip("the wonderkids", "the user manages no club in this save");
    return;
  }
  const kids = await wonderkids(app, report);
  await quality(app, report);
  if (kids.length > 0) {
    await future(app, report, kids[0].player);
  }
  const log = await app.must("change_log");
  report.check("nothing was written", log.length === 0, `${log.length} changes`);
}

async function wonderkids(app, report) {
  const start = Date.now();
  const all = await app.must("wonderkids", { request: { limit: 200 } });
  const took = Date.now() - start;
  report.check(`the wonderkids come within ${SOON} ms`, took <= SOON, `${all.players.length} of ${all.found} in ${took} ms`);
  const kids = all.players;
  report.check(
    "each is 21 or younger, with a potential of 140 or more",
    kids.length > 0 && kids.every(({ player }) => player.age <= 21 && player.potentialAbility >= 140),
    kids.slice(0, 5).map(({ player }) => `${player.name} ${player.age} ${player.currentAbility}/${player.potentialAbility}`).join(", "),
  );
  const steady = kids.filter(({ player, outlook }) =>
    outlook.years.length === 5 && outlook.chance >= 0 && outlook.chance <= 100 &&
    outlook.years.every((y) => y.low <= y.expected && y.expected <= y.high && y.high <= player.potentialAbility));
  report.check("what is expected of each lies in its range, and under his potential", steady.length === kids.length,
    `${kids.length - steady.length} do not`);
  const wrong = [];
  for (const [order, by] of Object.entries(ORDERS)) {
    const { players } = await app.must("wonderkids", { request: { order, limit: 50 } });
    const figures = players.map((kid) => by(kid) ?? -Infinity);
    if (!figures.every((value, i) => i === 0 || value <= figures[i - 1])) wrong.push(`${order}: ${figures.slice(0, 6)}`);
  }
  report.check("each order puts the most first", wrong.length === 0, wrong.join("; ") || Object.keys(ORDERS).join(", "));
  const fresh = await app.must("wonderkids", { request: { onlyNew: true, limit: 50 } });
  report.check("only the new ones came into the save lately", fresh.players.every((kid) => kid.arrived !== null), `${fresh.found} found`);
  if (all.recorded && kids.some((kid) => MONTHS.some((month) => kid.gained[month] !== null))) {
    report.note(`growth is known of ${kids.filter((kid) => kid.gained.three !== null).length} of ${kids.length} over three months`);
  } else {
    report.note("no record is three months old yet: no growth to show");
  }
  const lately = kids.map((kid) => kid.outlook.recent).filter((recent) => recent !== null);
  report.check(
    "his growth lately counts only where the records follow him for five months",
    lately.every((recent) => recent.months >= 5 && recent.months <= 18) && (all.recorded || lately.length === 0),
    `${lately.length} of ${kids.length}`,
  );

  // The section shows them in the same order, and weighs two against each other.
  await openSection(app, "wonderkids");
  const rows = `[...document.querySelectorAll(".wonderkid-grid tbody tr")]`;
  await app.waitFor(`${rows}.length > 0`, "the wonderkids", 30000);
  const listed = await app.js(`${rows}.map((tr) => Number(tr.dataset.uid))`);
  report.check("the section lists them in the same order", listed.every((uid, i) => uid === kids[i].player.uid), `${listed.length} rows`);
  await app.shot("prospects-wonderkids");
  if (kids.length < 2) return kids;
  const pair = kids.slice(0, 2).map((kid) => kid.player);
  const weighed = (await app.must("prospects", { uids: pair.map((player) => player.uid) })).map((one) => one.better);
  report.check(
    "the odds of the two add up",
    weighed.length === 2 && weighed[0][0] === null && Math.abs(weighed[0][1] + weighed[1][0] - 100) <= 1,
    JSON.stringify(weighed),
  );
  for (let i = 0; i < 2; i++) {
    await app.click(`${rows}[${i}].querySelector("input[type=checkbox]")`, `the tick of ${pair[i].name}`);
  }
  await app.click(`document.querySelector(".wonderkid-weigh")`, "Weigh 2 side by side");
  await app.waitFor(`document.querySelector(".modal .prospects-verdict p")`, "the two side by side", 30000);
  const verdict = await app.js(`document.querySelector(".prospects-verdict").textContent`);
  report.check("the words over the table name both", pair.every((player) => verdict.includes(player.name)), verdict);
  await app.shot("prospects-weighed");
  await app.press("Escape");
  await app.waitFor(`!document.querySelector(".modal .prospects-verdict")`, "the dialog to close");
  return kids;
}

/** Who brings players up best, against the players' own search. */
async function quality(app, report) {
  const start = Date.now();
  const { nations, clubs } = await app.must("youth_quality");
  const [own] = await humanClubs(app);
  const took = Date.now() - start;
  report.check(`the nations and clubs come within ${SOON} ms`, took <= SOON, `${nations.length} nations and ${clubs.length} clubs in ${took} ms`);
  report.check("the nations come by their youth rating", nations.every((one, i) => i === 0 || one.rating <= nations[i - 1].rating),
    nations.slice(0, 5).map((one) => `${one.name} ${one.rating}`).join(", "));
  report.check("the clubs come by their place, the user's own among them",
    clubs.every((one, i) => i === 0 || one.place > clubs[i - 1].place) && clubs.some((one) => one.uid === own),
    clubs.slice(0, 5).map((one) => `${one.name} ${one.facilities}/${one.coaching}/${one.recruitment}`).join(", "));
  // The talents of the first club that has some, counted by the players' search.
  const club = clubs.find((one) => one.talents > 0);
  if (club) {
    const filter = { clubUid: club.uid, maxAge: 19, minPotentialAbility: 140 };
    const { total } = await app.must("search_players", { query: "", limit: 1, filter });
    report.check("a club's talents are those the players' search finds", club.talents === total, `${club.name}: ${club.talents}, the search ${total}`);
  }
  await openSection(app, "quality");
  const rows = `[...document.querySelectorAll(".quality-grid tbody tr")]`;
  await app.waitFor(`${rows}.length > 0`, "the nations", 30000);
  report.check("the section starts with the best nation", (await app.js(`Number(${rows}[0].dataset.uid)`)) === nations[0].nationUid);
  await app.click(`document.querySelector('.scout-quality [data-view="clubs"]')`, "Clubs");
  await app.waitFor(`Number(${rows}[0]?.dataset.uid) === ${clubs[0].uid}`, "the clubs");
  report.check("the user's own club is in the list, marked", await app.js(`!!document.querySelector('.quality-grid tr[data-own][data-uid="${own}"]')`));
  await app.shot("prospects-quality");
}

/** What a player may be: the years of `player_future`, and Future in his Development tab. */
async function future(app, report, player) {
  const start = Date.now();
  const told = await app.must("player_future", { uid: player.uid });
  const took = Date.now() - start;
  const details = await app.must("player_details", { uid: player.uid });
  report.check(`a player's future comes within ${SOON} ms`, took <= SOON && told.years.length === 5, `${took} ms`);
  report.check("it starts from what he is", told.now.ability === details.currentAbility, `${told.now.ability} and ${details.currentAbility}`);
  report.check(
    "each year's low, expected and full potential come in that order",
    told.years.every((y) => y.low.ability <= y.expected.ability && y.expected.ability <= y.potential.ability &&
      y.potential.ability === details.potentialAbility && y.expected.attributes.length === told.keys.length),
    told.years.map((y) => `${y.low.ability}/${y.expected.ability}/${y.potential.ability}`).join(" "),
  );
  report.check("no attribute leaves 1 to 20",
    told.years.every((y) => [y.low, y.expected, y.potential].every((s) => s.attributes.every((value) => value >= 1 && value <= 20))));

  // Future, from the menu of his row, opens his Development tab at it, and says whose estimate it is.
  await openSection(app, "wonderkids");
  await app.click(`document.querySelector('.wonderkid-grid tr[data-uid="${player.uid}"] [data-action="more"]')`, "the row's menu");
  const items = `[...document.querySelectorAll('.row-menu [role^="menuitem"]')]`;
  await app.waitFor(`${items}.length > 0`, "the menu");
  const offered = await app.js(`${items}.map((item) => item.textContent.trim())`);
  report.check("the row's menu offers his future", offered.includes(FUTURE), offered.join(", "));
  if (!offered.includes(FUTURE)) {
    await app.press("Escape");
    return;
  }
  await app.click(`${items}.find((item) => item.textContent.trim() === ${JSON.stringify(FUTURE)})`, FUTURE);
  await app.waitFor(`${VIS}(".future .future-warning")`, "his future", 30000);
  const warning = await app.js(`${VIS}(".future-warning").textContent`);
  report.check("it says that it is the editor's estimate", /estimate/i.test(warning), warning);
  const heads = await app.js(`[...${VIS}(".future-grid").querySelectorAll("thead th[data-column]")].map((th) => th.dataset.column)`);
  report.check("it shows him now, slow, as expected and at his potential", heads.join() === "now,low,expected,potential", heads.join(", "));
  await app.click(`[...${VIS}(".future .squad-teams").querySelectorAll("button")].at(-1)`, "5 years");
  await sleep(200);
  const age = await app.js(`${VIS}(".future-grid").querySelector('tbody td[data-column="expected"]').textContent.trim()`);
  report.check("a year picked shows him then", Number(age) === told.years[4].age, `${age}, ${told.years[4].age} expected`);
  await app.shot("prospects-future");
  await app.press("Escape");
}
