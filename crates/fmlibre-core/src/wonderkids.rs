//! The young players with the most to come, each with what the editor expects of him (see `outlook.rs`): how likely he
//! is to come near his potential, how fast he grows and what holds him back, where he stands among players of his age,
//! what he would cost against others like him, and what he may be sold for in three years. And where such players come
//! from: how good the nations and the clubs are at bringing them up.
//!
//! Potential, facilities and youth ratings are the game's; the rest are the editor's estimates. Everything here only
//! reads memory.

use std::collections::HashMap;

use fmlibre_mem::is_user_pointer;
use serde::{Deserialize, Serialize};

use crate::clubs::ClubSummary;
use crate::date::FmDate;
use crate::edit::{Entity, YOUTH_RATING};
use crate::index::SearchIndex;
use crate::national::NationalIndex;
use crate::outlook::{Character, Outlook, Prospect, ValueModel, value_ahead};
use crate::players::{PlayerIndex, PlayerSummary};
use crate::scout_lists::{best_position, played_positions};
use crate::scouting::{Buyer, Looking};
use crate::session::Session;
use crate::timeline::Timeline;

/// Who counts as a wonderkid unless the request says otherwise: this old at most, with a potential of this at least.
const MOST_AGE: u16 = 21;
const LEAST_POTENTIAL: i16 = 140;

/// How many a list gives unless asked for another number.
const LISTED: usize = 100;

/// The years after which a sale is reckoned.
pub const SALE_YEARS: usize = 3;

/// A player who came into the save within this many days is new.
const NEW_DAYS: i64 = 183;

/// What a club asks for a player of the first team, in hundredths of his value (see `scouting.rs`): what the typical
/// value is weighed at against a fee.
const USUAL_FEE: i64 = 115;

/// The oldest a player still counts for the youth of a nation or a club.
const YOUTH_AGE: u16 = 19;

/// How many clubs the youth quality lists, and among how many of the best known it looks.
const LISTED_CLUBS: usize = 100;
const KNOWN_CLUBS: usize = 5000;

/// How the list is ordered, the most or the cheapest first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WonderkidOrder {
    /// The current ability expected in five years: the default.
    #[default]
    Expected,
    Chance,
    Potential,
    Ability,
    /// What he gained in the last twelve months.
    Gained,
    Profit,
    /// The fee against that of others like him.
    Price,
}

/// What wonderkids are looked for.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WonderkidRequest {
    pub max_age: Option<u16>,
    pub min_potential: Option<i16>,
    /// A key of `SCOUT_POSITIONS`.
    pub position: Option<String>,
    /// Only players of the nation, or only those at the club, with this UID.
    pub nation: Option<u32>,
    pub club: Option<u32>,
    /// Only players the club can pay.
    pub within_budget: bool,
    /// Only players who came into the save in the last half year, as the development records have it.
    pub only_new: bool,
    pub order: WonderkidOrder,
    pub limit: Option<usize>,
}

/// What a player's current ability gained over the last three, six and twelve months, as the career's development
/// records have it; none where no record is that old.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gained {
    pub three: Option<i32>,
    pub six: Option<i32>,
    pub twelve: Option<i32>,
}

/// A wonderkid and what is expected of him.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wonderkid {
    pub player: PlayerSummary,
    /// The position he plays best, a key of `SCOUT_POSITIONS`.
    pub position: &'static str,
    pub character: Character,
    pub outlook: Outlook,
    /// Of the players of his age, how many in a hundred he is better than now.
    pub better_than_peers: u8,
    pub gained: Gained,
    /// When he came into the save, if that was in the last half year.
    pub arrived: Option<FmDate>,
    /// Whether he is one of the club's own already: then nothing below but his value ahead is told.
    pub own: bool,
    /// How likely he is to join, his fee and his wage, as the scout's advice estimates them.
    pub probability: Option<u8>,
    pub fee: Option<i64>,
    pub wage: Option<i64>,
    /// How much more (or, below nothing, less) the fee is than one for a player of his age, ability and potential
    /// usually is, in percent.
    pub price: Option<i32>,
    /// What he may be worth in three years, and how much more that is than the fee, pounds.
    pub value_ahead: Option<i64>,
    pub profit: Option<i64>,
}

/// The wonderkids found.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wonderkids {
    pub players: Vec<Wonderkid>,
    /// How many there are in all.
    pub found: usize,
    /// The training facilities of the club, 1–20, which the estimates count on: what he would grow with there.
    pub training: Option<u8>,
}

