//! What a player may become: how his current ability is likely to move over the next years, how likely he is to come
//! near his potential, what his attributes may then be and what he may be worth.
//!
//! The game decides this week by week from things no list of numbers holds (minutes played, training, morale, chance),
//! so everything here is the editor's own estimate and never the game's answer. It is not a guess either: the numbers
//! were fitted to the development records of a career of six years, 97,000 players, and checked against what they had
//! become (see `docs/recon/fm27-development.md`). What was found there, and what the model is made of:
//!
//! - A player grows towards his potential, the faster the more room is left, though past some 60 points more of it
//!   hardly helps; the most of it at 15 to 18, and none from 28. His potential itself never moved.
//! - Under 18 those who are good already grow a little slower than others with as much room; from 20 it is they who
//!   still grow.
//! - Professionalism counts for most in how large the share is; determination, ambition and natural fitness for about
//!   half as much each. Injury proneness did not count, so it is told apart as a risk of its own.
//! - The better the training facilities of his club, the more he grows, by about 3% a point.
//! - One who grew faster than expected in the last year does so in the next one too, by about half as much; the year
//!   after, hardly. Where the development records tell of his last year, that is counted in.
//! - From 27 ability falls, slowly at first and fast from 31; keepers' two years later.

use std::collections::HashMap;

use serde::Serialize;

use crate::details::{ATTRIBUTE_GROUPS, PERSONALITY};
use crate::filter::attribute_keys;
use crate::players::{PlayerIndex, PlayerSummary};
use crate::scouting::{days_between, known_value, one_decimal};
use crate::session::Session;
use crate::timeline::Lately;

/// Growth in a year at each age from 15, in points of current ability, for one with [`ROOM`] to grow and an ability of
/// [`ABILITY`]; none from 29.
const GROWTH: [f32; 15] = [5.55, 5.9, 6.25, 6.1, 5.25, 4.3, 3.55, 3.15, 2.9, 2.35, 1.6, 0.85, 0.35, 0.1, 0.0];
const ROOM: f32 = 35.0;
const ABILITY: f32 = 110.0;

/// What age takes away in a year at each age from 26, for outfield players and for goalkeepers; as much every year
/// after the last.
const FALL: [f32; 10] = [0.0, 0.1, 0.3, 0.4, 1.0, 3.1, 5.3, 7.0, 7.4, 7.6];
const KEEPER_FALL: [f32; 10] = [0.0, 0.0, 0.0, 0.0, 0.0, 0.4, 2.0, 3.5, 4.1, 5.3];

/// How growth keeps step with room: the points of it that count at the very most, and the power they count with.
const FULL_ROOM: f32 = 58.0;
const STEP: f32 = 1.25;

/// How much more readily one grows for every ten points of ability over [`ABILITY`], as an exponent, at 17, 20, 23 and
/// 26; and the abilities there were enough players of to tell.
const EASE: [f32; 4] = [-0.063, 0.073, 0.145, 0.3];
const EASE_ABILITIES: (f32, f32) = (60.0, 190.0);

/// How much a point of each trait adds to a player's drive, the exponent his growth is multiplied by, and the value
/// of it that adds nothing.
const DRIVES: [(&str, f32, f32); 4] = [
    ("professionalism", 0.054, 12.0),
    ("determination", 0.027, 12.0),
    ("ambition", 0.029, 12.0),
    (FITNESS, 0.033, 13.0),
];
const FITNESS: &str = "natural_fitness";

/// Under 17 the drive tells less.
const YOUNG: f32 = 17.0;
const YOUNG_DRIVE: f32 = 0.7;

/// From 20, what the drive adds in a year whatever the room, coming in over two years; and from 31, as much of a
/// year's fall as it holds off.
const STEADY: f32 = 1.05;
const LASTING: f32 = 6.5;

/// How far a year strays from the expected, in points: by itself, before and from 21, and as a share of the growth.
const STRAY: (f32, f32) = (3.6, 3.0);
const STRAY_SHARE: f32 = 0.5;

/// The training facilities (1–20) that neither help nor hinder, and what a point of them is worth.
const TYPICAL_TRAINING: f32 = 13.0;
const TRAINING: f32 = 0.03;

/// How far the growth of players alike in all the above differs from one to the next, as a share of it, and how far
/// chance alone moves a year's growth, in points: how much of what a player gained lately over the expected is his own
/// pace, which goes on for another year. The least and the most it changes that year's growth by, as shares; and the age
/// up to which there were players enough to tell.
const OWN_PACE: f32 = 0.7;
const CHANCE: f32 = 6.5;
const OWN_PACES: (f32, f32) = (-0.7, 1.2);
const OWN_PACE_AGE: f32 = 25.0;

/// The traits of a typical prospect, against which one's own are weighed: the averages of those with a potential of
/// 140 or more.
const TYPICAL: Character =
    Character { professionalism: 13, determination: 14, ambition: 13, natural_fitness: 13, injury_proneness: 8 };

/// How many years ahead the outlook tells one by one, and the age up to which the chance of coming near the
/// potential is counted.
pub const YEARS_AHEAD: usize = 5;
const PEAK_AGE: f32 = 28.0;

/// How near his potential counts as having reached it. Few players ever get all of it.
pub const NEAR_POTENTIAL: i32 = 10;

/// The standard deviations below and above which a fifth of outcomes lie.
const FIFTH: f32 = 0.84;

/// What decides how a player develops, 1–20: two of them hidden in the game but for a scout's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Character {
    pub professionalism: u8,
    pub determination: u8,
    pub ambition: u8,
    pub natural_fitness: u8,
    /// Not a matter of growth: a risk of its own.
    pub injury_proneness: u8,
}

impl Character {
    fn value(&self, key: &str) -> u8 {
        match key {
            "professionalism" => self.professionalism,
            "determination" => self.determination,
            "ambition" => self.ambition,
            _ => self.natural_fitness,
        }
    }

    /// The exponent his growth is multiplied by.
    fn drive(&self) -> f32 {
        DRIVES.iter().map(|&(key, weight, nothing)| weight * (f32::from(self.value(key)) - nothing)).sum()
    }
}

/// A player as the model takes him.
#[derive(Debug, Clone, Copy)]
struct Start {
    /// In years, with the part of a year since his birthday.
    age: f32,
    ability: f32,
    potential: f32,
    drive: f32,
    /// What his growth is multiplied by for his club's training facilities, and in the coming year for his own pace.
    training: f32,
    own: f32,
    keeper: bool,
}

/// Where a player is expected to be, and how far he may stray from it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Expected {
    ability: f32,
    spread: f32,
}

/// A table by age from `first`, a value for each year, read between them.
fn at_age(table: &[f32], first: f32, age: f32) -> f32 {
    let last = table.len() - 1;
    let x = (age - first).clamp(0.0, last as f32);
    let i = x as usize;
    let next = table[(i + 1).min(last)];
    table[i] + (next - table[i]) * (x - i as f32)
}

/// The points of room to grow that count.
fn counted(room: f32) -> f32 {
    FULL_ROOM * (1.0 - (-room / FULL_ROOM).exp())
}

