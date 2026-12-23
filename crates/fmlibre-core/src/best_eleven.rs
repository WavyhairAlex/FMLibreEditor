//! The best eleven for the tactic a human manager plays with a team, and what a signing would add to it.
//!
//! The places are read straight from the game's tactics manager ([`Session::tactic_in_use`]): a handful of small
//! reads, no pass over memory. A player's fit for a place is his fit for its two roles, 0 to 100 as the scout's advice
//! has it (see [`crate::Fitting`]), at the place's positions, with the ball and without it apart; the best eleven is
//! the assignment of the squad to the places with the highest total fit, found exactly (the Hungarian method), and the
//! second choices are the best assignment again among those it left out.
//!
//! Around it, [`squad_plan`] says the rest a manager asks of his squad for a tactic: everyone who can play a place,
//! the best first, with the attributes that would raise his fit there most; the rotation, who are in neither eleven;
//! and which formation suits the squad best (see `formations.rs`).
//!
//! The fits are the editor's own estimate, from its own weights: the game keeps no such number. Everything here only
//! reads memory.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::clubs::ClubSummary;
use crate::details::ATTRIBUTE_GROUPS;
use crate::filter::attribute_keys;
use crate::formations::{FormationFit, formation_name, formations_for};
use crate::players::{PlayerIndex, PlayerSummary};
use crate::scouting::{
    ClubTactic, IN_POSSESSION_SHARE, Phase, TacticSlot, one_decimal, out_of_hundred, position_factor, role,
    role_rating, weights,
};
use crate::session::Session;
use crate::transfer::MoveError;

/// How well a player fits one place of a tactic, 0–100 to one decimal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaceFit {
    /// The two below together, the one with the ball counting for a little more (`IN_POSSESSION_SHARE`), or the one
    /// known; for a place whose roles the editor knows neither of, his current ability in their stead. 0 where he
    /// cannot play there.
    pub fit: f32,
    /// His fit for the place's role with the ball at its position, and for its role without the ball at its position
    /// then; none for a role the editor does not know.
    pub fit_in: Option<f32>,
    pub fit_out: Option<f32>,
    /// His attributes for the roles, 1–20, less what he lacks at the position: what tells two apart who fit alike, and
    /// one whose attributes are below the scale from one who cannot play there (0).
    pub(crate) rating: f32,
}

impl PlaceFit {
    /// What the place gains with him, which the assignment adds up exactly: his fit in tenths, and far below it what
    /// tells two who fit alike apart. 0 only for one who cannot play there.
    pub(crate) fn gain(&self) -> i64 {
        gain_of(self.fit, self.rating)
    }
}

/// How much a tenth of fit weighs against a tenth of a rating in [`PlaceFit::gain`]: the ratings of a whole eleven
/// come to no more than 2,200 tenths, far less than one tenth of fit.
const FIT: i64 = 10_000;

/// See [`PlaceFit::gain`].
pub(crate) fn gain_of(fit: f32, rating: f32) -> i64 {
    tenths(fit) * FIT + tenths(rating)
}

/// The fit in a total of gains (see [`PlaceFit::gain`]), in tenths.
pub(crate) fn fit_of(total: i64) -> i64 {
    total / FIT
}

/// One place prepared for weighing players: its roles' attribute weights and its positions.
pub(crate) struct Place {
    with: Option<Vec<(usize, f32)>>,
    without: Option<Vec<(usize, f32)>>,
    /// Its positions with and without the ball, as indexes into the ratings; without the ball the one with it where
    /// the place has none.
    at: Option<usize>,
    at_without: Option<usize>,
    /// The positions of its line, on its side where known: what a position not known is rated from (his best of them).
    line: &'static [usize],
}

/// Where the position `key` is in the ratings.
fn position_index(key: Option<&str>) -> Option<usize> {
    key.and_then(|key| crate::POSITIONS.iter().position(|&position| position == key))
}

impl Place {
    fn new(slot: &TacticSlot, places: &HashMap<&str, usize>) -> Self {
        let weighted =
            |phase: Phase, key: Option<&str>| key.and_then(|key| role(phase, key)).map(|role| weights(role, places));
        let at = position_index(slot.position);
        Place {
            with: weighted(Phase::InPossession, slot.in_possession),
            without: weighted(Phase::OutOfPossession, slot.out_of_possession),
            at,
            at_without: position_index(slot.position_without).or(at),
            line: slot.line.map_or(&[], |line| line.positions(slot.side)),
        }
    }

    /// The player's rating at the position `at`, or his best at the place's line where it is not known.
    fn rating(&self, at: Option<usize>, ratings: &[u8; 15]) -> u8 {
        match at {
            Some(i) => ratings[i],
            None => self.line.iter().map(|&i| ratings[i]).max().unwrap_or(0),
        }
    }

