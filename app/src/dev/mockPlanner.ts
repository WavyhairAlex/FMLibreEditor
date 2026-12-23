// Fixtures for what the Scouting tab works out: the squad for the 4-3-3 the human manager plays, a signing planned for a
// place of it, the league's limits on foreigners, the wonderkids, what a player may become, and where the best
// youngsters come from. The sums are the core's made simple, on the fixture players, so that the tab can be tried
// without the game.

import type {
  Averages,
  Candidate,
  Character,
  ElevenPick,
  FmDate,
  FormationFit,
  FutureProfile,
  LimitCount,
  Line,
  Outlook,
  PlacePlan,
  PlanRequest,
  PlayerDetails,
  PlayerSummary,
  Scenario,
  SquadPlan,
  TacticSlot,
  TransferPlan,
  WeighedProspect,
  Wonderkid,
  WonderkidRequest,
  Wonderkids,
  YouthQuality,
} from "../types";
import {
  bestPositionOf,
  humanClub,
  measure,
  rating,
  type ScoutingFixtures,
  suggestion,
  TRANSFER_BUDGET,
  WAGE_ROOM,
} from "./mockScouting";

/** The 4-3-3 the human manager plays in the fixtures: [position, role with the ball, role without it]. */
const FOUR_THREE_THREE: readonly [string, string, string][] = [
  ["gk", "bgk", "sk"],
  ["dr", "fb", "fb"],
  ["dc", "cb", "cb"],
  ["dc", "bcb", "ccb"],
  ["dl", "ifb", "fb"],
  ["dm", "dm", "dm"],
  ["mc", "chm", "cm"],
  ["mc", "ap", "pcm"],
  ["amr", "if", "w"],
  ["aml", "w", "w"],
  ["st", "cfd", "cfd"],
];

const LINE_OF: Record<string, Line> = {
  gk: "goalkeeper",
  dr: "fullBack",
  dc: "centreBack",
  dl: "fullBack",
  dm: "defensiveMidfield",
  mc: "centralMidfield",
  amr: "wide",
  aml: "wide",
  st: "striker",
};

const PLACES: readonly TacticSlot[] = FOUR_THREE_THREE.map(([position, inPossession, outOfPossession], index) => ({
  index,
  inPossession,
  outOfPossession,
  inPossessionMask: "",
  outOfPossessionMask: "",
  line: LINE_OF[position],
  side: position.endsWith("r") ? "right" : position.endsWith("l") ? "left" : null,
  position,
  positionWithout: position,
  player: null,
}));
const POSITIONS = FOUR_THREE_THREE.map(([position]) => position);

/** The formations weighed: their names and their positions. The tactic's own is one of them. */
const FORMATIONS: readonly [string, boolean, readonly string[]][] = [
  ["4-3-3", false, POSITIONS],
  ["4-2-3-1", false, ["gk", "dr", "dc", "dc", "dl", "mc", "mc", "amr", "amc", "aml", "st"]],
  ["4-2-3-1", true, ["gk", "dr", "dc", "dc", "dl", "dm", "dm", "amr", "amc", "aml", "st"]],
  ["4-4-2", false, ["gk", "dr", "dc", "dc", "dl", "mr", "mc", "mc", "ml", "st", "st"]],
  ["4-1-4-1", false, ["gk", "dr", "dc", "dc", "dl", "dm", "mr", "mc", "mc", "ml", "st"]],
  ["4-1-2-1-2", false, ["gk", "dr", "dc", "dc", "dl", "dm", "mc", "mc", "amc", "st", "st"]],
  ["3-5-2", false, ["gk", "dc", "dc", "dc", "wbr", "mc", "mc", "mc", "wbl", "st", "st"]],
  ["5-3-2", false, ["gk", "wbr", "dc", "dc", "dc", "wbl", "mc", "mc", "mc", "st", "st"]],
];

const tenth = (value: number) => Math.round(value * 10) / 10;
const most = (value: number, limit: number) => Math.min(limit, Math.max(0, value));

/** How many players the fixture club's senior squad has. */
const SQUAD = 28;

/** The human manager's squad: the best of his club's players of 18 or older, best first. */
const squadOf = (f: ScoutingFixtures) =>
  f.players
    .filter((p) => p.clubUid === humanClub(f).uid && (p.age ?? 0) >= 18)
    .sort((a, b) => b.currentAbility - a.currentAbility)
    .slice(0, SQUAD);