impl Start {
    /// What one with the ability `ability` gains in a year at `age`.
    fn growth(&self, age: f32, ability: f32) -> f32 {
        let room = (self.potential - ability).max(0.0);
        let drive = self.drive * if age < YOUNG { YOUNG_DRIVE } else { 1.0 };
        let over = (ability.clamp(EASE_ABILITIES.0, EASE_ABILITIES.1) - ABILITY) / 10.0;
        let ease = at_age(&EASE, 0.0, (age - 17.0) / 3.0) * over;
        let share = (counted(room) / counted(ROOM)).powf(STEP);
        (at_age(&GROWTH, 15.0, age) * share * (drive + ease).exp() * self.training).min(room)
    }

    /// What he gains in the coming year, his own pace counted in.
    fn coming(&self) -> f32 {
        (self.growth(self.age, self.ability) * self.own).min((self.potential - self.ability).max(0.0))
    }

    /// The next `years`, one by one.
    fn ahead(&self, years: usize) -> Vec<Expected> {
        let (mut ability, mut shared, mut own) = (self.ability, 0.0f32, 0.0f32);
        (0..years)
            .map(|year| {
                let age = self.age + year as f32;
                let growth = if year == 0 { self.coming() } else { self.growth(age, ability) };
                let room = (self.potential - ability).max(1.0);
                let steady = STEADY * self.drive * ((age - 20.0) / 2.0).clamp(0.0, 1.0);
                let lasting = (LASTING - STEADY) * self.drive * (age - 30.0).clamp(0.0, 1.0);
                let fall = at_age(if self.keeper { &KEEPER_FALL } else { &FALL }, 26.0, age);
                // What a player strayed by, the room he left makes up again in part.
                let kept = (1.0 - STEP * growth / room).max(0.0);
                let stray = if age < 21.0 { STRAY.0 } else { STRAY.1 };
                shared = shared * kept + STRAY_SHARE * growth;
                own = own * kept * kept + stray * stray;
                // A strong character slows a fall; it does not turn it round.
                let change = (steady + lasting - fall).min(if fall > steady.max(0.0) { 0.0 } else { f32::MAX });
                ability = (ability + growth + change).clamp(1.0, self.potential.max(self.ability));
                Expected { ability, spread: (shared * shared + own).sqrt() }
            })
            .collect()
    }

    /// How likely he is to come within [`NEAR_POTENTIAL`] points of his potential by his peak, 0–1.
    fn chance(&self) -> f32 {
        let near = self.potential - NEAR_POTENTIAL as f32;
        if self.ability >= near {
            return 1.0;
        }
        let years = (PEAK_AGE - self.age).ceil().max(YEARS_AHEAD as f32) as usize;
        self.ahead(years).iter().map(|year| above(year.ability - near, year.spread)).fold(0.0, f32::max)
    }
}

/// How likely something expected `by` above a mark is to end above it, straying by `spread`: the normal distribution
/// (Abramowitz and Stegun's 26.2.17).
fn above(by: f32, spread: f32) -> f32 {
    if spread <= 0.0 {
        return if by >= 0.0 { 1.0 } else { 0.0 };
    }
    let z = by / spread;
    let t = 1.0 / (1.0 + 0.231_641_9 * z.abs());
    let tail = 0.398_942_3
        * (-z * z / 2.0).exp()
        * t
        * (0.319_381_5 + t * (-0.356_563_8 + t * (1.781_478 + t * (-1.821_256 + t * 1.330_274))));
    if z > 0.0 { 1.0 - tail } else { tail }
}

/// A share as whole percent, never quite sure of either end.
fn percent(share: f32) -> u8 {
    (share * 100.0).round().clamp(1.0, 99.0) as u8
}

/// A year ahead: the current ability he is expected to have, and the one he has a fifth of a chance each of staying
/// below and of passing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YearAhead {
    pub years: usize,
    pub expected: u16,
    pub low: u16,
    pub high: u16,
}

/// What one of his traits does to his development.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraitEffect {
    /// `professionalism`, `determination`, `ambition` or `natural_fitness`.
    pub key: &'static str,
    /// 1–20.
    pub value: u8,
    /// The points of current ability he is expected to be above or below, in five years, one who had a typical
    /// prospect's value of it.
    pub points: f32,
}

/// What a player's growth of late says of the next year.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recent {
    /// What he gained by himself, and in how many months.
    pub gained: i32,
    pub months: u16,
    /// The points of current ability he is expected to be above or below, in five years, one who had grown as one like
    /// him was expected to.
    pub points: f32,
}

/// The editor's estimate of what a player becomes.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outlook {
    /// The next years, one by one.
    pub years: Vec<YearAhead>,
    /// How likely he is to come within ten points of his potential by the time he is 28, in percent; 100 where he is
    /// that near already.
    pub chance: u8,
    /// How fast he grows in the coming year against a typical prospect of his age, his ability and his room, in
    /// percent: 100 for as fast. None for one past growing.
    pub pace: Option<u16>,
    /// What he is expected to gain, or to lose, in the coming year.
    pub next_year: f32,
    /// What his character does, most of all first.
    pub effects: Vec<TraitEffect>,
    /// What his growth of late does; none where the development records do not tell of it, or he is past growing.
    pub recent: Option<Recent>,
}

/// What growth is multiplied by with training facilities of `training` (1–20).
fn help_of(training: f32) -> f32 {
    (TRAINING * (training - TYPICAL_TRAINING)).exp()
}

/// Whether `field`, a field of a player as the editor writes it, is one that decides how he grows.
pub fn decides_growth(field: &str) -> bool {
    matches!(field, "current_ability" | "potential_ability" | "date_of_birth")
        || field
            .strip_prefix("personality.")
            .or_else(|| field.strip_prefix("attribute."))
            .is_some_and(|key| DRIVES.iter().any(|&(drive, ..)| drive == key))
}

/// One player ready for the model.
#[derive(Debug, Clone, Copy)]
pub struct Prospect {
    start: Start,
    character: Character,
    kind: usize,
    lately: Option<Lately>,
}

impl Prospect {
    /// `age` in years with the part since his birthday; `training` the training facilities of the club he develops
    /// at, 1–20, a typical one's where not known.
    pub fn new(player: &PlayerSummary, age: f32, character: Character, training: Option<u8>) -> Self {
        let kind = kind_of(player);
        let training = training.map_or(TYPICAL_TRAINING, f32::from);
        let start = Start {
            age,
            ability: f32::from(player.current_ability),
            potential: f32::from(player.potential_ability.max(0)).max(f32::from(player.current_ability)),
            drive: character.drive(),
            training: help_of(training),
            own: 1.0,
            keeper: kind == KEEPER,
        };
        Prospect { start, character, kind, lately: None }
    }

    /// Counts in his own pace: what he gained `lately`, against what one like him was expected to with the training
    /// facilities `training`, those of the club he was at.
    pub fn after(mut self, lately: Option<Lately>, training: Option<u8>) -> Self {
        self.lately = lately.filter(|_| self.start.age < OWN_PACE_AGE);
        self.start.own = self.lately.map_or(1.0, |lately| {
            let then = Start {
                age: self.start.age - lately.years,
                ability: lately.ability as f32,
                training: help_of(training.map_or(TYPICAL_TRAINING, f32::from)),
                own: 1.0,
                ..self.start
            };
            let expected = (then.ahead(1)[0].ability - then.ability).max(0.2) * lately.years;
            let own = OWN_PACE * OWN_PACE * expected;
            let share = own * (lately.gained as f32 - expected) / (own * expected + CHANCE * CHANCE * lately.years);
            1.0 + share.clamp(OWN_PACES.0, OWN_PACES.1)
        });
        self
    }