    pub(crate) fn fit(&self, player: &PlayerSummary) -> PlaceFit {
        let ratings = &player.position_ratings;
        // His attributes for a role, and how much of them he brings to its position.
        let phase = |weights: &Option<Vec<(usize, f32)>>, at: Option<usize>| {
            let rating = role_rating(&player.attributes, weights.as_deref()?)?;
            Some((rating, position_factor(self.rating(at, ratings))))
        };
        let with = phase(&self.with, self.at);
        let without = phase(&self.without, self.at_without);
        let both = |with: f32, without: f32| IN_POSSESSION_SHARE * with + (1.0 - IN_POSSESSION_SHARE) * without;
        let (fit, rating) = match (with, without) {
            (Some((ip, at)), Some((oop, then))) => {
                (both(out_of_hundred(ip, at), out_of_hundred(oop, then)), both(ip * at, oop * then))
            }
            (Some((one, factor)), None) | (None, Some((one, factor))) => (out_of_hundred(one, factor), one * factor),
            (None, None) => {
                let factor = position_factor(self.rating(self.at, ratings));
                let ability = f32::from(player.current_ability) / 10.0;
                (out_of_hundred(ability, factor), ability * factor)
            }
        };
        let known = |phase: Option<(f32, f32)>| phase.map(|(one, factor)| one_decimal(out_of_hundred(one, factor)));
        PlaceFit { fit: one_decimal(fit), fit_in: known(with), fit_out: known(without), rating }
    }

    /// The attributes the place's roles lean on, by their place in a player's attributes, each with how much one more
    /// point of it (1–20) raises his fit there. None for a place whose roles the editor does not know.
    fn raises(&self, player: &PlayerSummary) -> Vec<(usize, f32)> {
        let ratings = &player.position_ratings;
        let both = self.with.is_some() && self.without.is_some();
        let mut out: Vec<(usize, f32)> = Vec::new();
        for (weights, at, share) in
            [(&self.with, self.at, IN_POSSESSION_SHARE), (&self.without, self.at_without, 1.0 - IN_POSSESSION_SHARE)]
        {
            let Some(weights) = weights else {
                continue;
            };
            let factor = position_factor(self.rating(at, ratings)) * if both { share } else { 1.0 };
            let total: f32 = weights.iter().map(|(_, weight)| weight).sum();
            for &(i, weight) in weights {
                let gain = POINT * factor * weight / total;
                match out.iter_mut().find(|(place, _)| *place == i) {
                    Some((_, known)) => *known += gain,
                    None => out.push((i, gain)),
                }
            }
        }
        out
    }
}

/// How many points of fit a whole point of a role's rating is worth (see `out_of_hundred`).
const POINT: f32 = 100.0 / 12.0;

/// The rating from which a role has all it asks of an attribute (see `out_of_hundred`): what is below is worth
/// raising.
const FULL: u8 = 17;

/// The places of `slots`, prepared.
pub(crate) fn prepare(slots: &[TacticSlot]) -> Vec<Place> {
    let places: HashMap<&str, usize> = attribute_keys(ATTRIBUTE_GROUPS).enumerate().map(|(i, key)| (key, i)).collect();
    slots.iter().map(|slot| Place::new(slot, &places)).collect()
}

/// A player's fit for the place `slot` (see [`PlaceFit`]).
pub fn place_fit(slot: &TacticSlot, player: &PlayerSummary) -> PlaceFit {
    prepare(std::slice::from_ref(slot))[0].fit(player)
}

/// A number in tenths, whole.
fn tenths(fit: f32) -> i64 {
    (fit * 10.0).round() as i64
}