/** How a fixture player fits a position, 0–100 to one decimal: null where he cannot play it. */
function fitAt(f: ScoutingFixtures, p: PlayerSummary, position: string): ElevenPick | null {
  const own = rating(f, p.uid, position);
  const factor = own >= 18 ? 1 : own >= 15 ? 0.97 : own >= 13 ? 0.88 : own >= 10 ? 0.75 : 0;
  if (factor === 0) {
    return null;
  }
  const base = Math.min(20, 2 + p.currentAbility / 15 + ((p.uid >> 3) % 5) / 2);
  const scaled = (value: number) => tenth(most(((value - 5) / 12) * 100 * factor, 100));
  const lean = ((p.uid >> 2) % 7) / 5 - 0.6;
  const [fitIn, fitOut] = [scaled(base + lean), scaled(base - lean)];
  return { uid: p.uid, name: p.name, fit: tenth((fitIn + fitOut) / 2), fitIn, fitOut };
}

/** The eleven of `pool` for `positions`, the best fit of all picked first: null at a place nobody left can play. */
function pickEleven(f: ScoutingFixtures, pool: readonly PlayerSummary[], positions: readonly string[]) {
  const fits = positions.flatMap((position, place) =>
    pool.flatMap((p) => {
      const pick = fitAt(f, p, position);
      return pick === null ? [] : [{ place, pick }];
    }),
  );
  fits.sort((a, b) => b.pick.fit - a.pick.fit);
  const eleven: (ElevenPick | null)[] = positions.map(() => null);
  const taken = new Set<number>();
  for (const { place, pick } of fits) {
    if (eleven[place] === null && !taken.has(pick.uid)) {
      eleven[place] = pick;
      taken.add(pick.uid);
    }
  }
  return eleven;
}

/** How well an eleven fits: a place nobody has counts nothing. */
function averageOf(eleven: readonly (ElevenPick | null)[]): Averages {
  const mean = (of: (pick: ElevenPick) => number | null) =>
    tenth(eleven.reduce((sum, pick) => sum + (pick === null ? 0 : (of(pick) ?? 0)), 0) / eleven.length);
  return { fit: mean((pick) => pick.fit), fitIn: mean((pick) => pick.fitIn), fitOut: mean((pick) => pick.fitOut) };
}

const placesOf = (eleven: readonly (ElevenPick | null)[]) =>
  new Map(eleven.flatMap((pick, place) => (pick === null ? [] : [[pick.uid, place] as const])));

/** What would raise a fixture player's fit in a line. */
const RAISES: Record<Line, readonly string[]> = {
  goalkeeper: ["reflexes", "handling", "passing", "one_on_ones"],
  centreBack: ["marking", "tackling", "positioning", "composure"],
  fullBack: ["crossing", "tackling", "stamina", "pace"],
  wingBack: ["crossing", "stamina", "work_rate", "pace"],
  defensiveMidfield: ["tackling", "anticipation", "positioning", "passing"],
  centralMidfield: ["passing", "vision", "work_rate", "decisions"],
  attackingMidfield: ["vision", "technique", "off_the_ball", "passing"],
  wide: ["dribbling", "off_the_ball", "acceleration", "finishing"],
  striker: ["finishing", "composure", "off_the_ball", "heading"],
};

function raisesOf(p: PlayerSummary, line: Line | null) {
  const keys = RAISES[line ?? "centralMidfield"];
  return [0, 1, 2].map((i) => ({
    key: keys[(p.uid + i) % keys.length],
    value: 7 + ((p.uid >> (i + 1)) % 9),
    gain: tenth(1.6 - i * 0.4),
  }));
}

/**
 * The squad of the human manager's club for its 4-3-3. A fixture player in a few is injured or banned, and left out
 * unless `withUnavailable`.
 */