    /// What he is expected to have in `years` years, without the rest of the outlook.
    pub fn expected(&self, years: usize) -> f32 {
        self.start.ahead(years).last().map_or(self.start.ability, |year| year.ability)
    }

    pub fn outlook(&self) -> Outlook {
        let start = &self.start;
        let whole = |ability: f32| ability.round().clamp(1.0, 200.0) as u16;
        let ahead = start.ahead(YEARS_AHEAD);
        let years = ahead
            .iter()
            .enumerate()
            .map(|(i, year)| YearAhead {
                years: i + 1,
                expected: whole(year.ability),
                low: whole(year.ability - FIFTH * year.spread),
                high: whole((year.ability + FIFTH * year.spread).min(start.potential)),
            })
            .collect();
        let typical = Start { drive: TYPICAL.drive(), training: 1.0, own: 1.0, ..*start };
        let (growth, usual) = (start.coming(), typical.coming());
        let last = ahead.last().map_or(start.ability, |year| year.ability);
        // The points he is expected to have in five years over the same player `otherwise`.
        let over = |otherwise: Start| {
            one_decimal(last - otherwise.ahead(YEARS_AHEAD).last().map_or(start.ability, |year| year.ability))
        };
        let mut effects: Vec<TraitEffect> = DRIVES
            .iter()
            .map(|&(key, weight, _)| {
                let value = self.character.value(key);
                let without = start.drive - weight * (f32::from(value) - f32::from(TYPICAL.value(key)));
                TraitEffect { key, value, points: over(Start { drive: without, ..*start }) }
            })
            .collect();
        effects.sort_by(|a, b| b.points.abs().total_cmp(&a.points.abs()));
        Outlook {
            years,
            chance: if start.ability >= start.potential - NEAR_POTENTIAL as f32 {
                100
            } else {
                percent(start.chance())
            },
            pace: (usual >= 0.5).then(|| (growth / usual * 100.0).round() as u16),
            next_year: one_decimal(ahead.first().map_or(0.0, |year| year.ability - start.ability)),
            effects,
            recent: self.lately.map(|lately| Recent {
                gained: lately.gained,
                months: (lately.years * 12.0).round() as u16,
                points: over(Start { own: 1.0, ..*start }),
            }),
        }
    }

    /// How likely he is to be the better of the two in `years` years, in percent.
    pub fn better_than(&self, other: &Prospect, years: usize) -> u8 {
        let last = |start: &Start| {
            start.ahead(years).last().copied().unwrap_or(Expected { ability: start.ability, spread: 0.0 })
        };
        let (his, theirs) = (last(&self.start), last(&other.start));
        percent(above(his.ability - theirs.ability, (his.spread.powi(2) + theirs.spread.powi(2)).sqrt()))
    }

    /// His abilities in `years` years, year by year: in the lowest fifth of outcomes, as expected, and with all of
    /// his potential reached by then.
    fn paths(&self, years: usize) -> [Vec<f32>; 3] {
        let ahead = self.start.ahead(years);
        let expected: Vec<f32> = ahead.iter().map(|year| year.ability).collect();
        let low = ahead.iter().map(|year| (year.ability - FIFTH * year.spread).max(1.0)).collect();
        let from = self.start.ability;
        let gained = expected.last().map_or(0.0, |last| last - from);
        let room = self.start.potential - from;
        let reached = expected
            .iter()
            .enumerate()
            .map(|(i, ability)| {
                // Along the expected way, stretched to end at his potential; evenly where that way goes nowhere.
                let share = if gained >= 1.0 { (ability - from) / gained } else { (i + 1) as f32 / years as f32 };
                from + room * share
            })
            .collect();
        [low, expected, reached]
    }
}

/// How a player's attributes move while his current ability moves by ten points: by kind of player (see [`kind_of`]),
/// under 20 and from 24 while it grows, and for keepers and the others while it falls.
struct Rates {
    key: &'static str,
    young: [f32; 6],
    older: [f32; 6],
    falling: [f32; 2],
}

const fn rates(key: &'static str, young: [f32; 6], older: [f32; 6], falling: [f32; 2]) -> Rates {
    Rates { key, young, older, falling }
}