/// The column each row takes in the assignment of rows to columns, one column a row and one row a column, whose total
/// of `gains` (by row, then by column, `columns` of them) is highest: the Hungarian method, on costs that are the gains
/// turned round. A row whose column would gain nothing takes none.
pub(crate) fn assign(gains: &[Vec<i64>], columns: usize) -> Vec<Option<usize>> {
    let n = gains.len();
    if n == 0 || columns == 0 {
        return vec![None; n];
    }
    // Columns that gain nothing make up for fewer columns than rows.
    let m = columns.max(n);
    let cost = |row: usize, column: usize| if column < columns { -gains[row][column] } else { 0 };
    const INFINITE: i64 = i64::MAX / 4;
    // The potentials of the rows and the columns, the row each column is given (1-based, 0 for none) and the way back.
    let mut u = vec![0i64; n + 1];
    let mut v = vec![0i64; m + 1];
    let mut given = vec![0usize; m + 1];
    let mut way = vec![0usize; m + 1];
    for row in 1..=n {
        given[0] = row;
        let mut j0 = 0;
        let mut least = vec![INFINITE; m + 1];
        let mut used = vec![false; m + 1];
        loop {
            used[j0] = true;
            let i0 = given[j0];
            let (mut delta, mut j1) = (INFINITE, 0);
            for j in 1..=m {
                if !used[j] {
                    let reduced = cost(i0 - 1, j - 1) - u[i0] - v[j];
                    if reduced < least[j] {
                        least[j] = reduced;
                        way[j] = j0;
                    }
                    if least[j] < delta {
                        delta = least[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=m {
                if used[j] {
                    u[given[j]] += delta;
                    v[j] -= delta;
                } else {
                    least[j] -= delta;
                }
            }
            j0 = j1;
            if given[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            given[j0] = given[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    let mut out = vec![None; n];
    for (j, &row) in given.iter().enumerate().skip(1) {
        if row != 0 && j <= columns && gains[row - 1][j - 1] > 0 {
            out[row - 1] = Some(j - 1);
        }
    }
    out
}

/// The total of an assignment's gains.
pub(crate) fn total_of(gains: &[Vec<i64>], assigned: &[Option<usize>]) -> i64 {
    assigned.iter().enumerate().filter_map(|(row, column)| column.map(|column| gains[row][column])).sum()
}

/// One player picked for a place, with his fit there (see [`PlaceFit`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ElevenPick {
    pub uid: u32,
    pub name: String,
    pub fit: f32,
    pub fit_in: Option<f32>,
    pub fit_out: Option<f32>,
}

impl ElevenPick {
    pub(crate) fn new(player: &PlayerSummary, fit: PlaceFit) -> Self {
        let PlaceFit { fit, fit_in, fit_out, .. } = fit;
        ElevenPick { uid: player.uid, name: player.name.clone(), fit, fit_in, fit_out }
    }
}

/// A place of the tactic with its first and its second choice; none where nobody can play it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ElevenPlace {
    pub place: TacticSlot,
    pub first: Option<ElevenPick>,
    pub second: Option<ElevenPick>,
}

/// How well an eleven fits its places, 0–100 to one decimal: the mean over all the places, one left empty counting
/// nothing; with the ball and without it over the places whose role then the editor knows, none where it knows none.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Averages {
    pub fit: f32,
    pub fit_in: Option<f32>,
    pub fit_out: Option<f32>,
}

impl Averages {
    /// Of the `places` with their picks.
    pub(crate) fn of<'a>(picks: impl Iterator<Item = (&'a TacticSlot, Option<&'a ElevenPick>)> + Clone) -> Self {
        let mean = |fits: &mut dyn Iterator<Item = f32>| {
            let (mut sum, mut count) = (0.0, 0u8);
            for fit in fits {
                sum += fit;
                count += 1;
            }
            (count > 0).then(|| one_decimal(sum / f32::from(count)))
        };
        let known = |phase: fn(&TacticSlot) -> bool, fit: fn(&ElevenPick) -> Option<f32>| {
            let mut fits =
                picks.clone().filter(|(slot, _)| phase(slot)).map(|(_, pick)| pick.and_then(fit).unwrap_or(0.0));
            mean(&mut fits)
        };
        Averages {
            fit: mean(&mut picks.clone().map(|(_, pick)| pick.map_or(0.0, |pick| pick.fit))).unwrap_or(0.0),
            fit_in: known(|slot| slot.in_possession.is_some(), |pick| pick.fit_in),
            fit_out: known(|slot| slot.out_of_possession.is_some(), |pick| pick.fit_out),
        }
    }
}

/// The best eleven for a tactic's places, and the second.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BestEleven {
    pub places: Vec<ElevenPlace>,
    /// How well the first choices fit, and the second ones.
    pub average: Averages,
    pub second_average: Averages,
}

/// The fits of a squad for a tactic's places, by place, then by player.
struct Fits {
    places: Vec<Place>,
    fits: Vec<Vec<PlaceFit>>,
    gains: Vec<Vec<i64>>,
}

impl Fits {
    fn new(slots: &[TacticSlot], players: &[&PlayerSummary]) -> Self {
        let places = prepare(slots);
        let fits: Vec<Vec<PlaceFit>> =
            places.iter().map(|place| players.iter().map(|player| place.fit(player)).collect()).collect();
        let gains = fits.iter().map(|row| row.iter().map(PlaceFit::gain).collect()).collect();
        Fits { places, fits, gains }
    }

    /// The best assignment, then the best again among those it left out: each the index of a player by place.
    fn two_elevens(&self, players: usize) -> [Vec<Option<usize>>; 2] {
        two_elevens(&self.gains, players)
    }
}

/// The best assignment of `players` players to the places whose `gains` these are, then the best again among those
/// it left out.
pub(crate) fn two_elevens(gains: &[Vec<i64>], players: usize) -> [Vec<Option<usize>>; 2] {
    let first = assign(gains, players);
    let picked: HashSet<usize> = first.iter().flatten().copied().collect();
    let rest: Vec<usize> = (0..players).filter(|i| !picked.contains(i)).collect();
    let rest_gains: Vec<Vec<i64>> = gains.iter().map(|row| rest.iter().map(|&i| row[i]).collect()).collect();
    let second = assign(&rest_gains, rest.len()).into_iter().map(|column| column.map(|column| rest[column])).collect();
    [first, second]
}

/// The assignment of `players` to the places of `slots` with the highest total fit, one player a place and one place
/// a player, a place left empty where nobody can play it; then the second choices, the best assignment again among the
/// players the first left out.
pub fn best_eleven(slots: &[TacticSlot], players: &[&PlayerSummary]) -> BestEleven {
    let fits = Fits::new(slots, players);
    let elevens = fits.two_elevens(players.len());
    eleven_of(slots, players, &fits, &elevens)
}

fn eleven_of(
    slots: &[TacticSlot],
    players: &[&PlayerSummary],
    fits: &Fits,
    [first, second]: &[Vec<Option<usize>>; 2],
) -> BestEleven {
    let pick = |place: usize, player: Option<usize>| player.map(|i| ElevenPick::new(players[i], fits.fits[place][i]));
    let places: Vec<ElevenPlace> = slots
        .iter()
        .enumerate()
        .map(|(k, slot)| ElevenPlace { place: slot.clone(), first: pick(k, first[k]), second: pick(k, second[k]) })
        .collect();
    BestEleven {
        average: Averages::of(places.iter().map(|p| (&p.place, p.first.as_ref()))),
        second_average: Averages::of(places.iter().map(|p| (&p.place, p.second.as_ref()))),
        places,
    }
}

/// An attribute worth raising for a place: its key, the player's value of it (1–20), and how much one more point of
/// it would raise his fit there, to one decimal.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Raise {
    pub key: &'static str,
    pub value: u8,
    pub gain: f32,
}

/// A player of the squad who can play a place, in the order of their fit there.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ranked {
    #[serde(flatten)]
    pub pick: ElevenPick,
    /// How well he plays the place's position, 1–20 (see `position_factor` for what a low one takes off his fit).
    pub rating: u8,
    /// The place he has in the best eleven, or in the second, if he has one.
    pub first_at: Option<usize>,
    pub second_at: Option<usize>,
    /// The attributes whose raising would bring him closest to all the place asks, most of all first.
    pub raises: Vec<Raise>,
}

/// A player in neither eleven: the places he can play, his best first, and his fit at that one. None where he can play
/// no place of the tactic.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spare {
    pub uid: u32,
    pub name: String,
    pub fit: f32,
    pub places: Vec<usize>,
}

