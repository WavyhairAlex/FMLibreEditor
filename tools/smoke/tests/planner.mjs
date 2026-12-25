// The squad for the tactic in use, and a signing planned against it: the best and the second XI, who can play each
// place, the formations and the rotation; and in the transfer planner who could be signed for a place, what each would
// add and cost, the club's money after him, and the league's limits. What the window shows is what the commands
// answer. Writes nothing to the game.
import { sleep } from "../lib/app.mjs";
import { openSection } from "../lib/scouting.mjs";
import { clubPlayers, humanClubs } from "../lib/witness.mjs";

export const name = "planner";
export const writes = false;

/** The weeks of wages a signing's cost counts: three years. */
const WEEKS = 156;
/** The longest a command of the planner may take, in milliseconds, and the league's rules the first time. */
const SOON = 500;
const RULES_SOON = 8000;

/** One decimal, as the core rounds a fit, as a whole number. */
const tenth = (value) => Math.round(value * 10);
const sorted = (values) => values.every((value, i) => i === 0 || value <= values[i - 1]);
const uidsOf = (picks) => picks.filter((pick) => pick !== null).map((pick) => pick.uid);

export async function run({ app, report, probe }) {
  if ((await humanClubs(app)).length === 0) {
    report.skip("the planner", "the user manages no club in this save");
    return;
  }
  const asked = await app.invoke("squad_plan", { withUnavailable: false });
  if (!asked.ok && asked.error?.code === "scouting.noTactic") {
    report.skip("the planner", "the game has no tactic for the first team");
    return;
  }
  if (!asked.ok) {
    report.check("squad_plan answers", false, JSON.stringify(asked.error));
    return;
  }
  const squad = asked.value;
  const own = new Set((await clubPlayers(app, squad.club, 1000)).map((p) => p.uid));
  await elevens(app, report, probe, squad, own);
  await transfer(app, report, squad, own);

  const log = await app.must("change_log");
  report.check("nothing was written", log.length === 0, `${log.length} changes`);
}

/** The first and the second XI, the ranking of each place, the formations, and the Best XI section. */
async function elevens(app, report, probe, squad, own) {
  report.check("the best XI has eleven places", squad.places.length === 11, `${squad.places.length}`);
  const firsts = squad.places.map((p) => p.first);
  const seconds = squad.places.map((p) => p.second);
  const uids = [...uidsOf(firsts), ...uidsOf(seconds)];
  report.check(
    "every pick is a player of the club, in one of the two elevens",
    uids.every((uid) => own.has(uid)) && new Set(uids).size === uids.length,
    firsts.map((pick) => pick?.name ?? "-").join(", "),
  );
  const sum = firsts.reduce((total, pick) => total + (pick === null ? 0 : tenth(pick.fit)), 0);
  report.check(
    "the average is that of the first choices' fits",
    Math.abs(sum / 11 - tenth(squad.average.fit)) <= 0.51,
    `${squad.average.fit} (sum ${sum / 10})`,
  );
  report.check("the second XI fits no better than the first", squad.secondAverage.fit <= squad.average.fit,
    `${squad.secondAverage.fit} against ${squad.average.fit}`);
  const ranked = squad.ranked.every((picks, place) => {
    const at = (uid) => picks.find((pick) => pick.uid === uid);
    return sorted(picks.map((pick) => pick.fit)) &&
      (firsts[place] === null || at(firsts[place].uid)?.firstAt === place) &&
      (seconds[place] === null || at(seconds[place].uid)?.secondAt === place);
  });
  report.check("each place ranks the squad best first, with its two picks marked", ranked,
    squad.ranked.map((picks) => picks.length).join(" "));
  const rotation = squad.rotation.map((one) => one.uid);
  report.check("the rotation holds nobody of the two elevens", rotation.every((uid) => own.has(uid) && !uids.includes(uid)),
    `${rotation.length} players`);
  const formations = squad.formations;
  report.check(
    "the formations come best first, one of them in use where the tactic has a name",
    formations.length > 1 && sorted(formations.map((one) => one.average)) &&
      formations.filter((one) => one.current).length <= 1,
    formations.slice(0, 5).map((one) => `${one.name}${one.current ? "*" : ""} ${one.average}`).join(", "),
  );

  // The roles of the places, as the probe reads the first tactic by its pass over memory.
  const lines = probe.run(["scout", "--tactics"]).split(/\r?\n/);
  const start = lines.findIndex((line) => /^tactic 0 /.test(line));
  const theirs = [];
  for (const line of start < 0 ? [] : lines.slice(start + 1)) {
    const match = line.match(/^\s+(\d+)\s+(\S+)\s+(\S+)/);
    if (!match) break;
    theirs[Number(match[1])] = [match[2], match[3]];
  }
  const ours = squad.places.map(({ place }) => [
    place.inPossession ?? place.inPossessionMask,
    place.outOfPossession ?? place.outOfPossessionMask,
  ]);
  report.check(
    "the places' roles are those of the first tactic the probe finds",
    theirs.length === 11 && ours.every((roles, i) => roles.join("/") === theirs[i]?.join("/")),
    `${ours.map((r) => r.join("/")).join(" ")} | probe: ${theirs.map((r) => r?.join("/")).join(" ")}`,
  );

  // The section: the same players on the pitch, the second XI a click away, and a place's ranking beside it.
  await openSection(app, "tactic");
  const spots = `[...document.querySelectorAll(".tactic .tactic-spot")]`;
  await app.waitFor(`${spots}.length > 0`, "the best XI", 30000);
  const shown = () =>
    app.js(`Object.fromEntries(${spots}.map((s) => [s.dataset.index, Number(s.querySelector(".tactic-spot-fit").textContent)]))`);
  const same = (seen, picks) =>
    Object.keys(seen).length === 11 && picks.every((pick, i) => pick === null || seen[squad.places[i].place.index] === Math.round(pick.fit));
  const first = await shown();
  report.check("the pitch shows the first XI's fits", same(first, firsts), JSON.stringify(first));
  await app.shot("planner-best-eleven");
  await app.click(`document.querySelector('.tactic [data-eleven="second"]')`, "Second XI");
  await sleep(200);
  const second = await shown();
  report.check("and the second XI's", same(second, seconds), JSON.stringify(second));
  await app.click(`document.querySelector('.tactic [data-eleven="first"]')`, "Best XI");
  const place = squad.ranked.findIndex((picks) => picks.length > 1);
  await app.click(`document.querySelector('.tactic .tactic-spot[data-index="${squad.places[place].place.index}"]')`, "a place on the pitch");
  await app.waitFor(`document.querySelector(".tactic-place[data-index]")`, "who can play there");
  const listed = await app.js(`[...document.querySelectorAll(".tactic-place[data-index] tbody tr")].map((tr) => Number(tr.dataset.uid))`);
  report.check(
    "a place picked lists who can play there, best first",
    listed.length > 0 && listed.every((uid, i) => uid === squad.ranked[place][i].uid),
    `${listed.length} of ${squad.ranked[place].length}`,
  );
  await app.shot("planner-place");
}