/// The attributes that moved with ability in the same records; those not here stayed as they were. Growth is spread
/// over nearly all of them; what falls after 30 is the body.
#[rustfmt::skip]
const RATES: &[Rates] = &[
    rates("corners", [0.0, 0.05, 0.05, 0.15, 0.35, 0.3], [0.0, 0.0, 0.0, 0.1, 0.45, 0.35], [0.0, 0.05]),
    rates("crossing", [0.0, 0.3, 0.4, 0.4, 0.65, 0.55], [0.0, 0.3, 0.55, 0.45, 0.8, 0.7], [0.0, 0.0]),
    rates("dribbling", [0.0, 0.35, 0.4, 0.4, 0.55, 0.5], [0.0, 0.3, 0.35, 0.4, 0.45, 0.5], [0.0, 0.7]),
    rates("finishing", [0.0, 0.15, 0.25, 0.25, 0.3, 0.45], [0.0, 0.15, 0.25, 0.3, 0.45, 0.65], [0.0, 0.0]),
    rates("first_touch", [0.4, 0.15, 0.4, 0.4, 0.4, 0.35], [0.45, 0.3, 0.5, 0.55, 0.5, 0.5], [0.0, 0.0]),
    rates("free_kicks", [0.0, 0.05, 0.1, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0, 0.1, 0.0], [0.0, 0.2]),
    rates("heading", [0.0, 0.4, 0.3, 0.3, 0.3, 0.5], [0.0, 0.35, 0.25, 0.3, 0.3, 0.45], [0.0, 0.25]),
    rates("long_shots", [0.0, 0.15, 0.3, 0.35, 0.3, 0.35], [0.0, 0.2, 0.4, 0.45, 0.4, 0.55], [0.0, 0.25]),
    rates("long_throws", [0.0, 0.15, 0.25, 0.2, 0.15, 0.1], [0.0, 0.1, 0.2, 0.05, 0.15, 0.0], [0.0, 0.25]),
    rates("marking", [0.0, 0.45, 0.55, 0.6, 0.55, 0.45], [0.0, 0.6, 0.8, 0.85, 0.9, 0.8], [0.0, 0.0]),
    rates("passing", [0.6, 0.25, 0.4, 0.5, 0.35, 0.35], [0.6, 0.25, 0.5, 0.55, 0.45, 0.4], [0.0, 0.0]),
    rates("penalty_taking", [0.0, 0.1, 0.15, 0.3, 0.3, 0.3], [0.0, 0.0, 0.15, 0.55, 0.55, 0.65], [0.0, 0.0]),
    rates("tackling", [0.0, 0.4, 0.35, 0.3, 0.1, 0.1], [0.0, 0.35, 0.4, 0.35, 0.05, 0.05], [0.0, 0.0]),
    rates("technique", [0.2, 0.0, 0.15, 0.25, 0.3, 0.3], [0.3, 0.25, 0.4, 0.5, 0.5, 0.55], [0.0, 0.0]),
    rates("anticipation", [0.75, 0.65, 0.7, 0.7, 0.7, 0.6], [0.85, 0.85, 1.0, 0.95, 0.9, 0.85], [0.0, 0.0]),
    rates("bravery", [0.25, 0.15, 0.1, 0.1, 0.15, 0.25], [0.15, 0.15, 0.1, 0.1, 0.15, 0.25], [0.0, 0.0]),
    rates("composure", [0.7, 0.3, 0.3, 0.6, 0.65, 0.85], [0.8, 0.45, 0.45, 0.8, 0.9, 0.95], [0.05, 0.0]),
    rates("concentration", [0.9, 1.0, 0.95, 0.8, 0.5, 0.4], [1.0, 1.05, 1.1, 0.9, 0.5, 0.45], [0.0, 0.0]),
    rates("decisions", [0.5, 0.45, 0.55, 0.5, 0.7, 0.65], [0.75, 0.75, 0.95, 0.8, 0.95, 0.85], [0.0, 0.0]),
    rates("determination", [0.35, 0.3, 0.3, 0.35, 0.3, 0.3], [0.2, 0.2, 0.15, 0.2, 0.2, 0.2], [0.0, 0.0]),
    rates("flair", [0.0, 0.45, 0.45, 0.55, 0.35, 0.3], [0.0, 0.35, 0.4, 0.55, 0.4, 0.45], [0.0, 0.0]),
    rates("leadership", [0.55, 0.55, 0.5, 0.5, 0.5, 0.5], [0.75, 0.8, 0.85, 0.8, 0.8, 0.8], [0.0, 0.0]),
    rates("off_the_ball", [0.0, 0.35, 0.45, 0.6, 0.6, 0.65], [0.0, 0.4, 0.5, 0.8, 0.8, 0.8], [0.0, 0.05]),
    rates("positioning", [0.7, 0.5, 0.6, 0.6, 0.35, 0.35], [0.85, 0.75, 0.85, 0.75, 0.4, 0.5], [0.0, 0.0]),
    rates("teamwork", [0.0, 0.0, 0.05, 0.05, 0.1, 0.05], [0.1, 0.1, 0.2, 0.15, 0.2, 0.2], [0.2, 0.0]),
    rates("vision", [0.6, 0.45, 0.45, 0.6, 0.5, 0.5], [0.9, 0.55, 0.65, 0.9, 0.7, 0.7], [0.0, 0.0]),
    rates("work_rate", [0.0, 0.15, 0.1, 0.3, 0.25, 0.15], [0.0, 0.15, 0.15, 0.25, 0.3, 0.25], [0.25, 0.0]),
    rates("acceleration", [0.1, 0.75, 0.5, 0.65, 0.45, 0.5], [0.0, 0.55, 0.4, 0.35, 0.4, 0.4], [2.35, 1.55]),
    rates("agility", [0.45, 0.65, 0.65, 0.65, 0.7, 0.6], [0.3, 0.6, 0.65, 0.45, 0.7, 0.55], [2.25, 1.75]),
    rates("balance", [0.9, 0.75, 0.8, 0.75, 0.8, 0.8], [0.3, 0.5, 0.6, 0.4, 0.6, 0.6], [1.25, 0.9]),
    rates("jumping_reach", [0.5, 0.5, 0.35, 0.35, 0.3, 0.45], [0.1, 0.4, 0.15, 0.2, 0.1, 0.2], [0.45, 0.2]),
    rates("natural_fitness", [0.1, 0.35, 0.35, 0.35, 0.35, 0.35], [0.0, 0.25, 0.25, 0.2, 0.3, 0.3], [0.15, 0.0]),
    rates("pace", [0.05, 0.75, 0.55, 0.75, 0.55, 0.6], [0.0, 0.6, 0.45, 0.6, 0.5, 0.5], [2.7, 1.75]),
    rates("stamina", [1.05, 1.0, 0.85, 0.9, 0.9, 0.95], [0.2, 0.4, 0.45, 0.35, 0.5, 0.55], [2.5, 1.75]),
    rates("strength", [1.1, 1.05, 1.15, 1.15, 1.15, 1.1], [0.25, 0.6, 0.5, 0.5, 0.7, 0.65], [2.5, 1.55]),
    rates("aerial_reach", [0.85, 0.0, 0.0, 0.0, 0.0, 0.0], [0.7, 0.0, 0.0, 0.0, 0.0, 0.0], [0.25, 0.0]),
    rates("command_of_area", [0.65, 0.0, 0.0, 0.0, 0.0, 0.0], [0.85, 0.0, 0.0, 0.0, 0.0, 0.0], [0.0, 0.0]),
    rates("communication", [0.75, 0.0, 0.0, 0.0, 0.0, 0.0], [0.85, 0.0, 0.0, 0.0, 0.0, 0.0], [0.0, 0.0]),
    rates("handling", [0.2, 0.0, 0.0, 0.0, 0.0, 0.0], [0.3, 0.0, 0.0, 0.0, 0.0, 0.0], [0.1, 0.0]),
    rates("kicking", [0.45, 0.0, 0.0, 0.0, 0.0, 0.0], [0.5, 0.0, 0.0, 0.0, 0.0, 0.0], [0.0, 0.0]),
    rates("one_on_ones", [1.15, 0.0, 0.0, 0.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0, 0.0, 0.0], [0.0, 0.0]),
    rates("reflexes", [0.25, 0.0, 0.0, 0.0, 0.0, 0.0], [0.4, 0.0, 0.0, 0.0, 0.0, 0.0], [0.15, 0.0]),
    rates("throwing", [1.15, 0.0, 0.0, 0.0, 0.0, 0.0], [1.05, 0.0, 0.0, 0.0, 0.0, 0.0], [0.0, 0.0]),
];

/// The kinds of player whose attributes move alike: goalkeepers, centre-backs, full-backs, central midfielders,
/// attacking midfielders and wingers, and strikers; each the positions that make one (indexes into the ratings).
const KINDS: [&[usize]; 6] = [&[0], &[1, 3], &[2, 4, 13, 14], &[5, 7], &[6, 8, 9, 10, 11], &[12]];
const KEEPER: usize = 0;

/// Which of [`KINDS`] a player is, by the position he plays best.
fn kind_of(player: &PlayerSummary) -> usize {
    let best = |kind: &[usize]| kind.iter().map(|&i| player.position_ratings[i]).max().unwrap_or(0);
    (0..KINDS.len()).max_by_key(|&kind| (best(KINDS[kind]), KINDS.len() - kind)).unwrap_or(KEEPER)
}