export function squadPlan(f: ScoutingFixtures, withUnavailable: boolean): SquadPlan {
  const all = squadOf(f);
  const injured = (p: PlayerSummary) => p.uid % 19 === 0;
  const banned = (p: PlayerSummary) => p.uid % 23 === 0;
  const out = withUnavailable ? [] : all.filter((p) => injured(p) || banned(p));
  const squad = all.filter((p) => !out.includes(p));
  const first = pickEleven(f, squad, POSITIONS);
  const firstAt = placesOf(first);
  const second = pickEleven(
    f,
    squad.filter((p) => !firstAt.has(p.uid)),
    POSITIONS,
  );
  const secondAt = placesOf(second);
  const ranked = PLACES.map((place, at) =>
    squad
      .flatMap((p) => {
        const pick = fitAt(f, p, POSITIONS[at]);
        return pick === null
          ? []
          : [
              {
                ...pick,
                rating: rating(f, p.uid, POSITIONS[at]),
                firstAt: firstAt.get(p.uid) ?? null,
                secondAt: secondAt.get(p.uid) ?? null,
                raises: raisesOf(p, place.line),
              },
            ];
      })
      .sort((a, b) => b.fit - a.fit),
  );
  const rotation = squad
    .filter((p) => !firstAt.has(p.uid) && !secondAt.has(p.uid))
    .map((p) => {
      const places = POSITIONS.flatMap((position, at) => {
        const pick = fitAt(f, p, position);
        return pick === null ? [] : [{ at, fit: pick.fit }];
      }).sort((a, b) => b.fit - a.fit);
      return { uid: p.uid, name: p.name, fit: places[0]?.fit ?? 0, places: places.map(({ at }) => at) };
    })
    .sort((a, b) => b.fit - a.fit);
  const formations = FORMATIONS.map(([name, holding, positions], i): FormationFit => {
    const eleven = pickEleven(f, squad, positions);
    const chosen = placesOf(eleven);
    const rest = pickEleven(
      f,
      squad.filter((p) => !chosen.has(p.uid)),
      positions,
    );
    return {
      name,
      holding,
      positions: [...positions],
      players: eleven.map(
        (pick, at) =>
          pick && {
            uid: pick.uid,
            name: pick.name,
            fit: pick.fit,
            inPossession: PLACES.find((place) => place.position === positions[at])?.inPossession ?? null,
            outOfPossession: PLACES.find((place) => place.position === positions[at])?.outOfPossession ?? null,
          },
      ),
      average: averageOf(eleven).fit,
      secondAverage: averageOf(rest).fit,
      current: i === 0,
    };
  }).sort((a, b) => b.average - a.average);
  return {
    club: humanClub(f),
    places: PLACES.map((place, at) => ({ place, first: first[at], second: second[at] })),
    average: averageOf(first),
    secondAverage: averageOf(second),
    formation: "4-3-3",
    ranked,
    rotation,
    formations,
    leftOut: out.map((p) => ({ uid: p.uid, name: p.name, injured: injured(p), banned: banned(p) })),
  };
}

/** Whom the fixture league counts as foreign. */
const isForeign = (p: PlayerSummary) => p.nation !== "Türkiye";

/** Whom it counts as trained in the nation: two foreigners in five came as boys. */
const isHomegrown = (p: PlayerSummary) => !isForeign(p) || p.uid % 5 < 2;

/** The fixture league's limits: as many foreigners as the squad has already, so that one more is one too many. */
export function squadLimits(f: ScoutingFixtures): LimitCount[] {
  const squad = squadOf(f);
  const uids = (members: PlayerSummary[]) => members.map((p) => p.uid);
  const foreign = uids(squad.filter(isForeign));
  const over = uids(squad.filter((p) => isForeign(p) && (p.age ?? 0) > 24));
  return [
    {
      kind: 20,
      name: "all_foreign_players_in_squad",
      scope: "squad",
      atMost: true,
      value: foreign.length,
      members: foreign,
    },
    {
      kind: 23,
      name: "foreign_over_24_players_in_squad",
      scope: "squad",
      atMost: true,
      value: over.length + 2,
      members: over,
    },
    {
      kind: 24,
      name: "homegrown_players_15_21_from_nation",
      scope: "squad",
      atMost: false,
      value: 8,
      members: uids(squad.filter(isHomegrown)),
    },
  ];
}

/** Whether each of the limits above would count a player signed. */
const countsOf = (p: PlayerSummary) => [isForeign(p), isForeign(p) && (p.age ?? 0) > 24, isHomegrown(p)];