/** The transfer planner: the club, the candidates for its weakest place, and the section that shows them. */
async function transfer(app, report, squad, own) {
  const timed = async (command, args) => {
    const start = Date.now();
    const answer = await app.must(command, args);
    return { answer, took: Date.now() - start };
  };
  const plan = await timed("transfer_plan", {});
  const { places, transferBudget, wageRoom } = plan.answer;
  // The planner counts the injured and the banned: a signing outlasts them.
  const everyone = await app.must("squad_plan", { withUnavailable: true });
  report.check(
    "the planner starts from the best XI, the injured and the banned among them",
    places.length === 11 && places.every(({ pick }, i) => (pick?.uid ?? null) === (everyone.places[i].first?.uid ?? null)),
    places.map(({ pick }) => pick?.name ?? "-").join(", "),
  );
  const rules = await timed("read_squad_limits", {});
  const limits = (await app.must("transfer_plan")).limits;
  report.check(`the league's rules are read within ${RULES_SOON} ms`, rules.took <= RULES_SOON && rules.answer === (limits !== null),
    `${rules.took} ms; ${limits === null ? "not read" : `${limits.length} limits`}`);
  report.check(
    "a limit counts players of the club",
    (limits ?? []).every((limit) => limit.members.every((uid) => own.has(uid)) && limit.value > 0),
    (limits ?? []).map((limit) => `${limit.name} ${limit.members.length} of ${limit.value}`).join(", ") || "the league has none",
  );

  // Who could be signed for the weakest place, money no object, then what the club can pay.
  const weakest = places.reduce((low, { pick }, i) => ((pick?.fit ?? 0) < (places[low].pick?.fit ?? 0) ? i : low), 0);
  const request = { place: weakest, withinBudget: false, better: true };
  const found = await timed("place_plan", { request });
  const { candidates } = found.answer;
  report.check(`the candidates come within ${SOON} ms`, found.took <= SOON, `${candidates.length} in ${found.took} ms`);
  const fits = places[weakest].pick?.fit ?? 0;
  report.check(
    "each is of another club, fits better than who has the place, and the eleven is no worse with him",
    candidates.length > 0 && candidates.every((one) =>
      !own.has(one.player.uid) && one.pick.fit > fits && one.average.fit >= plan.answer.average.fit),
    candidates.slice(0, 5).map((one) => `${one.player.name} ${one.pick.fit}`).join(", ") + ` against ${fits}`,
  );
  report.check(
    "his cost is the fee and three years of the wage",
    candidates.every((one) => one.fee === null || one.wage === null ? one.cost === null : one.cost === one.fee + one.wage * WEEKS),
    candidates.slice(0, 3).map((one) => `${one.cost} = ${one.fee} + ${one.wage} × ${WEEKS}`).join(", "),
  );
  const total = (picks) => picks.reduce((sum, pick) => sum + (pick === null ? 0 : tenth(pick.fit)), 0);
  const [before, others] = [total(places.map(({ pick }) => pick)), total(found.answer.others)];
  report.check(
    "his gain is how much the eleven's total fit rises with him at this place",
    candidates.every((one) => tenth(one.gain) === others + tenth(one.pick.fit) - before),
    candidates.slice(0, 5).map((one) => `${one.player.name} ${one.gain}`).join(", "),
  );
  const byUid = new Map(candidates.map((one) => [one.player.uid, one]));
  report.check(
    "an alternative costs less",
    candidates.every((one) => one.alternatives.every((uid) => byUid.has(uid) && byUid.get(uid).cost < one.cost)),
    `${candidates.filter((one) => one.alternatives.length > 0).length} with alternatives`,
  );
  const [ours] = own;
  const mine = await app.invoke("place_plan", { request: { ...request, place: null, uids: [ours] } });
  report.check("a player of the club is nobody to sign", !mine.ok && mine.error?.code === "scout.ownPlayer",
    JSON.stringify(mine.error ?? null));

  const paid = (await app.must("place_plan", { request: { ...request, withinBudget: true } })).candidates;
  report.check(
    "within budget, the club can pay each",
    paid.every((one) => (one.fee ?? 0) <= (transferBudget ?? Infinity) && (one.wage ?? 0) <= (wageRoom ?? Infinity)),
    `${paid.length} for ${transferBudget} and ${wageRoom} a week`,
  );

  // The section: the pitch, the candidates of the place picked, and what follows from one of them.
  await openSection(app, "planner");
  const spots = `[...document.querySelectorAll(".planner:not(.tactic) .tactic-spot")]`;
  await app.waitFor(`${spots}.length === 11`, "the eleven", 30000);
  const at = `document.querySelector('.planner:not(.tactic) .tactic-spot[data-index="${places[weakest].place.index}"]')`;
  await app.click(at, "the weakest place");
  const box = (n) => `document.querySelectorAll(".planner-filters input[type=checkbox]")[${n}]`;
  if (await app.js(`${box(0)}.checked`)) {
    await app.click(box(0), "Within budget");
  }
  const rows = `[...document.querySelectorAll(".planner-grid tbody tr")]`;
  const first = candidates[0].player;
  await app.waitFor(`${rows}[0]?.dataset.uid === "${first.uid}"`, "the candidates for it", 30000);
  const shown = await app.js(`${rows}.map((tr) => Number(tr.dataset.uid))`);
  report.check("the table lists the candidates for the place picked",
    shown.every((uid, i) => uid === candidates[i].player.uid), `${shown.length} of ${candidates.length}`);
  const picked = candidates[Math.min(1, candidates.length - 1)];
  await app.click(`${rows}.find((tr) => tr.dataset.uid === "${picked.player.uid}").querySelector("input")`, picked.player.name);
  await app.waitFor(`document.querySelector(".planner-after p")?.textContent.includes(${JSON.stringify(picked.player.name)})`, "what follows");
  const planned = await app.js(`Number(document.querySelector(".tactic-spot[data-planned] .tactic-spot-fit")?.textContent)`);
  report.check("the pitch has him in the eleven, marked", planned === Math.round(picked.pick.fit), `${planned} (${picked.pick.fit})`);
  await app.shot("planner-transfer");

  // A fee and a wage of one's own: what is left and the cost follow at once.
  const inputs = `[...document.querySelectorAll(".planner-offer input")]`;
  await app.setInput(`${inputs}[0]`, 0);
  await app.setInput(`${inputs}[1]`, 1000);
  await sleep(200);
  const facts = await app.js(`document.querySelector(".planner-after dl").textContent`);
  report.check("a wage of one's own changes the cost over three years", /156(\.0)?k|156,000/.test(facts), facts);
  await app.click(`document.querySelector('.planner [data-side="now"]')`, "Now");
  report.check("Now shows the eleven without him", await app.js(`!document.querySelector(".tactic-spot[data-planned]")`));
}