/// A youngster of a nation or a club, by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Talent {
    pub uid: u32,
    pub name: String,
    pub potential: i16,
}

/// How good a nation is at bringing players up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YouthNation {
    pub nation_uid: u32,
    pub name: String,
    pub code: Option<String>,
    /// The game's own youth rating, 0–200: how good its newly made players are.
    pub rating: u16,
    /// Its players of 19 or younger with a potential of 140 or more, and the best of them.
    pub talents: usize,
    pub best: Vec<Talent>,
}

/// How good a club is at bringing players up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YouthClub {
    pub uid: u32,
    pub name: String,
    pub nation: Option<String>,
    pub nation_uid: Option<u32>,
    /// The game's, 1–20.
    pub facilities: u8,
    pub coaching: u8,
    pub recruitment: u8,
    pub talents: usize,
    pub best: Vec<Talent>,
    /// Its place in the order of the list, from 1.
    pub place: usize,
}

/// Nations and clubs by how good they are at bringing players up, the best first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YouthQuality {
    pub nations: Vec<YouthNation>,
    /// The best hundred, and the manager's own club wherever it stands.
    pub clubs: Vec<YouthClub>,
}

/// The youngsters among the players, by nation or by club, the best first.
struct Talents(HashMap<u32, Vec<Talent>>);

/// The most of them named.
const NAMED: usize = 3;

impl Talents {
    fn of<'a>(youngsters: &[&'a PlayerSummary], key: impl Fn(&'a PlayerSummary) -> Option<u32>) -> Self {
        let mut by: HashMap<u32, Vec<Talent>> = HashMap::new();
        for player in youngsters {
            if let Some(key) = key(player) {
                let talent = Talent { uid: player.uid, name: player.name.clone(), potential: player.potential_ability };
                by.entry(key).or_default().push(talent);
            }
        }
        for talents in by.values_mut() {
            talents.sort_by_key(|talent| (std::cmp::Reverse(talent.potential), talent.uid));
        }
        Talents(by)
    }

    /// How many, and the best of them.
    fn at(&self, key: u32) -> (usize, Vec<Talent>) {
        self.0
            .get(&key)
            .map_or((0, Vec::new()), |talents| (talents.len(), talents.iter().take(NAMED).cloned().collect()))
    }
}

/// The current abilities of the players of each age, in order: where one stands among those of his age.
struct Peers(HashMap<u16, Vec<u16>>);

impl Peers {
    fn of(players: &PlayerIndex, women: bool, most_age: u16) -> Self {
        let mut by: HashMap<u16, Vec<u16>> = HashMap::new();
        for player in players.iter().filter(|player| player.woman.unwrap_or(false) == women) {
            if let Some(age) = player.age.filter(|&age| age <= most_age) {
                by.entry(age).or_default().push(player.current_ability);
            }
        }
        by.values_mut().for_each(|abilities| abilities.sort_unstable());
        Peers(by)
    }

    /// Of a hundred players of his age, how many he is better than.
    fn better_than(&self, player: &PlayerSummary) -> u8 {
        let abilities = player.age.and_then(|age| self.0.get(&age)).map_or(&[][..], Vec::as_slice);
        if abilities.is_empty() {
            return 0;
        }
        (abilities.partition_point(|&ability| ability < player.current_ability) * 100 / abilities.len()) as u8
    }
}

/// How much more a fee is than the usual one for a player worth `typical`, in percent.
fn price(fee: i64, typical: i64) -> Option<i32> {
    let usual = typical * USUAL_FEE / 100;
    (usual > 0).then(|| (fee * 100 / usual - 100).clamp(-100, 999) as i32)
}

/// Puts the wonderkids in the order asked for; those the order knows nothing of last.
fn sort(kids: &mut [Wonderkid], order: WonderkidOrder) {
    let expected = |kid: &Wonderkid| kid.outlook.years.last().map_or(0, |year| i64::from(year.expected));
    // The more the better, but for the price.
    let key = |kid: &Wonderkid| -> Option<i64> {
        match order {
            WonderkidOrder::Expected => Some(expected(kid)),
            WonderkidOrder::Chance => Some(i64::from(kid.outlook.chance)),
            WonderkidOrder::Potential => Some(i64::from(kid.player.potential_ability)),
            WonderkidOrder::Ability => Some(i64::from(kid.player.current_ability)),
            WonderkidOrder::Gained => kid.gained.twelve.or(kid.gained.six).or(kid.gained.three).map(i64::from),
            WonderkidOrder::Profit => kid.profit,
            WonderkidOrder::Price => kid.price.map(|price| -i64::from(price)),
        }
    };
    // None sorts before any number, so it comes last when turned round.
    kids.sort_by_cached_key(|kid| std::cmp::Reverse((key(kid), expected(kid), kid.player.potential_ability)));
}