export function transferPlan(f: ScoutingFixtures, limits: LimitCount[] | null): TransferPlan {
  const squad = squadOf(f);
  const eleven = pickEleven(f, squad, POSITIONS);
  return {
    formation: "4-3-3",
    places: PLACES.map((place, at) => ({ place, pick: eleven[at] })),
    average: averageOf(eleven),
    transferBudget: TRANSFER_BUDGET,
    wageRoom: WAGE_ROOM,
    squad: squad.map((p) => ({ uid: p.uid, name: p.name, position: bestPositionOf(f, p.uid), age: p.age })),
    limits,
  };
}

/** Three years of 52 weeks, as the core counts a signing's wages. */
const PLANNED_WEEKS = 156;

export function placePlan(f: ScoutingFixtures, request: PlanRequest, limits: LimitCount[] | null): PlacePlan {
  const club = humanClub(f);
  const squad = squadOf(f);
  const before = pickEleven(f, squad, POSITIONS);
  const asked = request.uids ?? [];
  const player = (uid: number) => f.players.find((p) => p.uid === uid);
  /** How much better each place gets with him in it; null where he cannot play it. */
  const steps = (p: PlayerSummary) =>
    POSITIONS.map((position, at) => {
      const pick = fitAt(f, p, position);
      return pick === null ? null : pick.fit - (before[at]?.fit ?? 0);
    });
  const bestPlace = (p: PlayerSummary | undefined) => {
    const all = p === undefined ? [] : steps(p);
    const top = Math.max(...all.map((step) => step ?? -Infinity), -Infinity);
    return top === -Infinity ? null : all.indexOf(top);
  };
  const place = request.place ?? bestPlace(asked.length > 0 ? player(asked[0]) : undefined) ?? 0;
  const position = POSITIONS[place];
  const rest = pickEleven(
    f,
    squad,
    POSITIONS.filter((_, at) => at !== place),
  );
  const others = [...rest.slice(0, place), null, ...rest.slice(place)];
  const stays = placesOf(others);
  const stood = placesOf(before);
  const holder = before[place];
  const starter = holder === null ? undefined : player(holder.uid);
  const [inPossession, outOfPossession] = [PLACES[place].inPossession, PLACES[place].outOfPossession];
  const candidates = f.players
    .filter((p) => !f.women.has(p.uid) && p.clubUid !== club.uid)
    .flatMap((p): Candidate[] => {
      const pick = fitAt(f, p, position);
      if (pick === null) {
        return [];
      }
      const found = suggestion(f, p, { position, purpose: "any", inPossession, outOfPossession }, club);
      const payable = found.fee !== null && found.fee <= TRANSFER_BUDGET && (found.wage ?? 0) <= WAGE_ROOM;
      const wanted =
        (!request.withinBudget || payable) &&
        (!request.better || pick.fit > (holder?.fit ?? 0)) &&
        (request.maxAge == null || (p.age ?? 99) <= request.maxAge);
      if (!wanted && !asked.includes(p.uid)) {
        return [];
      }
      const eleven = others.map((one, at) => (at === place ? pick : one));
      const gain = eleven.reduce((sum, one, at) => sum + (one?.fit ?? 0) - (before[at]?.fit ?? 0), 0);
      const better = steps(p);
      const elsewhere = bestPlace(p);
      return [
        {
          ...found,
          fit: Math.round(pick.fit),
          pick,
          gain: tenth(gain),
          gainSlot: place,
          average: averageOf(eleven),
          cost: found.fee === null || found.wage === null ? null : found.fee + found.wage * PLANNED_WEEKS,
          counts: limits === null ? [] : countsOf(p),
          alternatives: [],
          betterAt:
            elsewhere !== null && elsewhere !== place && (better[elsewhere] ?? 0) > (better[place] ?? 0) + 8
              ? elsewhere
              : null,
        },
      ];
    })
    .sort((a, b) => Number(asked.includes(b.player.uid)) - Number(asked.includes(a.player.uid)) || b.score - a.score)
    .slice(0, 30);
  for (const one of candidates) {
    one.alternatives = candidates
      .filter((other) => other !== one && other.pick.fit >= one.pick.fit - 5)
      .filter((other) => other.cost !== null && one.cost !== null && other.cost <= one.cost * 0.9)
      .sort((a, b) => (a.cost ?? 0) - (b.cost ?? 0))
      .slice(0, 3)
      .map((other) => other.player.uid);
  }
  return {
    place,
    starter: starter === undefined ? null : measure(f, starter, { position, inPossession, outOfPossession }),
    others,
    replaced: before.find((pick) => pick !== null && !stays.has(pick.uid)) ?? null,
    moves: others.flatMap((pick, to) => {
      const from = pick === null ? undefined : stood.get(pick.uid);
      return pick === null || from === undefined || from === to ? [] : [{ uid: pick.uid, name: pick.name, from, to }];
    }),
    limits,
    spare: squad
      .filter((p) => !stays.has(p.uid))
      .reverse()
      .map((p) => p.uid),
    candidates,
  };
}