/// The attributes `now` (1–20, in the order of `keys`) of one of `kind` once his ability has gone from `from` along
/// `path`, a value for each year from the age `age` on.
fn attributes_along(now: &[u8], keys: &[&str], kind: usize, age: f32, from: f32, path: &[f32]) -> Vec<u8> {
    // How far ability grows while he is young, while he is not, and falls, in tens of points.
    let (mut young, mut older, mut falls, mut before) = (0.0f32, 0.0f32, 0.0f32, from);
    for (year, &ability) in path.iter().enumerate() {
        let change = (ability - before) / 10.0;
        let past = ((age + year as f32 - 20.0) / 4.0).clamp(0.0, 1.0);
        if change < 0.0 && age + year as f32 >= 26.0 {
            falls += change;
        } else {
            young += change * (1.0 - past);
            older += change * past;
        }
        before = ability;
    }
    now.iter()
        .zip(keys)
        .map(|(&value, key)| {
            let Some(rates) = RATES.iter().find(|rates| rates.key == *key).filter(|_| value > 0) else {
                return value;
            };
            let falling = rates.falling[usize::from(kind != KEEPER)];
            let moved = rates.young[kind] * young + rates.older[kind] * older + falling * falls;
            (f32::from(value) + moved).round().clamp(1.0, 20.0) as u8
        })
        .collect()
}

/// The ages and the levels between which [`ValueModel`] reads a value. A level is a player's ability and the share of the
/// room to his potential that counts for his value at each age.
const AGES: [f32; 9] = [16.0, 18.0, 20.0, 22.0, 24.0, 27.0, 30.0, 33.0, 36.0];
const COUNTED: [f32; 9] = [0.45, 0.5, 0.6, 0.5, 0.2, 0.2, 0.2, 0.2, 0.2];
const LEVELS: [f32; 9] = [60.0, 80.0, 100.0, 115.0, 130.0, 145.0, 160.0, 175.0, 200.0];
/// The levels up to which age tells on a value as it does for most players, and from which as it does for the best:
/// those keep theirs longer, and a youngster among them is worth less than his age alone would make him.
const BEST: (f32, f32) = (100.0, 160.0);
/// The model's terms: one for each age, what is added there for the best, and one for each level but the first, which
/// the ages alone stand for.
const TERMS: usize = 2 * AGES.len() + LEVELS.len() - 1;

/// How much of the gap between a player's own value and the typical one is still there a year later: the records had
/// two thirds of it gone in three years.
const LASTING_GAP: f32 = 0.7;

/// How far from the model, as a logarithm, a value counts whole.
const NEAR: f64 = 0.35;

/// What players' values follow in this save: age, ability and room to grow, fitted to the players the game has
/// valued. One player's value strays from it, by half as much again or by a third less as a rule (his name, his
/// contract, his form), and a value to come keeps a part of that.
#[derive(Debug, Clone)]
pub struct ValueModel {
    terms: [f64; TERMS],
    /// The highest value any of them has.
    highest: f64,
}

/// A player whose value is known, for the fit: the terms that count for him, his value's logarithm, and his weight.
struct Valued {
    terms: [(usize, f64); 6],
    log: f64,
    weight: f64,
}

/// The two terms of `knots` around `x` with their shares.
fn between(knots: &[f32], x: f32) -> [(usize, f64); 2] {
    let last = knots.len() - 1;
    let x = x.clamp(knots[0], knots[last]);
    let i = knots.iter().rposition(|&knot| knot <= x).unwrap_or(0).min(last - 1);
    let share = f64::from((x - knots[i]) / (knots[i + 1] - knots[i]));
    [(i, 1.0 - share), (i + 1, share)]
}

/// A player's level: his ability, and as much of the room to his potential as counts for his value at his age.
fn level(ability: f32, potential: f32, age: f32) -> f32 {
    let counted: f64 = between(&AGES, age).iter().map(|&(i, share)| f64::from(COUNTED[i]) * share).sum();
    ability + counted as f32 * (potential - ability).max(0.0)
}

/// The terms that count for a player of this ability, potential and age, with their weights.
fn value_terms(ability: f32, potential: f32, age: f32) -> [(usize, f64); 6] {
    let level = level(ability, potential, age);
    let best = f64::from(((level - BEST.0) / (BEST.1 - BEST.0)).clamp(0.0, 1.0));
    let mut terms = [(0, 0.0); 6];
    for (k, &(i, share)) in between(&AGES, age).iter().enumerate() {
        terms[k] = (i, share);
        terms[2 + k] = (AGES.len() + i, share * best);
    }
    for (k, &(i, share)) in between(&LEVELS, level).iter().enumerate() {
        if i > 0 {
            terms[4 + k] = (2 * AGES.len() + i - 1, share);
        }
    }
    terms
}

/// What a model of these `terms` makes of a player for whom `counted` count.
fn told(terms: &[f64; TERMS], counted: &[(usize, f64); 6]) -> f64 {
    counted.iter().map(|&(i, share)| terms[i] * share).sum()
}

/// The terms that come nearest to the values of `players`, each counting as much as `weight` says.
fn fitted(players: &[Valued], weight: impl Fn(&Valued) -> f64) -> [f64; TERMS] {
    let mut normal = [[0.0f64; TERMS + 1]; TERMS];
    for player in players {
        let weight = weight(player);
        for &(i, a) in &player.terms {
            for &(j, b) in &player.terms {
                normal[i][j] += weight * a * b;
            }
            normal[i][TERMS] += weight * a * player.log;
        }
    }
    // Where a save has hardly anyone to tell by, the best are taken to age as most do, and a level to be worth what
    // the one below it is.
    let levels = 2 * AGES.len();
    for i in 0..TERMS {
        normal[i][i] += if (AGES.len()..levels).contains(&i) { 5.0 } else { 1e-3 };
        if i >= levels {
            normal[i][i] += 1.0;
            if i > levels {
                normal[i - 1][i - 1] += 1.0;
                normal[i][i - 1] -= 1.0;
                normal[i - 1][i] -= 1.0;
            }
        }
    }
    solve(normal)
}

impl ValueModel {
    /// Fitted to the values of the save's players (of its women, or its men); none where too few have one.
    pub fn of(players: &PlayerIndex, women: bool) -> Option<Self> {
        let mut highest = 0.0f64;
        let mut valued = Vec::new();
        for player in players.iter().filter(|player| player.woman.unwrap_or(false) == women) {
            let (Some(value), Some(age)) = (known_value(player.transfer_value), player.age) else {
                continue;
            };
            if value <= 0 || player.club_uid.is_none() || player.current_ability < 60 || age >= 37 {
                continue;
            }
            highest = highest.max(f64::from(value));
            let potential = f32::from(player.potential_ability.max(0));
            valued.push(Valued {
                // Ages are whole here: half a year on is the middle of those of one age.
                terms: value_terms(f32::from(player.current_ability), potential, f32::from(age) + 0.5),
                log: f64::from(value).ln(),
                // The good are few, and it is for them that the model is asked.
                weight: match player.potential_ability {
                    160.. => 12.0,
                    140.. => 5.0,
                    120.. => 2.0,
                    _ => 1.0,
                },
            });
        }
        if valued.len() < 500 {
            return None;
        }
        // Then twice more, each value counting the less the further it is from what the model made of it: the typical
        // one is the middle of what such players are worth, whatever a few far from it are.
        let mut terms = fitted(&valued, |player| player.weight);
        for _ in 0..2 {
            let off = |player: &Valued| (player.log - told(&terms, &player.terms)).abs();
            terms = fitted(&valued, |player| player.weight / off(player).max(NEAR));
        }
        Some(ValueModel { terms, highest })
    }