impl Session {
    /// The wonderkids for the club `buyer`, its own among them (see [`Wonderkid`]). `timeline` is the career's
    /// development records, and `edited` when the editor last changed what decides a player's growth (see
    /// [`Timeline::lately`]).
    pub fn wonderkids(
        &self,
        request: &WonderkidRequest,
        buyer: &Buyer<'_>,
        players: &PlayerIndex,
        clubs: &SearchIndex<ClubSummary>,
        timeline: &Timeline,
        edited: &HashMap<u32, u64>,
    ) -> Wonderkids {
        let women = buyer.club.women;
        let most_age = request.max_age.unwrap_or(MOST_AGE);
        let least = request.min_potential.unwrap_or(LEAST_POTENTIAL);
        let today = self.game_date();
        let training = self.training(buyer.club);
        let arrived = |uid: u32| {
            let today = today?;
            timeline.arrived(uid).filter(|&date| date > today.plus_days(-NEW_DAYS))
        };
        let chosen: Vec<&PlayerSummary> = players
            .iter()
            .filter(|player| player.woman.unwrap_or(false) == women)
            .filter(|player| player.potential_ability >= least && player.age.is_some_and(|age| age <= most_age))
            .filter(|player| request.nation.is_none_or(|nation| player.nation_uid == Some(nation)))
            .filter(|player| request.club.is_none_or(|club| player.club_uid == Some(club)))
            .filter(|player| {
                request.position.as_deref().is_none_or(|position| played_positions(player).contains(&position))
            })
            .filter(|player| !request.only_new || arrived(player.uid).is_some())
            .collect();

        let peers = Peers::of(players, women, most_age);
        let values = ValueModel::of(players, women);
        let looking = Looking { buyer, clubs, today, wage_room: buyer.wage_room() };
        let uids: Vec<u32> = chosen.iter().map(|player| player.uid).collect();
        let gained = Gains::of(timeline, &chosen, today, edited);
        let lately = today.map(|today| timeline.lately(&uids, today, edited)).unwrap_or_default();
        // What each did lately he did at his own club, with its training facilities.
        let mut facilities: HashMap<u32, Option<u8>> = HashMap::new();
        let mut trained_with =
            |club: u32| *facilities.entry(club).or_insert_with(|| clubs.get(club).and_then(|club| self.training(club)));
        let within = |amount: Option<i64>, most: Option<i64>| {
            most.is_none_or(|most| amount.is_some_and(|amount| amount <= most.max(0)))
        };
        let mut kids: Vec<Wonderkid> = chosen
            .into_iter()
            .filter_map(|player| {
                let owner = self.contract_club(player);
                let own = [player.club_uid, owner].contains(&Some(buyer.club.uid));
                let terms = (!own).then(|| self.terms(player, owner, &looking));
                let (fee, wage) = (terms.as_ref().and_then(|t| t.fee), terms.as_ref().and_then(|t| t.wage));
                if request.within_budget
                    && !own
                    && !(within(fee, buyer.transfer_budget) && within(wage, looking.wage_room))
                {
                    return None;
                }
                let character = self.character(player)?;
                let age = self.exact_age(player)?;
                let lately = lately.get(&player.uid).copied();
                let there = lately.and(player.club_uid).and_then(&mut trained_with);
                let prospect = Prospect::new(player, age, character, training).after(lately, there);
                let ahead = values.as_ref().map(|values| value_ahead(&prospect, player, values, SALE_YEARS));
                let (ability, potential) =
                    (f32::from(player.current_ability), f32::from(player.potential_ability.max(0)));
                Some(Wonderkid {
                    position: best_position(player),
                    character,
                    outlook: prospect.outlook(),
                    better_than_peers: peers.better_than(player),
                    gained: gained.at(player),
                    arrived: arrived(player.uid),
                    own,
                    probability: terms.map(|terms| terms.probability),
                    fee,
                    wage,
                    price: fee
                        .zip(values.as_ref())
                        .and_then(|(fee, values)| price(fee, values.typical(ability, potential, age))),
                    value_ahead: ahead,
                    profit: ahead.zip(fee).map(|(ahead, fee)| ahead - fee),
                    player: player.clone(),
                })
            })
            .collect();
        let found = kids.len();
        sort(&mut kids, request.order);
        kids.truncate(request.limit.unwrap_or(LISTED).clamp(1, 500));
        Wonderkids { players: kids, found, training }
    }