/** What the wonderkids are worked out from besides the players: their profiles and their development records. */
export interface GrowthFixtures extends ScoutingFixtures {
  detailsOf: (player: PlayerSummary) => PlayerDetails;
  /** The ability a player gained in the last `months`; null without a record that old. */
  gainedIn: (player: PlayerSummary, months: number) => number | null;
}

/** Points of ability a year by age, from 15, as the core has them. */
const GROWTH = [5.55, 5.9, 6.25, 6.1, 5.25, 4.3, 3.55, 3.15, 2.9, 2.35, 1.6, 0.85, 0.35, 0.1, 0];
/** What each trait adds or takes a point, and the value that does neither. */
const DRIVES = [
  ["professionalism", "professionalism", 0.054, 13],
  ["determination", "determination", 0.027, 14],
  ["ambition", "ambition", 0.029, 13],
  ["natural_fitness", "naturalFitness", 0.033, 13],
] as const;
const YEARS = [1, 2, 3, 4, 5];

/** A fixture player's character: of every kind, where the profiles of good players are all alike. */
function characterOf(details: PlayerDetails): Character {
  const at = (step: number, from: number) => from + (((details.uid >> 1) * step) % (21 - from));
  return {
    professionalism: at(7, 5),
    determination: at(5, 7),
    ambition: at(11, 6),
    naturalFitness: details.attributes["natural_fitness"]?.value ?? 13,
    injuryProneness: at(3, 2),
  };
}

/** The abilities expected over the next five years with `drive`, the sum of what the traits add, and his own pace. */
function pathOf(p: PlayerSummary, drive: number, own = 0): number[] {
  const room = (left: number) => (58 * (1 - Math.exp(-Math.max(0, left) / 58))) ** 1.25;
  let ability = p.currentAbility;
  return YEARS.map((year) => {
    const age = (p.age ?? 25) + year - 1;
    const step =
      age < 30
        ? (GROWTH[age - 15] ?? 0) *
          (room(p.potentialAbility - ability) / room(35)) *
          Math.exp(drive) *
          (year === 1 ? 1 + own : 1)
        : -1.6 * (age - 29);
    ability = Math.min(p.potentialAbility, Math.max(1, ability + step));
    return ability;
  });
}

function outlookOf(p: PlayerSummary, character: Character, gained: number | null): Outlook {
  const drives = DRIVES.map(([key, trait, weight, usual]) => ({
    key,
    value: character[trait],
    adds: weight * (character[trait] - usual),
  }));
  const drive = drives.reduce((sum, { adds }) => sum + adds, 0);
  const young = (p.age ?? 25) < 25;
  // What he gained in a year over what one like him does goes on for another, in part.
  const usual = pathOf(p, drive)[0] - p.currentAbility;
  const own = gained === null || !young ? 0 : Math.max(-0.7, Math.min(1.2, (usual * (gained - usual)) / (usual ** 2 + 86)));
  const path = pathOf(p, drive, own);
  const last = path[path.length - 1];
  const stray = (year: number) => 2.7 * Math.sqrt(year);
  const near = p.potentialAbility - 10;
  return {
    years: YEARS.map((year, i) => ({
      years: year,
      expected: Math.round(path[i]),
      low: Math.round(Math.max(1, path[i] - stray(year))),
      high: Math.round(Math.min(p.potentialAbility, path[i] + stray(year))),
    })),
    chance: p.currentAbility >= near ? 100 : Math.round(100 / (1 + Math.exp((near - last) / 4))),
    pace: (p.age ?? 25) < 29 ? Math.round(100 * Math.exp(drive) * (1 + own)) : null,
    nextYear: tenth(path[0] - p.currentAbility),
    effects: drives
      .map(({ key, value, adds }) => ({ key, value, points: tenth(last - pathOf(p, drive - adds, own)[4]) }))
      .sort((a, b) => Math.abs(b.points) - Math.abs(a.points)),
    recent: gained === null || !young ? null : { gained, months: 12, points: tenth(last - pathOf(p, drive)[4]) },
  };
}