/// All a squad has for a tactic: the two elevens, who can play each place, the rotation, and the formations that would
/// suit it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SquadPlan {
    #[serde(flatten)]
    pub eleven: BestEleven,
    /// The tactic's formation by its lines ("4-2-3-1"); none where a place's position is not known.
    pub formation: Option<String>,
    /// By place, the players of the squad who can play there, the best first (at most [`MOST_RANKED`]).
    pub ranked: Vec<Vec<Ranked>>,
    /// The players in neither eleven, the best fit first.
    pub rotation: Vec<Spare>,
    /// The formations, the one whose best eleven fits best first, each player in the roles that suit him best.
    pub formations: Vec<FormationFit>,
}

/// The most players listed for a place.
pub const MOST_RANKED: usize = 10;

/// The most attributes named as worth raising.
const MOST_RAISES: usize = 5;

/// What the squad `players` has for the tactic whose places are `slots` (see [`SquadPlan`]).
pub fn squad_plan(slots: &[TacticSlot], players: &[&PlayerSummary]) -> SquadPlan {
    let fits = Fits::new(slots, players);
    let elevens = fits.two_elevens(players.len());
    let keys: Vec<&'static str> = attribute_keys(ATTRIBUTE_GROUPS).collect();
    let place_in = |eleven: &[Option<usize>], player: usize| eleven.iter().position(|&pick| pick == Some(player));
    // The players who can play each place, the best first.
    let order = |gains: &[i64]| {
        let mut able: Vec<usize> = (0..gains.len()).filter(|&i| gains[i] > 0).collect();
        able.sort_by_key(|&i| std::cmp::Reverse(gains[i]));
        able
    };
    let ranked = fits
        .places
        .iter()
        .enumerate()
        .map(|(k, place)| {
            order(&fits.gains[k])
                .into_iter()
                .take(MOST_RANKED)
                .map(|i| Ranked {
                    pick: ElevenPick::new(players[i], fits.fits[k][i]),
                    rating: place.rating(place.at, &players[i].position_ratings),
                    first_at: place_in(&elevens[0], i),
                    second_at: place_in(&elevens[1], i),
                    raises: raises_of(place, players[i], &keys),
                })
                .collect()
        })
        .collect();
    let mut rotation: Vec<(i64, Spare)> = (0..players.len())
        .filter(|&i| elevens.iter().all(|eleven| place_in(eleven, i).is_none()))
        .map(|i| {
            let mut places: Vec<usize> = (0..slots.len()).filter(|&k| fits.gains[k][i] > 0).collect();
            places.sort_by_key(|&k| std::cmp::Reverse(fits.gains[k][i]));
            let best = places.first().copied();
            let spare = Spare {
                uid: players[i].uid,
                name: players[i].name.clone(),
                fit: best.map_or(0.0, |k| fits.fits[k][i].fit),
                places,
            };
            (best.map_or(0, |k| fits.gains[k][i]), spare)
        })
        .collect();
    rotation.sort_by_key(|(gain, _)| std::cmp::Reverse(*gain));
    let positions: Option<Vec<&'static str>> = slots.iter().map(|slot| slot.position).collect();
    SquadPlan {
        eleven: eleven_of(slots, players, &fits, &elevens),
        formation: positions.as_deref().and_then(formation_name),
        ranked,
        rotation: rotation.into_iter().map(|(_, spare)| spare).collect(),
        formations: formations_for(positions.as_deref(), players),
    }
}

