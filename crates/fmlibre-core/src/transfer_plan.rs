//! What signing a player would do to a club before he is signed: how much stronger its best eleven gets and whom he
//! replaces there, what is left of its budgets, what he costs over three years, and whom its league's squad limits
//! count beside him.
//!
//! A signing is weighed for one place of the tactic. He takes it, and the club's players are given the other ten
//! anew, for the highest total fit (see `best_eleven.rs`): the one who held the place may move to another, so the
//! player who drops out is not always the one he replaces there. That new ten is the same whoever is signed, so one
//! answer holds it for every candidate.
//!
//! Fits, fees, wages and probabilities are the editor's estimates (see `scouting.rs`). Everything here only reads
//! memory: planning writes nothing to the game.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::best_eleven::{Averages, Board, ElevenPick, assign, best_eleven};
use crate::clubs::ClubSummary;
use crate::formations::formation_name;
use crate::index::SearchIndex;
use crate::players::{PlayerIndex, PlayerSummary};
use crate::scout_lists::best_position;
use crate::scouting::{
    Buyer, ClubTactic, ElevenOf, Fitting, Looking, Measure, Purpose, SCOUT_POSITIONS, ScoutError, ScoutRequest,
    Suggestion, TacticSlot, fitting,
};
use crate::session::Session;
use crate::squad_limits::{LimitCount, Passport, SquadLimits};

/// The weeks of wages in the cost of a signing: three years.
pub const PLANNED_WEEKS: i64 = 3 * 52;

/// The most candidates for a place.
const MOST_CANDIDATES: usize = 60;

/// The most alternatives named for a candidate.
const MOST_ALTERNATIVES: usize = 3;

/// How many points of fit an alternative may lack.
const CLOSE: f32 = 5.0;

/// How likely an alternative must be to join, unless the candidate himself is less likely.
const WITHIN_REACH: u8 = 40;

/// How many points more a candidate must add to the eleven elsewhere for the plan to say so.
const MUCH_BETTER: f32 = 3.0;

/// The eleven's place and who has it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedPlace {
    pub place: TacticSlot,
    pub pick: Option<ElevenPick>,
}

/// A player of the squad, as a plan names him.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanMember {
    pub uid: u32,
    pub name: String,
    /// The position he plays best, a key of `SCOUT_POSITIONS`.
    pub position: &'static str,
    pub age: Option<u16>,
}

/// The club as it is, which a transfer is planned against.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferPlan {
    /// The tactic's style as the game codes it, and its formation by its lines ("4-2-3-1").
    pub style: Option<String>,
    pub formation: Option<String>,
    /// The best eleven of the squad for the tactic, and how well it fits.
    pub places: Vec<PlannedPlace>,
    pub average: Averages,
    /// What the club can still pay, pounds (a week for the wages); none where its finances are not known.
    pub transfer_budget: Option<i64>,
    pub wage_room: Option<i64>,
    /// The squad a league's limits count.
    pub squad: Vec<PlanMember>,
    /// How the squad stands against its league's limits; none until the league's rules are read.
    pub limits: Option<Vec<LimitCount>>,
}

/// What a plan for a place is asked for.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlanRequest {
    /// The place, by its index in the tactic; none for the one where the first of `uids` adds most.
    pub place: Option<usize>,
    /// Only players the club can pay, and only those who fit the place better than whoever has it.
    pub within_budget: bool,
    pub better: bool,
    pub max_age: Option<u16>,
    /// Players to weigh whatever else is asked: picked from a list, or found by name.
    pub uids: Vec<u32>,
}

/// A player who changes places when someone else is signed for one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanMove {
    pub uid: u32,
    pub name: String,
    pub from: usize,
    pub to: usize,
}

/// Someone to sign for the place.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    /// His `gain` is what the eleven gains with him at this place, wherever else he may add more.
    #[serde(flatten)]
    pub suggestion: Suggestion,
    /// Him at the place.
    pub pick: ElevenPick,
    /// How well the eleven fits with him in it.
    pub average: Averages,
    /// What he would cost over three years, his fee and his wages, pounds; none where either is not known.
    pub cost: Option<i64>,
    /// For each limit, in their order, whether it would count him.
    pub counts: Vec<bool>,
    /// Those of the others who would cost less over three years and fit nearly as well, the cheapest first, by UID.
    pub alternatives: Vec<u32>,
    /// The place of the tactic he would add much more at, if there is one.
    pub better_at: Option<usize>,
}