/** When the fixture game made its last youngsters. */
const INTAKE: FmDate = { year: 2026, month: 3, day: 11 };
const isNew = (p: PlayerSummary) => p.uid >= 2_002_068_000 && p.uid < 2_002_069_000 && (p.age ?? 99) <= 16;

export function wonderkids(f: GrowthFixtures, request: WonderkidRequest): Wonderkids {
  const club = humanClub(f);
  const peers = new Map<number, number[]>();
  for (const p of f.players) {
    if (p.age !== null) {
      peers.set(p.age, [...(peers.get(p.age) ?? []), p.currentAbility]);
    }
  }
  const all = f.players
    .filter((p) => !f.women.has(p.uid) && (p.age ?? 99) <= (request.maxAge ?? 21))
    .filter((p) => p.potentialAbility >= (request.minPotential ?? 140))
    .filter((p) => request.position == null || rating(f, p.uid, request.position) >= 15)
    .filter((p) => request.nation == null || p.nationUid === request.nation)
    .filter((p) => request.club == null || p.clubUid === request.club)
    .filter((p) => !request.onlyNew || isNew(p))
    .map((p): Wonderkid => {
      const own = p.clubUid === club.uid;
      const position = request.position ?? bestPositionOf(f, p.uid);
      const character = characterOf(f.detailsOf(p));
      const outlook = outlookOf(p, character, f.gainedIn(p, 12));
      const offer = own ? null : suggestion(f, p, { position, purpose: "any" }, club);
      const same = peers.get(p.age ?? 0) ?? [];
      // Young talent costs more than his ability says.
      const fee = offer?.fee == null ? null : offer.fee + Math.max(0, p.potentialAbility - 120) * 120_000;
      const valueAhead = Math.round(outlook.years[2].expected ** 3 * 9 + Math.max(0, p.potentialAbility - 120) * 150_000);
      return {
        player: p,
        position,
        character,
        outlook,
        betterThanPeers: Math.round((100 * same.filter((ability) => ability < p.currentAbility).length) / Math.max(1, same.length)),
        gained: { three: f.gainedIn(p, 3), six: f.gainedIn(p, 6), twelve: f.gainedIn(p, 12) },
        arrived: isNew(p) ? INTAKE : null,
        own,
        probability: offer?.probability ?? null,
        fee,
        wage: offer?.wage ?? null,
        price: fee === null || fee === 0 ? null : (p.uid % 71) - 35,
        valueAhead,
        profit: fee === null ? null : valueAhead - fee,
      };
    })
    .filter((kid) => !request.withinBudget || (kid.fee !== null && kid.fee <= TRANSFER_BUDGET));
  const by: Record<NonNullable<WonderkidRequest["order"]>, (kid: Wonderkid) => number> = {
    expected: (kid) => kid.outlook.years[4].expected,
    chance: (kid) => kid.outlook.chance,
    potential: (kid) => kid.player.potentialAbility,
    ability: (kid) => kid.player.currentAbility,
    gained: (kid) => kid.gained.twelve ?? -99,
    profit: (kid) => kid.profit ?? -Infinity,
    price: (kid) => -(kid.price ?? 999),
  };
  const order = by[request.order ?? "expected"];
  all.sort((a, b) => order(b) - order(a));
  return {
    clubUid: club.uid,
    recorded: all.some((kid) => kid.gained.three !== null),
    players: all.slice(0, request.limit ?? 100),
    found: all.length,
    training: 15,
  };
}

/** How likely one is the better of two in five years: from how far apart they are expected to be. */
const odds = (one: Outlook, other: Outlook) =>
  Math.round(100 / (1 + Math.exp((other.years[4].expected - one.years[4].expected) / 5)));