/// The attributes whose raising would bring the player closest to all the place asks: those that weigh most and lack
/// most, up to what a full fit has of them.
fn raises_of(place: &Place, player: &PlayerSummary, keys: &[&'static str]) -> Vec<Raise> {
    let mut raises: Vec<(f32, Raise)> = place
        .raises(player)
        .into_iter()
        .filter_map(|(i, gain)| {
            let value = *player.attributes.get(i)?;
            let lacks = f32::from(FULL.saturating_sub(value));
            (value > 0 && lacks * gain > 0.0)
                .then(|| (lacks * gain, Raise { key: keys[i], value, gain: one_decimal(gain) }))
        })
        .collect();
    raises.sort_by(|a, b| b.0.total_cmp(&a.0));
    raises.into_iter().take(MOST_RAISES).map(|(_, raise)| raise).collect()
}

/// The places of a tactic and the fits of a squad there, against which what a signing adds is weighed.
pub(crate) struct Board {
    places: Vec<Place>,
    /// By place, then by player of the squad (see [`PlaceFit::gain`]).
    pub(crate) gains: Vec<Vec<i64>>,
    /// The best eleven, by place the index of its player in the squad, and its total.
    pub(crate) eleven: Vec<Option<usize>>,
    total: i64,
}

impl Board {
    pub(crate) fn new(slots: &[TacticSlot], squad: &[&PlayerSummary]) -> Self {
        let Fits { places, gains, .. } = Fits::new(slots, squad);
        let eleven = assign(&gains, squad.len());
        let total = total_of(&gains, &eleven);
        Board { places, gains, eleven, total }
    }

    /// The player's fit for the place with this index.
    pub(crate) fn fit(&self, place: usize, player: &PlayerSummary) -> PlaceFit {
        self.places[place].fit(player)
    }

    /// The place `candidate` adds most to the eleven at, or else the one he fits best; none where he can play none.
    pub(crate) fn best_place(&self, candidate: &PlayerSummary) -> Option<usize> {
        self.gain(candidate).1.or_else(|| {
            let gains = self.places.iter().map(|place| place.fit(candidate).gain());
            gains
                .enumerate()
                .filter(|&(_, gain)| gain > 0)
                .max_by_key(|&(k, gain)| (gain, usize::MAX - k))
                .map(|(k, _)| k)
        })
    }

    /// How many points the best eleven's total fit rises with `candidate` in the squad, to one decimal, and the index
    /// of the place he takes; 0 and none when he would not make it better.
    pub(crate) fn gain(&self, candidate: &PlayerSummary) -> (f32, Option<usize>) {
        let squad = self.gains.first().map_or(0, Vec::len);
        let gains: Vec<Vec<i64>> = self
            .gains
            .iter()
            .zip(&self.places)
            .map(|(row, place)| row.iter().copied().chain([place.fit(candidate).gain()]).collect())
            .collect();
        let assigned = assign(&gains, squad + 1);
        let rise = fit_of(total_of(&gains, &assigned)) - fit_of(self.total);
        let slot = assigned.iter().position(|&column| column == Some(squad));
        match slot {
            Some(slot) if rise > 0 => (rise as f32 / 10.0, Some(slot)),
            _ => (0.0, None),
        }
    }

    /// How many points the best eleven's total fit changes with `candidate` at `place` and the squad's `others` at the
    /// rest (by place, the index of the player), to one decimal.
    pub(crate) fn gain_at(&self, place: usize, others: &[Option<usize>], candidate: &PlayerSummary) -> f32 {
        let total = self.fit(place, candidate).gain() + total_of(&self.gains, others);
        (fit_of(total) - fit_of(self.total)) as f32 / 10.0
    }
}

/// How many points the total fit of the best eleven of `squad` for the places of `slots` rises with `candidate` added
/// to the squad, to one decimal, and the index of the place he would take; 0 and none when he would not make it better.
pub fn eleven_gain(slots: &[TacticSlot], squad: &[&PlayerSummary], candidate: &PlayerSummary) -> (f32, Option<usize>) {
    Board::new(slots, squad).gain(candidate)
}

/// A player of the team left out of its squad for the best eleven, as he cannot play now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unavailable {
    pub uid: u32,
    pub name: String,
    pub injured: bool,
    pub banned: bool,
}

/// A team's squad for the best eleven, and who was left out of it.
#[derive(Debug, Clone)]
pub struct ElevenSquad<'a> {
    pub squad: Vec<&'a PlayerSummary>,
    pub left_out: Vec<Unavailable>,
}

impl Session {
    /// The eleven places of the tactic the human manager plays with the team `team` of `club` (see
    /// [`Session::played_tactic`]).
    pub fn team_slots(&self, club: &ClubSummary, team: usize) -> Result<Option<Vec<TacticSlot>>, MoveError> {
        Ok(self.played_tactic(club, team)?.map(|tactic| tactic.slots))
    }