    /// The logarithm of what a player like that is worth.
    fn log(&self, ability: f32, potential: f32, age: f32) -> f64 {
        told(&self.terms, &value_terms(ability, potential, age))
    }

    /// What a player of this ability, potential and age is typically worth, pounds.
    pub fn typical(&self, ability: f32, potential: f32, age: f32) -> i64 {
        self.log(ability, potential, age).exp().min(self.highest) as i64
    }

    /// What `value` becomes when a player goes from `now` to `then` (his ability and his age), his potential what it
    /// is: the typical value then, and what is left by then of the gap between his own and the typical one now.
    fn moved(&self, value: Option<i32>, potential: f32, now: (f32, f32), then: (f32, f32)) -> i64 {
        let gap = value
            .filter(|&value| value > 0)
            .map_or(0.0, |value| f64::from(value).ln() - self.log(now.0, potential, now.1));
        let left = f64::from(LASTING_GAP.powf((then.1 - now.1).max(0.0)));
        (self.log(then.0, potential, then.1) + left * gap).exp().min(self.highest) as i64
    }
}

/// Solves the least squares whose normal equations are `rows`, each with its right side last, by elimination.
fn solve(mut rows: [[f64; TERMS + 1]; TERMS]) -> [f64; TERMS] {
    for i in 0..TERMS {
        let pivot = (i..TERMS).max_by(|&a, &b| rows[a][i].abs().total_cmp(&rows[b][i].abs())).unwrap_or(i);
        rows.swap(i, pivot);
        let head = rows[i];
        for (k, row) in rows.iter_mut().enumerate() {
            if k != i {
                let factor = row[i] / head[i];
                for (cell, &above) in row.iter_mut().zip(&head).skip(i) {
                    *cell -= factor * above;
                }
            }
        }
    }
    std::array::from_fn(|i| rows[i][TERMS] / rows[i][i])
}

/// A player as he may be then: his current ability, his value, and his attributes in the order of
/// [`FutureProfile::keys`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scenario {
    pub ability: u16,
    /// Pounds; none where the save's values are not known.
    pub value: Option<i64>,
    pub attributes: Vec<u8>,
}

/// A player some years on, in three ways it may go.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FutureYear {
    pub years: usize,
    pub age: u16,
    /// The best of the lowest fifth of outcomes.
    pub low: Scenario,
    pub expected: Scenario,
    /// With all of his potential reached.
    pub potential: Scenario,
}

/// What a player may be in three to five years: the Future part of his profile.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FutureProfile {
    pub uid: u32,
    pub outlook: Outlook,
    pub character: Character,
    /// The training facilities the estimate counts on, his club's; none where they are not known.
    pub training: Option<u8>,
    /// The attributes the game shows, by key, and him now.
    pub keys: Vec<&'static str>,
    pub now: Scenario,
    pub years: Vec<FutureYear>,
}

/// The years ahead a [`FutureProfile`] shows.
const FUTURE_YEARS: std::ops::RangeInclusive<usize> = 1..=YEARS_AHEAD;

/// The groups of attributes the game shows on a profile.
const SHOWN_GROUPS: [&str; 4] = ["technical", "mental", "physical", "goalkeeping"];

/// What `player` may be in a few years, `prospect` being him for the model with the training facilities `training`.
pub fn future_profile(
    player: &PlayerSummary,
    prospect: &Prospect,
    training: Option<u8>,
    values: Option<&ValueModel>,
) -> FutureProfile {
    let places: HashMap<&str, usize> = attribute_keys(ATTRIBUTE_GROUPS).enumerate().map(|(i, key)| (key, i)).collect();
    // A keeper's profile leaves out the technical attributes, everyone else's the goalkeeping ones.
    let hidden = if prospect.start.keeper { "technical" } else { "goalkeeping" };
    let keys: Vec<&'static str> = ATTRIBUTE_GROUPS
        .iter()
        .filter(|(group, _)| SHOWN_GROUPS.contains(group) && *group != hidden)
        .flat_map(|(_, keys)| keys.iter().copied())
        .collect();
    let now: Vec<u8> = keys.iter().map(|key| player.attributes.get(places[key]).copied().unwrap_or(0)).collect();
    let Start { age, ability: from, potential, .. } = prospect.start;
    let value = known_value(player.transfer_value);
    // In whole years as the lists tell it: on his birthday, the days passed come to a little less.
    let whole = player.age.unwrap_or(age as u16);
    let years = FUTURE_YEARS
        .map(|years| {
            let [low, expected, reached] = prospect.paths(years).map(|path| {
                let ability = path.last().copied().unwrap_or(from);
                Scenario {
                    ability: ability.round().clamp(1.0, 200.0) as u16,
                    value: values
                        .map(|model| model.moved(value, potential, (from, age), (ability, age + years as f32))),
                    attributes: attributes_along(&now, &keys, prospect.kind, age, from, &path),
                }
            });
            FutureYear { years, age: whole + years as u16, low, expected, potential: reached }
        })
        .collect();
    FutureProfile {
        uid: player.uid,
        outlook: prospect.outlook(),
        character: prospect.character,
        training,
        now: Scenario { ability: player.current_ability, value: value.map(i64::from), attributes: now },
        keys,
        years,
    }
}

/// What a player may be worth in `years` years, as his ability is expected to be then.
pub fn value_ahead(prospect: &Prospect, player: &PlayerSummary, values: &ValueModel, years: usize) -> i64 {
    let Start { ability, potential, age, .. } = prospect.start;
    let then = (prospect.expected(years), age + years as f32);
    values.moved(known_value(player.transfer_value), potential, (ability, age), then)
}

impl Session {
    /// The traits that decide how `player` develops; none where his personality cannot be read.
    pub fn character(&self, player: &PlayerSummary) -> Option<Character> {
        let p = &self.layout.player;
        let at = player.address + p.at(p.personality, player.shift);
        let personality = self.process.read_bytes(at, PERSONALITY.len()).ok()?;
        let hidden = |key: &str| PERSONALITY.iter().position(|&known| known == key).map(|i| personality[i]);
        let attribute = |key: &str| {
            attribute_keys(ATTRIBUTE_GROUPS)
                .position(|known| known == key)
                .and_then(|i| player.attributes.get(i))
                .copied()
                .filter(|&value| value > 0)
        };
        // One of them unread counts for what a typical prospect has.
        let known = |value: Option<u8>, typical: u8| value.filter(|value| (1..=20).contains(value)).unwrap_or(typical);
        Some(Character {
            professionalism: known(hidden("professionalism"), TYPICAL.professionalism),
            determination: known(attribute("determination"), TYPICAL.determination),
            ambition: known(hidden("ambition"), TYPICAL.ambition),
            natural_fitness: known(attribute(FITNESS), TYPICAL.natural_fitness),
            injury_proneness: known(attribute("injury_proneness"), TYPICAL.injury_proneness),
        })
    }