export function prospects(f: GrowthFixtures, uids: number[]): WeighedProspect[] {
  const found = uids.flatMap((uid) => {
    const p = f.players.find((one) => one.uid === uid);
    if (p === undefined) {
      return [];
    }
    const character = characterOf(f.detailsOf(p));
    return [{ uid, character, outlook: outlookOf(p, character, f.gainedIn(p, 12)) }];
  });
  return found.map((one) => ({
    ...one,
    better: uids.map((uid) => {
      const other = found.find((rival) => rival.uid === uid);
      return other === undefined || other === one ? null : odds(one.outlook, other.outlook);
    }),
  }));
}

/** The youth ratings of the fixture nations: made up, on the game's scale. */
const YOUTH_RATINGS: Record<string, number> = {
  Brazil: 163, France: 158, Spain: 151, Germany: 149, England: 146, Portugal: 137, Türkiye: 112, Denmark: 108, Poland: 96,
  Czechia: 91, Scotland: 84,
};

export function youthQuality(f: ScoutingFixtures): YouthQuality {
  const talents = f.players
    .filter((p) => !f.women.has(p.uid) && (p.age ?? 99) <= 19 && p.potentialAbility >= 140)
    .sort((a, b) => b.potentialAbility - a.potentialAbility);
  const summed = (from: PlayerSummary[]) => ({
    talents: from.length,
    best: from.slice(0, 3).map((p) => ({ uid: p.uid, name: p.name, potential: p.potentialAbility })),
  });
  const nations = new Map<string, number>();
  for (const { nation, nationUid } of [...f.players, ...f.clubs]) {
    if (nation !== null && nationUid !== null) {
      nations.set(nation, nationUid);
    }
  }
  return {
    nations: [...nations]
      .map(([name, nationUid]) => ({
        nationUid,
        name,
        code: name.slice(0, 3).toUpperCase(),
        rating: YOUTH_RATINGS[name] ?? 80,
        ...summed(talents.filter((p) => p.nationUid === nationUid)),
      }))
      .sort((a, b) => b.rating - a.rating),
    clubs: f.clubs
      .filter((club) => !club.women)
      .map((club, i) => ({
        uid: club.uid,
        name: club.name,
        nation: club.nation,
        nationUid: club.nationUid,
        facilities: 19 - i * 2,
        coaching: 18 - ((i * 5) % 9),
        recruitment: 17 - ((i * 3) % 7),
        ...summed(talents.filter((p) => p.clubUid === club.uid)),
      }))
      .sort((a, b) => b.facilities + b.coaching + b.recruitment - (a.facilities + a.coaching + a.recruitment))
      .map((club, i) => ({ ...club, place: i + 1 })),
  };
}

/** The attributes that go first with age. */
const FADING = new Set(["acceleration", "agility", "pace", "stamina", "jumping_reach", "natural_fitness"]);

export function playerFuture(f: GrowthFixtures, p: PlayerSummary): FutureProfile {
  const details = f.detailsOf(p);
  const character = characterOf(details);
  const outlook = outlookOf(p, character, f.gainedIn(p, 12));
  const keys = Object.keys(details.attributes);
  const keeper = (details.positionRatings.gk ?? 0) >= 15;
  const own = keys.map((key) => details.attributes[key]?.value ?? 1);
  const value = (ability: number) => Math.round(ability ** 3 * 9);
  /** Him at an ability: every attribute he uses moves with it, some more than others. */
  const at = (ability: number, age: number): Scenario => ({
    ability,
    value: details.value === null ? null : value(ability),
    attributes: own.map((now, i) => {
      const used = !["injury_proneness", "dirtiness", "versatility", "consistency", "important_matches"].includes(keys[i]);
      const grown = used && (keeper || now > 4) ? ((ability - p.currentAbility) / 13) * (0.5 + ((p.uid + i * 7) % 10) / 10) : 0;
      const faded = age > 30 && FADING.has(keys[i]) ? (age - 30) * 0.7 : 0;
      return Math.max(1, Math.min(20, Math.round(now + grown - faded)));
    }),
  });
  const age = p.age ?? 25;
  return {
    uid: p.uid,
    outlook,
    character,
    training: 15,
    keys,
    now: { ability: p.currentAbility, value: details.value, attributes: own },
    years: outlook.years.map(({ years, low, expected }) => ({
      years,
      age: age + years,
      low: at(low, age + years),
      expected: at(expected, age + years),
      potential: at(p.potentialAbility, age + years),
    })),
  };
}