    /// The club's training facilities, 1–20, which its players' growth depends on.
    pub fn training(&self, club: &ClubSummary) -> Option<u8> {
        self.youth_facilities(club).map(|[training, ..]| training)
    }

    /// The club's training facilities, youth facilities, youth coaching and youth recruitment, 1–20; none where they
    /// cannot be read.
    pub fn youth_facilities(&self, club: &ClubSummary) -> Option<[u8; 4]> {
        let i = &self.layout.club_info;
        let info =
            self.process.read_u64(club.address + self.layout.club.info).ok().filter(|&at| is_user_pointer(at))?;
        let places = [i.training, i.youth_facilities, i.youth_coaching, i.youth_recruitment];
        let first = places.into_iter().min()?;
        let last = places.into_iter().max()?;
        let bytes = self.process.read_bytes(info + first, (last - first + 1) as usize).ok()?;
        let read = places.map(|at| bytes[(at - first) as usize]);
        read.iter().all(|value| (1..=20).contains(value)).then_some(read)
    }

    /// Nations and clubs by how good they are at bringing players up (see [`YouthQuality`]), for the manager of
    /// `club`: men's or women's as it is.
    pub fn youth_quality(
        &self,
        club: &ClubSummary,
        players: &PlayerIndex,
        clubs: &SearchIndex<ClubSummary>,
        nationals: &NationalIndex,
    ) -> YouthQuality {
        let youngsters: Vec<&PlayerSummary> = players
            .iter()
            .filter(|player| player.woman.unwrap_or(false) == club.women)
            .filter(|player| {
                player.potential_ability >= LEAST_POTENTIAL && player.age.is_some_and(|age| age <= YOUTH_AGE)
            })
            .collect();

        let field = self.field(Entity::NationalTeam, YOUTH_RATING).ok();
        let by_nation = Talents::of(&youngsters, |player| player.nation_uid);
        let mut nations: Vec<YouthNation> = nationals
            .iter()
            .filter(|team| team.women == club.women)
            .filter_map(|team| {
                let field = field.as_ref()?;
                let rating = self.read_field(&team.target(), field).ok().filter(|&value| field.is_plausible(value))?;
                let (talents, best) = by_nation.at(team.nation_uid);
                Some(YouthNation {
                    nation_uid: team.nation_uid,
                    name: team.name.clone(),
                    code: team.code.clone(),
                    rating: u16::try_from(rating).ok()?,
                    talents,
                    best,
                })
            })
            .collect();
        nations.sort_by(|a, b| b.rating.cmp(&a.rating).then(b.talents.cmp(&a.talents)));

        // The best known clubs are the ones with the best youth set-ups: the index has them first.
        let by_club = Talents::of(&youngsters, |player| player.club_uid);
        let mut known: Vec<&ClubSummary> = clubs.iter().filter(|known| known.women == club.women).collect();
        known.sort_by_key(|known| std::cmp::Reverse(known.reputation));
        let own = known.iter().position(|known| known.uid == club.uid).filter(|&at| at >= KNOWN_CLUBS);
        let own = own.map(|at| known[at]);
        let mut rated: Vec<YouthClub> = known
            .into_iter()
            .take(KNOWN_CLUBS)
            .chain(own)
            .filter_map(|club| {
                let [_, facilities, coaching, recruitment] = self.youth_facilities(club)?;
                let (talents, best) = by_club.at(club.uid);
                Some(YouthClub {
                    uid: club.uid,
                    name: club.name.clone(),
                    nation: club.nation.clone(),
                    nation_uid: club.nation_uid,
                    facilities,
                    coaching,
                    recruitment,
                    talents,
                    best,
                    place: 0,
                })
            })
            .collect();
        rated.sort_by_key(|club| {
            let quality = u16::from(club.facilities) + u16::from(club.coaching) + u16::from(club.recruitment);
            std::cmp::Reverse((quality, club.talents))
        });
        rated.iter_mut().enumerate().for_each(|(i, club)| club.place = i + 1);
        let clubs = rated.into_iter().filter(|rated| rated.place <= LISTED_CLUBS || rated.uid == club.uid).collect();
        YouthQuality { nations, clubs }
    }
}

/// What the development records say of the players looked at.
struct Gains([HashMap<u32, i32>; 3]);