/// The plan for one place of the tactic.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacePlan {
    pub place: usize,
    /// Who has the place now, measured as the candidates are.
    pub starter: Option<Fitting>,
    /// Who has the other places once someone is signed for this one, by place; none at the place itself.
    pub others: Vec<Option<ElevenPick>>,
    /// Who drops out of the eleven, and who changes places in it.
    pub replaced: Option<ElevenPick>,
    pub moves: Vec<PlanMove>,
    /// The squad against its league's limits beside the signing; none until the league's rules are read.
    pub limits: Option<Vec<LimitCount>>,
    /// The UIDs of the squad's players who would not start, the least needed first: whom to leave out of the squad if
    /// a limit leaves no room.
    pub spare: Vec<u32>,
    pub candidates: Vec<Candidate>,
}

/// The eleven once someone is signed for `place`: by place the index of the club's player there, none at the place
/// itself.
fn others_at(gains: &[Vec<i64>], place: usize, squad: usize) -> Vec<Option<usize>> {
    let rows: Vec<Vec<i64>> =
        gains.iter().enumerate().filter(|&(k, _)| k != place).map(|(_, row)| row.clone()).collect();
    let mut others = assign(&rows, squad);
    others.insert(place, None);
    others
}

/// What a candidate is weighed by against the others.
struct Offer {
    uid: u32,
    fit: f32,
    cost: Option<i64>,
    probability: u8,
}

/// For each of the `offers`, the others who would do nearly as well for less over three years, the cheapest first: at
/// most [`CLOSE`] points of fit below him yet above `now`, the fit of whoever has the place, at least a tenth
/// cheaper, and within reach of the club.
fn alternatives(offers: &[Offer], now: f32) -> Vec<Vec<u32>> {
    offers
        .iter()
        .map(|chosen| {
            let Some(cost) = chosen.cost else {
                return Vec::new();
            };
            let mut cheaper: Vec<(i64, u32)> = offers
                .iter()
                .filter(|other| other.uid != chosen.uid)
                .filter(|other| other.fit >= chosen.fit || (other.fit >= chosen.fit - CLOSE && other.fit > now))
                .filter(|other| other.probability >= WITHIN_REACH.min(chosen.probability))
                .filter_map(|other| other.cost.map(|cost| (cost, other.uid)))
                .filter(|(less, _)| less * 10 <= cost * 9)
                .collect();
            cheaper.sort_unstable();
            cheaper.into_iter().take(MOST_ALTERNATIVES).map(|(_, uid)| uid).collect()
        })
        .collect()
}

/// What a signing costs over three years.
fn three_years(fee: Option<i64>, wage: Option<i64>) -> Option<i64> {
    fee.zip(wage).map(|(fee, wage)| fee + wage * PLANNED_WEEKS)
}

/// The position a slot is scouted for: its own, or the first of its line.
fn slot_position(slot: &TacticSlot) -> Option<&'static str> {
    slot.position
        .or_else(|| SCOUT_POSITIONS.iter().find(|position| Some(position.lines[0]) == slot.line).map(|p| p.key))
}

/// The squad's players who do not start in `eleven` (indexes into the squad), the least needed first: those who would
/// not be the second choice anywhere either, then by how well they fit the place that suits them best.
fn least_needed(gains: &[Vec<i64>], eleven: &[Option<usize>], squad: usize) -> Vec<usize> {
    let starters: HashSet<usize> = eleven.iter().flatten().copied().collect();
    let rest: Vec<usize> = (0..squad).filter(|i| !starters.contains(i)).collect();
    let rest_gains: Vec<Vec<i64>> = gains.iter().map(|row| rest.iter().map(|&i| row[i]).collect()).collect();
    let second: HashSet<usize> = assign(&rest_gains, rest.len()).into_iter().flatten().map(|i| rest[i]).collect();
    let mut spare = rest;
    spare.sort_by_key(|&i| (second.contains(&i), gains.iter().map(|row| row[i]).max().unwrap_or(0)));
    spare
}

