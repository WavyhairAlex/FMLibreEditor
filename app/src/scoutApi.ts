// The Scouting tab's own commands beyond the advice (see `editing.ts` for those): the squad for its tactic, a transfer
// planned before it is made, the lists of opportunities, players like a given one, the wonderkids and what a player may
// become, a player's fit for the roles he can play, saving a scout report, and the club's youth intakes with the cities
// a city of birth can be set to. All of them only read the game.

import { invoke } from "@tauri-apps/api/core";
import { call, inTauri } from "./api";
import type {
  City,
  ExportReport,
  FutureProfile,
  Opportunities,
  OpportunityRequest,
  PlacePlan,
  PlanRequest,
  PlayerDetails,
  RoleFit,
  Similar,
  SimilarRequest,
  SquadPlan,
  TransferPlan,
  WeighedProspect,
  WonderkidRequest,
  Wonderkids,
  YouthIntakes,
  YouthQuality,
} from "./types";

/**
 * The squad of the user's club for the tactic its first team plays: its elevens, who can play each place, and the
 * formations that suit it. The injured and the banned count only with `withUnavailable`. Fails with
 * `scouting.noTactic` where the tactic cannot be read, as the two plans below do.
 */
export const squadPlan = (withUnavailable: boolean) => call<SquadPlan>("squad_plan", { withUnavailable });

/** The user's club as a transfer is planned against it: its eleven, its budgets and its league's limits. */
export const transferPlan = () => call<TransferPlan>("transfer_plan");

/** The players to sign for one place of the tactic, and what each would change. */
export const placePlan = (request: PlanRequest) => call<PlacePlan>("place_plan", { request });

/** Reads the leagues' squad rules, once a connection, which takes a second or two; whether they are read now. */
export const readSquadLimits = () => call<boolean>("read_squad_limits");

/** The young players with the most to come. */
export const findWonderkids = (request: WonderkidRequest) => call<Wonderkids>("wonderkids", { request });

/** What the players `uids` may become, weighed against each other. */
export const weighProspects = (uids: number[]) => call<WeighedProspect[]>("prospects", { uids });

/** The nations and the clubs by how good they are at bringing players up. */
export const youthQuality = () => call<YouthQuality>("youth_quality");

/** What the player `uid` may be in one to five years. */
export const playerFuture = (uid: number) => call<FutureProfile>("player_future", { uid });

/** The players of one list of opportunities, and how many every list holds. */
export const scoutingOpportunities = (request: OpportunityRequest) =>
  call<Opportunities>("scouting_opportunities", { request });

/** Players like the player `request.uid`, most alike first. */
export const scoutingSimilar = (request: SimilarRequest) => call<Similar>("scouting_similar", { request });

/** How well the player `uid` fits every role of a line he can play: the Role fit section of his Tactics tab. */
export const roleFit = (uid: number) => call<RoleFit[]>("role_fit", { uid });

/** Everything the profile shows of a player: what a comparison and a report are made from. */
export const playerDetails = (uid: number) => call<PlayerDetails>("player_details", { uid });

/** What a scout report is saved as: its picture, or a PDF page with the picture on it. */
export type ReportFormat = "png" | "pdf";

/**
 * Saves a scout report to a new file in the exports folder, named after the player `uid`. The file goes as the
 * request's body, not as JSON.
 */
export async function saveScoutReport(uid: number, bytes: Uint8Array, format: ReportFormat): Promise<ExportReport> {
  if (!inTauri) {
    const { mockInvoke } = await import("./dev/mock");
    return mockInvoke<ExportReport>("save_scout_report", { uid, format, size: bytes.byteLength });
  }
  return invoke<ExportReport>("save_scout_report", bytes, {
    headers: { "x-fmlibre-player": String(uid), "x-fmlibre-format": format },
  });
}

/** The youth intakes of the club `club`, or of the user's club when none is given, the newest first. */
export const youthIntakes = (club: number | null) => call<YouthIntakes>("youth_intakes", { club });

/** The cities the players of the save were born in, by name: what a city of birth can be set to. */
export const birthCities = () => call<City[]>("birth_cities");