impl Gains {
    fn of(timeline: &Timeline, players: &[&PlayerSummary], today: Option<FmDate>, edited: &HashMap<u32, u64>) -> Self {
        let uids: Vec<u32> = players.iter().map(|player| player.uid).collect();
        let ability: HashMap<u32, i32> =
            players.iter().map(|player| (player.uid, i32::from(player.current_ability))).collect();
        Gains([91, 182, 365].map(|days| {
            today.map_or_else(HashMap::new, |today| {
                timeline.grown(&uids, today, days, edited, |uid| ability.get(&uid).copied())
            })
        }))
    }

    fn at(&self, player: &PlayerSummary) -> Gained {
        let [three, six, twelve] = [0, 1, 2].map(|i| self.0[i].get(&player.uid).copied());
        Gained { three, six, twelve }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outlook::YearAhead;

    fn player(uid: u32, age: u16, ability: u16, potential: i16) -> PlayerSummary {
        PlayerSummary {
            age: Some(age),
            current_ability: ability,
            potential_ability: potential,
            nation_uid: Some(7),
            ..PlayerSummary::test(uid, "A")
        }
    }

    fn kid(uid: u32, expected: u16, chance: u8, profit: Option<i64>, price: Option<i32>) -> Wonderkid {
        let character = Character {
            professionalism: 12,
            determination: 12,
            ambition: 12,
            natural_fitness: 12,
            injury_proneness: 8,
        };
        Wonderkid {
            player: player(uid, 18, 100, 160),
            position: "mc",
            character,
            outlook: Outlook {
                years: vec![YearAhead { years: 5, expected, low: expected, high: expected }],
                chance,
                pace: None,
                next_year: 0.0,
                effects: Vec::new(),
                recent: None,
            },
            better_than_peers: 0,
            gained: Gained::default(),
            arrived: None,
            own: false,
            probability: None,
            fee: None,
            wage: None,
            price,
            value_ahead: None,
            profit,
        }
    }

    #[test]
    fn where_one_stands_among_those_of_his_age() {
        let players: Vec<PlayerSummary> =
            (0..100).map(|i| player(i, 18, i as u16, 150)).chain([player(200, 19, 40, 150)]).collect();
        let players = PlayerIndex::new(players);
        let peers = Peers::of(&players, false, 21);
        assert_eq!(peers.better_than(&player(300, 18, 95, 150)), 95);
        assert_eq!(peers.better_than(&player(300, 18, 200, 150)), 100);
        assert_eq!(peers.better_than(&player(300, 19, 40, 150)), 0);
        // Nobody of that age to compare him with.
        assert_eq!(peers.better_than(&player(300, 16, 95, 150)), 0);
    }

    #[test]
    fn a_price_against_the_usual_one() {
        assert_eq!(price(115, 100), Some(0));
        assert_eq!(price(69, 100), Some(-40));
        assert_eq!(price(230, 100), Some(100));
        assert_eq!(price(0, 100), Some(-100));
        assert_eq!(price(5, 0), None);
    }

    #[test]
    fn lists_in_the_order_asked_for() {
        let kids = || {
            vec![kid(1, 150, 40, Some(5), Some(10)), kid(2, 160, 20, None, None), kid(3, 140, 90, Some(9), Some(-30))]
        };
        let sorted = |order| {
            let mut kids = kids();
            sort(&mut kids, order);
            kids.iter().map(|kid| kid.player.uid).collect::<Vec<u32>>()
        };
        assert_eq!(sorted(WonderkidOrder::Expected), vec![2, 1, 3]);
        assert_eq!(sorted(WonderkidOrder::Chance), vec![3, 1, 2]);
        // The cheapest first; what is not known comes last.
        assert_eq!(sorted(WonderkidOrder::Price), vec![3, 1, 2]);
        assert_eq!(sorted(WonderkidOrder::Profit), vec![3, 1, 2]);
    }

    #[test]
    fn talents_by_nation_the_best_first() {
        let players: Vec<PlayerSummary> = (1..=5).map(|i| player(i, 17, 90, 140 + i as i16)).collect();
        let youngsters: Vec<&PlayerSummary> = players.iter().collect();
        let talents = Talents::of(&youngsters, |player| player.nation_uid);
        let (count, best) = talents.at(7);
        assert_eq!((count, best.iter().map(|talent| talent.uid).collect::<Vec<_>>()), (5, vec![5, 4, 3]));
        assert_eq!(talents.at(8), (0, Vec::new()));
    }
}