impl Session {
    /// The club as it is: its best eleven of `squad` for `tactic`, its budgets, and how it stands against `limits`,
    /// its league's, where they are read.
    pub fn transfer_plan(
        &self,
        tactic: &ClubTactic,
        squad: &[&PlayerSummary],
        buyer: &Buyer<'_>,
        limits: Option<&SquadLimits>,
    ) -> TransferPlan {
        let eleven = best_eleven(&tactic.slots, squad);
        let positions: Option<Vec<&'static str>> = tactic.slots.iter().map(|slot| slot.position).collect();
        let starters: Vec<u32> = eleven.places.iter().filter_map(|place| place.first.as_ref()).map(|p| p.uid).collect();
        TransferPlan {
            style: tactic.style.clone(),
            formation: positions.as_deref().and_then(formation_name),
            average: eleven.average,
            places: eleven.places.into_iter().map(|p| PlannedPlace { place: p.place, pick: p.first }).collect(),
            transfer_budget: buyer.transfer_budget,
            wage_room: buyer.wage_room(),
            squad: squad
                .iter()
                .map(|player| PlanMember {
                    uid: player.uid,
                    name: player.name.clone(),
                    position: best_position(player),
                    age: player.age,
                })
                .collect(),
            limits: limits.map(|limits| limits.count(&self.passports(squad, limits, buyer.club), &starters)),
        }
    }