    /// The player's age on the game's date in years, with the part of a year since his birthday; in the middle of the
    /// year where only the year is known.
    pub fn exact_age(&self, player: &PlayerSummary) -> Option<f32> {
        match (player.date_of_birth, self.game_date()) {
            (Some(born), Some(today)) => Some(days_between(born, today) as f32 / 365.25),
            _ => player.age.map(|age| f32::from(age) + 0.5),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn character(professionalism: u8, determination: u8, ambition: u8, natural_fitness: u8) -> Character {
        Character { professionalism, determination, ambition, natural_fitness, injury_proneness: 8 }
    }

    /// A central midfielder.
    fn player(ability: u16, potential: i16) -> PlayerSummary {
        let mut player = PlayerSummary::test(1, "A");
        (player.current_ability, player.potential_ability) = (ability, potential);
        player.position_ratings[7] = 20;
        player.attributes = vec![10; attribute_keys(ATTRIBUTE_GROUPS).count()];
        player
    }

    fn prospect(age: f32, ability: u16, potential: i16, character: Character) -> Prospect {
        Prospect::new(&player(ability, potential), age, character, None)
    }

    #[test]
    fn the_model_says_what_six_years_of_records_said() {
        // Players with a potential of 130 to 150, and of 150 and more, and with room to grow, in groups by age and by
        // how strong their character is: the means of their age, ability, potential and traits, and what they had
        // gained five years later.
        for (age, ability, potential, traits, gained) in [
            (16.1, 64, 137, [10, 13, 9, 12], 38.7),
            (16.1, 64, 137, [13, 14, 12, 13], 45.9),
            (16.1, 66, 137, [14, 15, 15, 14], 50.8),
            (18.1, 86, 137, [11, 11, 11, 11], 18.3),
            (18.1, 90, 138, [13, 13, 12, 13], 22.8),
            (18.0, 93, 138, [15, 15, 13, 14], 25.8),
            (20.0, 97, 137, [11, 11, 11, 11], 11.6),
            (19.9, 102, 137, [13, 14, 12, 13], 13.0),
            (19.9, 108, 139, [15, 15, 13, 14], 14.1),
            (22.6, 111, 136, [11, 11, 11, 11], 2.6),
            (22.6, 114, 137, [13, 13, 12, 13], 4.3),
            (22.5, 117, 139, [15, 15, 14, 14], 7.6),
            (25.2, 115, 136, [10, 11, 11, 12], -1.7),
            (25.1, 118, 137, [13, 13, 12, 13], 1.3),
            (25.2, 119, 138, [15, 14, 14, 14], 3.4),
            (16.1, 83, 162, [15, 15, 14, 14], 53.6),
            (18.1, 112, 159, [14, 15, 14, 15], 30.6),
            (20.1, 128, 162, [15, 15, 14, 14], 20.3),
            (22.5, 130, 156, [10, 12, 11, 12], 6.7),
            (22.5, 133, 158, [12, 13, 13, 13], 9.6),
            (22.5, 136, 159, [15, 15, 14, 14], 13.5),
            (25.0, 139, 158, [15, 15, 15, 14], 6.9),
        ] {
            let [professionalism, determination, ambition, fitness] = traits;
            let one = prospect(age, ability, potential, character(professionalism, determination, ambition, fitness));
            let modelled = one.expected(5) - f32::from(ability);
            assert!((modelled - gained).abs() < 3.5, "{age} {traits:?}: {modelled} for {gained}");
        }
    }

    #[test]
    fn character_beats_a_little_more_potential() {
        // 185 with little professionalism against 172 with a lot of it, both 16 and as good now.
        let slack = prospect(16.0, 100, 185, character(6, 10, 12, 12));
        let driven = prospect(16.0, 100, 172, character(18, 16, 14, 14));
        let (his, theirs) = (slack.outlook(), driven.outlook());
        assert!(his.years[4].expected + 10 < theirs.years[4].expected, "{his:?} {theirs:?}");
        assert!(his.chance < 15 && theirs.chance > 60, "{} {}", his.chance, theirs.chance);
        assert!(driven.better_than(&slack, 5) > 80);
        assert!((99..=101).contains(&(driven.better_than(&slack, 5) + slack.better_than(&driven, 5))));
        // What is said to hold the first back is his professionalism.
        assert_eq!((his.effects[0].key, his.effects[0].value), ("professionalism", 6));
        assert!(his.effects[0].points < -5.0 && theirs.effects[0].points > 3.0);
        assert!(his.pace.unwrap() < 80 && theirs.pace.unwrap() > 120);
    }

    #[test]
    fn an_outlook_keeps_within_what_is_possible() {
        for (age, ability, potential) in
            [(15.0, 60, 199), (18.5, 120, 125), (24.0, 150, 150), (31.0, 160, 165), (36.0, 90, 140)]
        {
            for character in [character(1, 1, 1, 1), character(20, 20, 20, 20)] {
                let outlook = prospect(age, ability, potential, character).outlook();
                assert_eq!(outlook.years.len(), YEARS_AHEAD);
                for year in &outlook.years {
                    assert!(year.low <= year.expected && year.expected <= year.high, "{age} {year:?}");
                    assert!(year.high <= potential as u16, "{age} {year:?}");
                }
            }
        }
        // One at his potential has nothing left to reach; one of 33 falls, a keeper less.
        assert_eq!(prospect(22.0, 150, 155, TYPICAL).outlook().chance, 100);
        let old = prospect(33.0, 150, 155, TYPICAL);
        let mut keeper = old;
        keeper.start.keeper = true;
        assert!(old.expected(1) < 145.0 && keeper.expected(1) > old.expected(1));
        assert_eq!(old.outlook().pace, None);
    }

    #[test]
    fn better_training_facilities_help() {
        let at = |training| Prospect::new(&player(100, 170), 17.0, TYPICAL, training).expected(3);
        assert!(at(Some(20)) > at(None) + 3.0);
        assert!(at(Some(6)) < at(None) - 3.0);
        assert_eq!(at(Some(13)), at(None));
    }

    #[test]
    fn his_own_pace_goes_on_for_a_year() {
        let one = |ability, gained, years| {
            let lately = Lately { years, ability: i32::from(ability) - gained, gained };
            prospect(18.0, ability, 160, TYPICAL).after(Some(lately), None)
        };
        let usual = prospect(18.0, 110, 160, TYPICAL).outlook();
        assert_eq!(usual.recent, None);
        // One like him was expected to gain about twelve points to be where he is.
        let (fast, slow, as_expected) = (one(110, 24, 1.0), one(110, 0, 1.0), one(110, 12, 1.0));
        assert!((1.3..1.7).contains(&fast.start.own), "{}", fast.start.own);
        assert!((0.4..0.8).contains(&slow.start.own), "{}", slow.start.own);
        assert!((0.95..1.05).contains(&as_expected.start.own), "{}", as_expected.start.own);
        let (up, down) = (fast.outlook(), slow.outlook());
        assert!(up.next_year > usual.next_year + 2.0 && down.next_year < usual.next_year - 2.0);
        assert!(up.pace > usual.pace && usual.pace > down.pace && up.chance > down.chance);
        let recent = up.recent.unwrap();
        assert_eq!((recent.gained, recent.months), (24, 12));
        // The lead of a year is made up for in part as less room is left.
        assert!((0.5..5.0).contains(&recent.points) && down.recent.unwrap().points < -0.5, "{recent:?}");
        // From the same start and at the same rate, half a year says less than a whole one.
        assert!(one(108, 10, 0.5).start.own < one(118, 20, 1.0).start.own);
        // What better facilities helped with is not his own.
        let helped = Lately { years: 1.0, ability: 86, gained: 24 };
        assert!(prospect(18.0, 110, 160, TYPICAL).after(Some(helped), Some(20)).start.own < fast.start.own);
        // However fast it was, he does not pass his potential, and one of 25 and more is not told of any.
        assert!(one(158, 40, 1.0).expected(1) <= 160.0);
        let grown = Prospect::new(&player(110, 160), 25.5, TYPICAL, None).after(Some(helped), None);
        assert_eq!((grown.start.own, grown.outlook().recent), (1.0, None));
    }

    #[test]
    fn knows_the_fields_that_decide_growth() {
        for field in ["current_ability", "potential_ability", "personality.professionalism", "attribute.determination"]
        {
            assert!(decides_growth(field), "{field}");
        }
        for field in ["personality.loyalty", "attribute.passing", "value", "injury_proneness", "ambition"] {
            assert!(!decides_growth(field), "{field}");
        }
    }

    #[test]
    fn normal_chances() {
        for (by, share) in [(0.0, 0.5), (1.0, 0.8413), (-1.0, 0.1587), (1.96, 0.975), (-3.0, 0.0013)] {
            assert!((above(by, 1.0) - share).abs() < 0.0005, "{by}");
        }
        assert_eq!((above(1.0, 0.0), above(-1.0, 0.0)), (1.0, 0.0));
        assert_eq!((percent(0.0), percent(0.426), percent(1.0)), (1, 43, 99));
    }

    #[test]
    fn attributes_follow_ability() {
        // On his 17th birthday, when the days passed come to a little less than 17 years.
        let youngster = PlayerSummary { age: Some(17), ..player(100, 170) };
        let profile = future_profile(&youngster, &Prospect::new(&youngster, 16.999, TYPICAL, None), None, None);
        let at =
            |scenario: &Scenario, key: &str| scenario.attributes[profile.keys.iter().position(|&k| k == key).unwrap()];
        let five = profile.years.last().unwrap();
        assert_eq!(five.years, 5);
        assert_eq!(five.age, 22);
        // A young midfielder grows in body and in mind; what the game leaves alone stays.
        assert!(at(&five.expected, "strength") >= 14);
        assert!(at(&five.expected, "vision") > 10);
        assert_eq!(at(&five.expected, "aggression"), 10);
        assert!(five.low.ability < five.expected.ability && five.expected.ability < five.potential.ability);
        assert_eq!(five.potential.ability, 170);
        for ((low, expected), reached) in
            five.low.attributes.iter().zip(&five.expected.attributes).zip(&five.potential.attributes)
        {
            assert!(low <= expected && expected <= reached);
        }
        // Only what the game shows, without a keeper's attributes.
        assert!(!profile.keys.contains(&"reflexes") && !profile.keys.contains(&"injury_proneness"));

        // At 32 the body goes, and technique stays.
        let old = future_profile(&player(150, 155), &prospect(32.0, 150, 155, TYPICAL), None, None);
        let two = &old.years[1].expected;
        let at = |key: &str| two.attributes[old.keys.iter().position(|&k| k == key).unwrap()];
        assert!(at("pace") < 10 && at("stamina") < 10);
        assert_eq!((at("technique"), at("passing")), (10, 10));
    }

    /// Players of every age and of abilities up to `most`, whose value doubles with every 20 points of level and
    /// halves in 30 years.
    fn valued(most: u32) -> (PlayerIndex, impl Fn(f32, f32, f32) -> f64) {
        let worth = |ability: f32, potential: f32, age: f32| {
            1e5 * 2f64.powf(f64::from((level(ability, potential, age) - 60.0) / 20.0 - age / 30.0))
        };
        let mut players = Vec::new();
        for i in 0..3500u32 {
            let (ability, room, age) = (60 + (i % 35) * 4, (i / 35 % 5) * 15, 16 + i / 175);
            let mut player = player(ability as u16, (ability + room).min(most) as i16);
            player.uid = i + 1;
            (player.age, player.club_uid, player.woman) = (Some(age as u16), Some(7), Some(false));
            let potential = f32::from(player.potential_ability);
            player.transfer_value = Some(worth(ability as f32, potential, age as f32 + 0.5) as i32);
            if ability <= most {
                players.push(player);
            }
        }
        (PlayerIndex::new(players), worth)
    }

    #[test]
    fn values_are_fitted_to_the_saves_own() {
        let (players, worth) = valued(200);
        let model = ValueModel::of(&players, false).unwrap();
        for (ability, potential, age) in [(100.0, 130.0, 18.5), (140.0, 150.0, 21.5), (160.0, 160.0, 28.5)] {
            let ratio = model.typical(ability, potential, age) as f64 / worth(ability, potential, age);
            assert!((0.9..1.1).contains(&ratio), "{ability} {potential} {age}: {ratio}");
        }
        // One worth twice the typical now is worth less than twice of it in three years; today, what he is worth.
        let twice = (model.typical(120.0, 160.0, 18.5) * 2) as i32;
        let later = model.moved(Some(twice), 160.0, (120.0, 18.5), (140.0, 21.5)) as f64;
        let times = later / model.typical(140.0, 160.0, 21.5) as f64;
        assert!((times - 2f64.powf(0.7f64.powi(3))).abs() < 0.01, "{times}");
        let now = model.moved(Some(twice), 160.0, (120.0, 18.5), (120.0, 18.5)) as f64;
        assert!((now / f64::from(twice) - 1.0).abs() < 0.001);
        // Without a value of his own, he is worth what is typical.
        let typical = model.typical(140.0, 160.0, 21.5);
        assert_eq!(model.moved(None, 160.0, (120.0, 18.5), (140.0, 21.5)), typical);
        // No women in it, so nothing to fit to them.
        assert!(ValueModel::of(&players, true).is_none());
    }

    #[test]
    fn a_few_values_far_off_move_nothing() {
        let (mut players, worth) = valued(200);
        // One in ten is worth next to nothing, as one whose contract ends is.
        for uid in (10..3500).step_by(10) {
            players.update(uid, |player| player.transfer_value = Some(1000));
        }
        let model = ValueModel::of(&players, false).unwrap();
        let ratio = model.typical(140.0, 150.0, 21.5) as f64 / worth(140.0, 150.0, 21.5);
        assert!((0.75..1.1).contains(&ratio), "{ratio}");
    }

    #[test]
    fn a_level_nobody_has_is_worth_what_the_one_below_it_is() {
        let (players, worth) = valued(120);
        let model = ValueModel::of(&players, false).unwrap();
        let ratio = model.typical(180.0, 180.0, 25.5) as f64 / worth(120.0, 120.0, 25.5);
        assert!((0.8..1.6).contains(&ratio), "{ratio}");
    }
}