    /// The tactic the human manager plays with the team `team` of `club` (0 is the first team), read through the
    /// game's tactics manager: no pass over memory. `None` where the build's layout places no tactics, no human
    /// manager picks the team's tactics, or the block does not read as a tactic.
    pub fn played_tactic(&self, club: &ClubSummary, team: usize) -> Result<Option<ClubTactic>, MoveError> {
        if self.layout.tactic.is_none() {
            return Ok(None);
        }
        let Some(&object) = self.team_objects(club)?.get(team) else {
            return Ok(None);
        };
        let Some(block) = self.tactic_in_use(object)? else {
            return Ok(None);
        };
        Ok(self.read_tactic(block, &[], &HashMap::new()).map(|(_, tactic)| tactic))
    }

    /// The squad of the team `team` of `club` for its best eleven: its players who play for it (not those away on
    /// loan or in another of the club's teams). The injured and the banned are left out unless `with_unavailable`, and
    /// listed apart.
    pub fn eleven_squad<'a>(
        &self,
        club: &ClubSummary,
        team: usize,
        players: &'a PlayerIndex,
        with_unavailable: bool,
    ) -> Result<ElevenSquad<'a>, MoveError> {
        let teams = self.club_teams(club, players)?;
        let members = teams.iter().find(|found| found.index == team).map_or(&[][..], |found| &found.players[..]);
        let mut squad = Vec::new();
        let mut left_out = Vec::new();
        for player in members.iter().filter(|member| member.plays_here).filter_map(|member| players.get(member.uid)) {
            let (injured, banned) = self.medical_flags(player);
            if (injured || banned) && !with_unavailable {
                left_out.push(Unavailable { uid: player.uid, name: player.name.clone(), injured, banned });
            } else {
                squad.push(player);
            }
        }
        Ok(ElevenSquad { squad, left_out })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scouting::Line;

    /// Numbers that look random and come out the same every run.
    struct Steady(u64);

    impl Steady {
        fn next(&mut self, below: u64) -> u64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) % below
        }
    }

    /// The highest total of any assignment, by trying every one: each row takes a column not taken, or none.
    fn best_by_trying(gains: &[Vec<i64>], columns: usize) -> i64 {
        fn go(gains: &[Vec<i64>], row: usize, taken: &mut Vec<bool>) -> i64 {
            if row == gains.len() {
                return 0;
            }
            let mut best = go(gains, row + 1, taken);
            for column in 0..taken.len() {
                if !taken[column] {
                    taken[column] = true;
                    best = best.max(gains[row][column] + go(gains, row + 1, taken));
                    taken[column] = false;
                }
            }
            best
        }
        go(gains, 0, &mut vec![false; columns])
    }

    #[test]
    fn the_assignment_is_the_best_of_all() {
        let mut steady = Steady(265);
        for round in 0..300 {
            let rows = 1 + steady.next(5) as usize;
            let columns = steady.next(7) as usize;
            // Some fits of 0: a player who cannot play a place.
            let gains: Vec<Vec<i64>> = (0..rows)
                .map(|_| (0..columns).map(|_| if steady.next(4) == 0 { 0 } else { steady.next(200) as i64 }).collect())
                .collect();
            let assigned = assign(&gains, columns);
            let used: Vec<usize> = assigned.iter().flatten().copied().collect();
            let unique: HashSet<usize> = used.iter().copied().collect();
            assert_eq!(used.len(), unique.len(), "round {round}: a column taken twice");
            assert!(assigned.iter().enumerate().all(|(row, c)| c.is_none_or(|c| gains[row][c] > 0)), "round {round}");
            assert_eq!(total_of(&gains, &assigned), best_by_trying(&gains, columns), "round {round}: {gains:?}");
        }
    }

    #[test]
    fn nobody_and_no_places() {
        assert_eq!(assign(&[vec![], vec![]], 0), vec![None, None]);
        assert!(assign(&[], 3).is_empty());
        // A place nobody can play is left empty, though a player is free.
        assert_eq!(assign(&[vec![0, 0], vec![5, 0]], 2), vec![None, Some(0)]);
    }

    fn keys() -> Vec<&'static str> {
        attribute_keys(ATTRIBUTE_GROUPS).collect()
    }

    /// A made-up player rated `rating` at the positions `at` and 1 elsewhere, with every attribute at `level`.
    fn player(uid: u32, at: &[&str], rating: u8, level: u8) -> PlayerSummary {
        let mut ratings = [1u8; 15];
        for &key in at {
            ratings[position_index(Some(key)).expect(key)] = rating;
        }
        PlayerSummary {
            position_ratings: ratings,
            attributes: vec![level; keys().len()],
            current_ability: u16::from(level) * 10,
            ..PlayerSummary::test(uid, &format!("Player {uid}"))
        }
    }

    fn slot(index: usize, ip: Option<&'static str>, oop: Option<&'static str>, position: &'static str) -> TacticSlot {
        let line = ip.and_then(|key| role(Phase::InPossession, key)).map(|role| role.line);
        TacticSlot {
            index,
            in_possession: ip,
            out_of_possession: oop,
            in_possession_mask: String::new(),
            out_of_possession_mask: String::new(),
            line,
            side: None,
            position: Some(position),
            position_without: None,
            player: None,
        }
    }

    /// A place's fit as the app gets it: together, with the ball and without it.
    fn shown(slot: &TacticSlot, player: &PlayerSummary) -> (f32, Option<f32>, Option<f32>) {
        let fit = place_fit(slot, player);
        (fit.fit, fit.fit_in, fit.fit_out)
    }

    #[test]
    fn a_places_fit_is_made_of_its_two_phases() {
        // Every attribute 15: any role rates 15, 83.3 of 100. Rated 14 at dl (0.88): 73.3 in both phases.
        let left_back = player(1, &["dl"], 14, 15);
        let fb = slot(0, Some("fb"), Some("fb"), "dl");
        assert_eq!(shown(&fb, &left_back), (73.3, Some(73.3), Some(73.3)));
        // Without the ball at a position he plays better: dl 14 with it, wbl 18 (1.0) without: 6 parts to 4.
        let mut wing_back = player(2, &["dl"], 14, 15);
        wing_back.position_ratings[position_index(Some("wbl")).unwrap()] = 18;
        let moving = TacticSlot { position_without: Some("wbl"), ..fb.clone() };
        assert_eq!(shown(&moving, &wing_back), (77.3, Some(73.3), Some(83.3)));
        // A role the editor does not know is left out.
        let half = slot(0, Some("fb"), None, "dl");
        assert_eq!(shown(&half, &left_back), (73.3, Some(73.3), None));
        // Neither known: his ability on the 1–20 scale (150 → 15) in their stead.
        let bare = slot(0, None, None, "dl");
        assert_eq!(shown(&bare, &left_back), (73.3, None, None));
        // He cannot play a position he is rated 9 at.
        let centre = place_fit(&slot(0, Some("cb"), Some("cb"), "dc"), &left_back);
        assert_eq!((centre.fit, centre.gain()), (0.0, 0));
    }

    #[test]
    fn a_places_fit_is_the_advices() {
        use crate::scouting::{Measure, ScoutRequest};
        let mut steady = Steady(98);
        for _ in 0..200 {
            let rating = 10 + steady.next(11) as u8;
            let mut one = player(1, &["dl"], rating, 1);
            one.attributes = (0..keys().len()).map(|_| 6 + steady.next(11) as u8).collect();
            let request = ScoutRequest {
                position: "dl".to_owned(),
                in_possession: Some("fb".to_owned()),
                out_of_possession: Some("fb".to_owned()),
                ..ScoutRequest::default()
            };
            let advised = Measure::new(&request).unwrap().of(&one).unwrap().fit;
            let fit = place_fit(&slot(0, Some("fb"), Some("fb"), "dl"), &one).fit;
            assert!((fit - f32::from(advised)).abs() <= 0.56, "{fit} and {advised}");
        }
    }

    #[test]
    fn a_position_not_known_is_read_from_the_line() {
        let striker = player(1, &["st"], 20, 12);
        let place = TacticSlot { position: None, line: Some(Line::Striker), ..slot(0, Some("p"), Some("cfd"), "st") };
        assert_eq!(place_fit(&place, &striker).fit, 58.3);
    }

    #[test]
    fn the_best_eleven_and_the_second_choices() {
        let slots = [slot(0, Some("gk"), Some("gk"), "gk"), slot(1, Some("cb"), Some("cb"), "dc")];
        let keeper = player(1, &["gk"], 20, 14);
        let reserve = player(2, &["gk"], 20, 10);
        let defender = player(3, &["dc"], 20, 16);
        // He plays both, but the defender is better in the centre and the keeper in goal.
        let both = player(4, &["gk", "dc"], 20, 15);
        let squad = [&keeper, &reserve, &defender, &both];
        let eleven = best_eleven(&slots, &squad);
        let first: Vec<Option<u32>> = eleven.places.iter().map(|p| p.first.as_ref().map(|pick| pick.uid)).collect();
        let second: Vec<Option<u32>> = eleven.places.iter().map(|p| p.second.as_ref().map(|pick| pick.uid)).collect();
        // 15 + 16 beats 14 + 15: the one who plays both goes in goal.
        assert_eq!(first, vec![Some(4), Some(3)]);
        assert_eq!(second, vec![Some(1), None]);
        assert_eq!(eleven.average, Averages { fit: 87.5, fit_in: Some(87.5), fit_out: Some(87.5) });
        // Nobody is left for the centre: that place counts nothing.
        assert_eq!(eleven.second_average, Averages { fit: 37.5, fit_in: Some(37.5), fit_out: Some(37.5) });
    }

    #[test]
    fn a_squad_below_the_scale_still_has_an_eleven() {
        let slots = [slot(0, Some("gk"), Some("gk"), "gk"), slot(1, Some("cb"), Some("cb"), "dc")];
        // Attributes of 3 and 4 are no fit at all (0), but they can play there, and the better one does.
        let (worse, better) = (player(1, &["dc"], 20, 3), player(2, &["dc"], 20, 4));
        let eleven = best_eleven(&slots, &[&worse, &better]);
        let centre = &eleven.places[1];
        assert_eq!(centre.first.as_ref().map(|pick| (pick.uid, pick.fit)), Some((2, 0.0)));
        assert_eq!(centre.second.as_ref().map(|pick| pick.uid), Some(1));
        assert!(eleven.places[0].first.is_none());
    }

    #[test]
    fn a_squads_plan_ranks_each_place_and_names_the_rest() {
        let slots = [slot(0, Some("gk"), Some("gk"), "gk"), slot(1, Some("cb"), Some("cb"), "dc")];
        let keeper = player(1, &["gk"], 20, 14);
        let defenders = [player(2, &["dc"], 20, 12), player(3, &["dc"], 20, 16), player(4, &["dc"], 14, 14)];
        let striker = player(5, &["st"], 20, 18);
        let plan = squad_plan(&slots, &[&keeper, &defenders[0], &defenders[1], &defenders[2], &striker]);
        let centre: Vec<(u32, Option<usize>, Option<usize>, u8)> =
            plan.ranked[1].iter().map(|r| (r.pick.uid, r.first_at, r.second_at, r.rating)).collect();
        // 16 fits best, then 14 held back by his position (75 × 0.88 = 66), then 12 (58.3).
        assert_eq!(centre, vec![(3, Some(1), None, 20), (4, None, Some(1), 14), (2, None, None, 20)]);
        assert_eq!(plan.ranked[0].len(), 1);
        // The rotation: the third centre-back, then the striker, who has no place in this tactic.
        let rest: Vec<(u32, f32, Vec<usize>)> =
            plan.rotation.iter().map(|s| (s.uid, s.fit, s.places.clone())).collect();
        assert_eq!(rest, vec![(2, 58.3, vec![1]), (5, 0.0, vec![])]);
    }

    #[test]
    fn the_attributes_worth_raising_lack_and_weigh_most() {
        // A centre-back's key attributes weigh three times the others; one key attribute is far behind.
        let mut defender = player(1, &["dc"], 20, 15);
        let at = |key: &str| keys().iter().position(|&k| k == key).unwrap();
        let cb = role(Phase::InPossession, "cb").unwrap();
        let low = cb.key_attributes[0];
        defender.attributes[at(low)] = 6;
        let place = slot(0, Some("cb"), Some("cb"), "dc");
        let plan = squad_plan(std::slice::from_ref(&place), &[&defender]);
        let raises = &plan.ranked[0][0].raises;
        assert_eq!((raises[0].key, raises[0].value), (low, 6));
        assert_eq!(raises.len(), 5);
        // One more point of it raises his fit by what it says.
        let before = place_fit(&place, &defender).fit;
        defender.attributes[at(low)] = 7;
        let rise = place_fit(&place, &defender).fit - before;
        assert!((rise - raises[0].gain).abs() <= 0.16, "{rise} and {}", raises[0].gain);
        // What he has in full is not named.
        defender.attributes = vec![17; keys().len()];
        assert!(squad_plan(std::slice::from_ref(&place), &[&defender]).ranked[0][0].raises.is_empty());
    }

    #[test]
    fn what_a_signing_adds() {
        let slots = [slot(0, Some("gk"), Some("gk"), "gk"), slot(1, Some("cb"), Some("cb"), "dc")];
        let keeper = player(1, &["gk"], 20, 14);
        let defender = player(2, &["dc"], 20, 12);
        let squad = [&keeper, &defender];
        // A better centre-back takes the second place: 91.7 instead of 58.3.
        assert_eq!(eleven_gain(&slots, &squad, &player(3, &["dc"], 20, 16)), (33.4, Some(1)));
        // A worse one would not make it.
        assert_eq!(eleven_gain(&slots, &squad, &player(4, &["dc"], 20, 10)), (0.0, None));
        // Into an empty place: all of his fit.
        assert_eq!(eleven_gain(&slots, &[&keeper], &player(5, &["dc"], 20, 11)), (50.0, Some(1)));
        // A striker fits no place of these.
        assert_eq!(eleven_gain(&slots, &squad, &player(6, &["st"], 20, 20)), (0.0, None));
        // At the place he is signed for: as much, less than nothing for a worse one, and all but his fit where the
        // squad has nobody else for the other place.
        let board = Board::new(&slots, &squad);
        assert_eq!(board.gain_at(1, &[Some(0), None], &player(3, &["dc"], 20, 16)), 33.4);
        assert!(board.gain_at(1, &[Some(0), None], &player(4, &["dc"], 20, 5)) < 0.0);
        assert_eq!(board.gain_at(1, &[None, None], &player(3, &["dc"], 20, 16)), 33.4 - board.fit(0, &keeper).fit);
    }
}