    /// The plan for one place of `slots` (see [`PlacePlan`]): the eleven of `squad` around a signing, and the players
    /// to sign for it, those asked for by UID first and then the scout's picks, best first.
    #[allow(clippy::too_many_arguments)]
    pub fn place_plan(
        &self,
        request: &PlanRequest,
        slots: &[TacticSlot],
        squad: &[&PlayerSummary],
        buyer: &Buyer<'_>,
        players: &PlayerIndex,
        clubs: &SearchIndex<ClubSummary>,
        human_clubs: &[u32],
        limits: Option<&SquadLimits>,
    ) -> Result<PlacePlan, ScoutError> {
        let board = Board::new(slots, squad);
        let asked: Vec<&PlayerSummary> = request.uids.iter().filter_map(|&uid| players.get(uid)).collect();
        let own = |player: &&&PlayerSummary| {
            player.club_uid == Some(buyer.club.uid) || self.contract_club(player) == Some(buyer.club.uid)
        };
        if let Some(player) = asked.iter().find(own) {
            return Err(ScoutError::OwnPlayer { name: player.name.clone() });
        }
        let place = request
            .place
            .filter(|&place| place < slots.len())
            .or_else(|| asked.first().and_then(|player| board.best_place(player)))
            .unwrap_or(0);
        let Some(slot) = slots.get(place) else {
            return Err(ScoutError::NoTactic { club: buyer.club.uid });
        };
        let holder = board.eleven[place].map(|i| ElevenPick::new(squad[i], board.fit(place, squad[i])));
        let now = holder.as_ref().map_or(0.0, |pick| pick.fit);

        // The other ten, and what that changes.
        let others = others_at(&board.gains, place, squad.len());
        let picks: Vec<Option<ElevenPick>> = others
            .iter()
            .enumerate()
            .map(|(k, pick)| pick.map(|i| ElevenPick::new(squad[i], board.fit(k, squad[i]))))
            .collect();
        let dropped = |i: usize| !others.contains(&Some(i));
        let replaced = board.eleven[place]
            .filter(|&i| dropped(i))
            .map(|i| (place, i))
            .or_else(|| {
                board.eleven.iter().enumerate().filter_map(|(k, pick)| pick.map(|i| (k, i))).find(|&(_, i)| dropped(i))
            })
            .map(|(k, i)| ElevenPick::new(squad[i], board.fit(k, squad[i])));
        let moves = others
            .iter()
            .enumerate()
            .filter_map(|(to, pick)| {
                let i = (*pick)?;
                let from = board.eleven.iter().position(|&held| held == Some(i))?;
                (from != to).then(|| PlanMove { uid: squad[i].uid, name: squad[i].name.clone(), from, to })
            })
            .collect();

        // Who to sign there.
        let scouted = ScoutRequest {
            position: slot_position(slot).ok_or(ScoutError::NotPlaced)?.to_owned(),
            in_possession: slot.in_possession.map(str::to_owned),
            out_of_possession: slot.out_of_possession.map(str::to_owned),
            purpose: Purpose::Any,
            max_age: request.max_age,
            within_budget: request.within_budget,
            min_fit: (request.better && now > 0.0).then_some(now as u8),
            limit: Some(200),
            ..ScoutRequest::default()
        };
        let eleven = ElevenOf { slots, squad };
        let mut suggestions = self.scout(&scouted, buyer, players, clubs, human_clubs, Some(eleven))?.suggestions;
        suggestions.retain(|s| {
            !asked.iter().any(|player| player.uid == s.fitting.player.uid)
                && (!request.better || board.fit(place, &s.fitting.player).fit > now)
        });
        suggestions.truncate(MOST_CANDIDATES);
        let named = self.suggestions_of(&asked, &scouted, buyer, clubs, &board)?;
        suggestions.splice(0..0, named);

        let offers: Vec<Offer> = suggestions
            .iter()
            .map(|s| Offer {
                uid: s.fitting.player.uid,
                fit: board.fit(place, &s.fitting.player).fit,
                cost: three_years(s.fee, s.wage),
                probability: s.probability,
            })
            .collect();
        let passports = |of: &[&PlayerSummary]| limits.map(|limits| self.passports(of, limits, buyer.club));
        let signings: Vec<&PlayerSummary> = suggestions.iter().map(|s| &s.fitting.player).collect();
        let signing_passports = passports(&signings);
        let counts = |i: usize| -> Vec<bool> {
            limits.zip(signing_passports.as_ref()).map_or_else(Vec::new, |(limits, passports)| {
                limits.limits.iter().map(|limit| limit.counts(&passports[i].1)).collect()
            })
        };
        let candidates = suggestions
            .iter()
            .enumerate()
            .zip(alternatives(&offers, now))
            .map(|((i, suggestion), alternatives)| {
                let player = &suggestion.fitting.player;
                let pick = ElevenPick::new(player, board.fit(place, player));
                let average = Averages::of(
                    slots
                        .iter()
                        .enumerate()
                        .map(|(k, slot)| (slot, if k == place { Some(&pick) } else { picks[k].as_ref() })),
                );
                let here = board.gain_at(place, &others, player);
                Candidate {
                    average,
                    cost: offers[i].cost,
                    counts: counts(i),
                    alternatives,
                    better_at: better_elsewhere(suggestion, place, here),
                    pick,
                    suggestion: Suggestion { gain: Some(here), gain_slot: Some(place), ..suggestion.clone() },
                }
            })
            .collect();
        let starters: Vec<u32> = picks.iter().flatten().map(|pick| pick.uid).collect();
        let measure = Measure::new(&scouted)?;
        Ok(PlacePlan {
            place,
            starter: board.eleven[place].and_then(|i| Some(fitting(squad[i], measure.of(squad[i])?))),
            replaced,
            moves,
            limits: limits.zip(passports(squad)).map(|(limits, squad)| limits.count(&squad, &starters)),
            spare: least_needed(&board.gains, &others, squad.len()).into_iter().map(|i| squad[i].uid).collect(),
            others: picks,
            candidates,
        })
    }

    /// The players picked by hand as suggestions for the place `request` describes, whatever else it asks.
    fn suggestions_of(
        &self,
        asked: &[&PlayerSummary],
        request: &ScoutRequest,
        buyer: &Buyer<'_>,
        clubs: &SearchIndex<ClubSummary>,
        board: &Board,
    ) -> Result<Vec<Suggestion>, ScoutError> {
        if asked.is_empty() {
            return Ok(Vec::new());
        }
        let measure = Measure::new(request)?;
        let looking = Looking { buyer, clubs, today: self.game_date(), wage_room: buyer.wage_room() };
        Ok(asked
            .iter()
            .filter_map(|player| {
                let mut suggestion =
                    self.suggestion(player, measure.of(player)?, self.contract_club(player), Purpose::Any, &looking);
                let (gain, slot) = board.gain(player);
                (suggestion.gain, suggestion.gain_slot) = (Some(gain), slot);
                Some(suggestion)
            })
            .collect())
    }

    /// What `limits` count of each of the `players`, by UID.
    fn passports(&self, players: &[&PlayerSummary], limits: &SquadLimits, club: &ClubSummary) -> Vec<(u32, Passport)> {
        if limits.limits.is_empty() {
            return players.iter().map(|player| (player.uid, Passport::default())).collect();
        }
        players.iter().map(|player| (player.uid, self.passport(player, limits.nation_uid, club.uid))).collect()
    }
}

/// The place the eleven would gain much more from him at than the `here` it gains at `place`, if there is one.
fn better_elsewhere(suggestion: &Suggestion, place: usize, here: f32) -> Option<usize> {
    let elsewhere = suggestion.gain_slot.filter(|&slot| slot != place)?;
    (suggestion.gain? >= here.max(0.0) + MUCH_BETTER).then_some(elsewhere)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_is_signed_the_other_ten_are_the_best_there_are() {
        // Three places and four players: 0 has the first place, 1 the second, 2 the third.
        let gains = vec![vec![90, 80, 0, 10], vec![0, 70, 0, 60], vec![0, 0, 50, 0]];
        assert_eq!(assign(&gains, 4), vec![Some(0), Some(1), Some(2)]);
        // With someone signed for the first, 0 plays nowhere.
        assert_eq!(others_at(&gains, 0, 4), vec![None, Some(1), Some(2)]);
        // For the second, 1 is left out, as he fits the first less than 0.
        assert_eq!(others_at(&gains, 1, 4), vec![Some(0), None, Some(2)]);
        // One who held the place moves where he is the best that is left.
        let gains = vec![vec![90, 80], vec![85, 0]];
        assert_eq!(assign(&gains, 2), vec![Some(1), Some(0)]);
        assert_eq!(others_at(&gains, 1, 2), vec![Some(0), None]);
    }

    #[test]
    fn alternatives_are_cheaper_and_nearly_as_good() {
        let offer = |uid, fit, cost: i64, probability| Offer { uid, fit, cost: Some(cost), probability };
        let offers = [
            offer(1, 88.0, 100, 60),
            // Better and cheaper, a little worse and cheaper, too much worse, hardly cheaper, out of reach.
            offer(2, 90.0, 80, 50),
            offer(3, 83.0, 40, 50),
            offer(4, 82.9, 10, 90),
            offer(5, 88.0, 91, 90),
            offer(6, 88.0, 50, 20),
            Offer { uid: 7, fit: 95.0, cost: None, probability: 90 },
        ];
        let found = alternatives(&offers, 76.0);
        assert_eq!(found[0], vec![3, 2]);
        // For one whom the club would hardly get, so may the alternative be.
        assert_eq!(found[5], vec![3]);
        assert!(found[6].is_empty());
        // Nobody below whoever has the place already.
        assert_eq!(alternatives(&offers, 85.0)[0], vec![2]);
    }

    #[test]
    fn who_is_needed_least() {
        // Two places, five players: 0 and 1 start, 2 and 3 are the second choices, 4 is neither.
        let gains = vec![vec![90, 0, 60, 0, 30], vec![0, 80, 0, 40, 35]];
        assert_eq!(least_needed(&gains, &[Some(0), Some(1)], 5), vec![4, 3, 2]);
        assert_eq!(least_needed(&gains, &[], 0), Vec::<usize>::new());
    }

    #[test]
    fn three_years_are_the_fee_and_156_weeks() {
        assert_eq!(three_years(Some(8_500_000), Some(27_000)), Some(12_712_000));
        assert_eq!(three_years(None, Some(27_000)), None);
    }
}
