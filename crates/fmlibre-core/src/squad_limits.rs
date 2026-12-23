//! What a league's squad rules (see `rules.rs`) mean for one squad: how many of its players each limit on foreign,
//! non-EU or homegrown players counts, now and with a signing.
//!
//! The game has the counting in its code, not in the rules: a kind of rule is only a name (`foreign_over_24_players_
//! in_squad`). The editor counts the kinds it can tell a player's side of from what the game keeps of him: his
//! nationalities, the nations and clubs he was trained in, his age. A rule of another kind, or one under a condition
//! the editor does not know, is left out rather than guessed at.
//!
//! Everything here only reads memory.

use serde::Serialize;

use crate::players::PlayerSummary;
use crate::relations::Tie;
use crate::rules::{CompetitionRules, SquadRule};
use crate::session::Session;

/// Whose nationality counts as a European one where a rule limits the others: the nations of the European Union and of
/// the European Economic Area, and Switzerland, by the game's UIDs. The agreements some leagues make with other nations
/// are not among a player's data.
const EUROPEAN: [u32; 31] = [
    755, 757, 760, 761, 762, 763, 764, 766, 768, 769, 771, 772, 773, 774, 776, 777, 778, 779, 780, 782, 784, 786, 787,
    788, 789, 790, 794, 795, 796, 797, 798,
];

/// Türkiye, where a senior cap for another nation makes a player foreign whatever his second nationality.
const TURKIYE: u32 = 799;

/// The conditions of a rule that leave it in force for every club of its division: last season's players may be a year
/// older, and players of Turkic nations who joined in 2023/24 count as domestic.
const HARMLESS: [&str; 2] = ["1yol", "Tk24"];

/// Where a limit counts players.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LimitScope {
    /// Those registered for the season.
    Squad,
    /// Those named for a match.
    MatchSquad,
    /// Those on the pitch.
    Eleven,
}

/// Whom a limit counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whom {
    Foreign,
    /// Foreign and older than this.
    ForeignOver(u16),
    NonEuropean,
    /// Not European, but for the players under this age.
    NonEuropeanFrom(u16),
    /// Trained in the league's nation, or at the club, between the ages the rule names: from 15, or at any before 21.
    Homegrown {
        club: bool,
        from_fifteen: bool,
    },
    NotHomegrown {
        club: bool,
        from_fifteen: bool,
    },
}

/// A limit of a league that the editor can count a squad against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SquadLimit {
    /// The kind of rule: the game's number and its name for it.
    pub kind: u16,
    pub name: String,
    pub scope: LimitScope,
    /// Whether the value is the most it allows, rather than the least it asks for.
    pub at_most: bool,
    pub value: i32,
    #[serde(skip)]
    whom: Whom,
}

/// The limits of the league a club's squad is registered in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SquadLimits {
    /// The nation whose league it is: whose players are not foreign.
    pub nation_uid: Option<u32>,
    pub limits: Vec<SquadLimit>,
}

/// What the rules count of a player: whether he is foreign or European to the league, and where he was trained.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Passport {
    pub foreign: bool,
    pub european: bool,
    /// The homegrown rules he meets for the league's nation, and for the club (see `HOMEGROWN_RULES`).
    nation_rules: Vec<u8>,
    club_rules: Vec<u8>,
    age: Option<u16>,
}

/// A limit counted for a squad.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitCount {
    #[serde(flatten)]
    pub limit: SquadLimit,
    /// The UIDs of the club's players it counts: of all of the squad, or of the eleven for a limit on the eleven.
    pub members: Vec<u32>,
}

impl SquadLimit {
    /// The limit the rule `rule` sets, if the editor can count players against it.
    fn of(rule: &SquadRule) -> Option<Self> {
        Self::read(rule.kind, rule.name.as_deref()?, rule.at_most(), rule.value, rule.condition.as_deref())
    }

    fn read(kind: u16, name: &str, at_most: bool, value: i32, condition: Option<&str>) -> Option<Self> {
        if !(0..=99).contains(&value) || condition.is_some_and(|key| !HARMLESS.contains(&key)) {
            return None;
        }
        let (whom, scope) = whom_and_scope(name)?;
        Some(SquadLimit { kind, name: name.to_owned(), scope, at_most, value, whom })
    }

    /// Whether the limit counts the player.
    pub fn counts(&self, passport: &Passport) -> bool {
        let homegrown = |club: bool, from_fifteen: bool| {
            let rules = if club { &passport.club_rules } else { &passport.nation_rules };
            // 1 and 5 are "15-21", 5 without his loans; 2 is "0-21", which the first two meet as well.
            rules.iter().any(|rule| matches!(rule, 1 | 5) || (*rule == 2 && !from_fifteen))
        };
        match self.whom {
            Whom::Foreign => passport.foreign,
            Whom::ForeignOver(age) => passport.foreign && passport.age.is_none_or(|his| his > age),
            Whom::NonEuropean => !passport.european,
            Whom::NonEuropeanFrom(age) => !passport.european && passport.age.is_none_or(|his| his >= age),
            Whom::Homegrown { club, from_fifteen } => homegrown(club, from_fifteen),
            Whom::NotHomegrown { club, from_fifteen } => !homegrown(club, from_fifteen),
        }
    }
}

/// What the game's name for a kind of rule says it counts, and where; none for one the editor does not count.
fn whom_and_scope(name: &str) -> Option<(Whom, LimitScope)> {
    const ENDINGS: [(&str, LimitScope); 5] = [
        ("_in_match_squad", LimitScope::MatchSquad),
        ("_in_starting_11", LimitScope::Eleven),
        ("_in_playing_11", LimitScope::Eleven),
        ("_in_11", LimitScope::Eleven),
        ("_in_squad", LimitScope::Squad),
    ];
    let (base, scope) = ENDINGS
        .iter()
        .find_map(|&(ending, scope)| name.strip_suffix(ending).map(|base| (base, scope)))
        .unwrap_or((name, LimitScope::Squad));
    let whom = match base {
        "all_foreign_players" | "international_players" => Whom::Foreign,
        "non_eec_players" => Whom::NonEuropean,
        "non_eec_players_except_u23" => Whom::NonEuropeanFrom(23),
        _ => {
            if let Some(age) = base.strip_prefix("foreign_over_").and_then(|rest| rest.strip_suffix("_players")) {
                Whom::ForeignOver(age.parse().ok()?)
            } else if let Some((from_fifteen, club)) = base.strip_prefix("homegrown_players_").and_then(trained) {
                Whom::Homegrown { club, from_fifteen }
            } else {
                let (from_fifteen, club) = base.strip_prefix("non_homegrown_players_").and_then(trained)?;
                Whom::NotHomegrown { club, from_fifteen }
            }
        }
    };
    Some((whom, scope))
}

/// Whether a homegrown rule counts from the age of 15 (or from any), and whether it is the club that trained him (or
/// the nation), from the rest of its name: "15_21_from_nation".
fn trained(rest: &str) -> Option<(bool, bool)> {
    let (ages, at) = rest.split_once("_from_")?;
    let from_fifteen = match ages {
        "15_21" | "15_21_ignore_loans" => true,
        "0_21" => false,
        _ => return None,
    };
    match at {
        "nation" => Some((from_fifteen, false)),
        "club" => Some((from_fifteen, true)),
        _ => None,
    }
}

impl SquadLimits {
    /// The limits of the league whose rules these are, this season's.
    pub fn of(rules: &CompetitionRules) -> Self {
        let limits = in_order(rules.current.iter().filter_map(SquadLimit::of));
        SquadLimits { nation_uid: rules.competition.nation_uid, limits }
    }

    /// The squad's players, with their passports, counted against each limit; `eleven` the UIDs of those of them who
    /// start.
    pub fn count(&self, squad: &[(u32, Passport)], eleven: &[u32]) -> Vec<LimitCount> {
        self.limits
            .iter()
            .map(|limit| LimitCount {
                limit: limit.clone(),
                members: squad
                    .iter()
                    .filter(|(uid, passport)| {
                        (limit.scope != LimitScope::Eleven || eleven.contains(uid)) && limit.counts(passport)
                    })
                    .map(|&(uid, _)| uid)
                    .collect(),
            })
            .collect()
    }
}

/// Limits as they bind: of a kind there twice the stricter one, and those on the squad before those on a match, the
/// most a squad may have before the least it must.
fn in_order(read: impl Iterator<Item = SquadLimit>) -> Vec<SquadLimit> {
    let mut limits: Vec<SquadLimit> = Vec::new();
    for limit in read {
        match limits.iter_mut().find(|known| known.kind == limit.kind && known.at_most == limit.at_most) {
            Some(known) => {
                let stricter = if limit.at_most { limit.value < known.value } else { limit.value > known.value };
                if stricter {
                    *known = limit;
                }
            }
            None => limits.push(limit),
        }
    }
    limits.sort_by_key(|limit| (limit.scope as u8, !limit.at_most));
    limits
}

impl Session {
    /// What squad rules count of `player` in a league of the nation `nation` for the club `club`: his nationalities,
    /// the second ones among them, and his trainings, read from his relations. In Türkiye a second nationality does
    /// not count for one with a senior cap: he is tied to the nation he plays for.
    pub fn passport(&self, player: &PlayerSummary, nation: Option<u32>, club: u32) -> Passport {
        let relations = self.relations(player).unwrap_or_default();
        let seconds: Vec<u32> =
            relations.iter().filter(|tie| tie.tie == Tie::Nationality).map(|tie| tie.target_uid).collect();
        let rules = |tie: Tie, target: Option<u32>| -> Vec<u8> {
            relations
                .iter()
                .filter(|relation| relation.tie == tie && Some(relation.target_uid) == target)
                .filter_map(|relation| relation.rule)
                .collect()
        };
        let capped = nation == Some(TURKIYE) && player.nation_uid != nation && self.senior_caps(player) > 0;
        Passport {
            foreign: foreign(player.nation_uid, &seconds, nation, capped),
            european: player.nation_uid.iter().chain(&seconds).any(|uid| EUROPEAN.contains(uid)),
            nation_rules: rules(Tie::TrainedInNation, nation),
            club_rules: rules(Tie::TrainedAtClub, Some(club)),
            age: player.age,
        }
    }

    /// How often the player played for a nation's senior team; 0 where that cannot be read.
    fn senior_caps(&self, player: &PlayerSummary) -> u16 {
        let p = &self.layout.player;
        let at = player.address + p.at(p.international_caps, player.shift);
        self.process.read_bytes(at, 2).map_or(0, |bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
    }
}

/// Whether a player of the nation `first`, with the second nationalities `seconds`, is foreign in a league of
/// `nation`; `capped` when his senior caps leave only the first to count.
fn foreign(first: Option<u32>, seconds: &[u32], nation: Option<u32>, capped: bool) -> bool {
    let Some(nation) = nation else {
        return false;
    };
    first != Some(nation) && (capped || !seconds.contains(&nation))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit(name: &str, at_most: bool, value: i32) -> SquadLimit {
        let (whom, scope) = whom_and_scope(name).expect(name);
        SquadLimit { kind: 1, name: name.to_owned(), scope, at_most, value, whom }
    }

    fn passport(foreign: bool, european: bool, age: u16) -> Passport {
        Passport { foreign, european, age: Some(age), ..Passport::default() }
    }

    #[test]
    fn the_kinds_the_editor_counts_and_where() {
        let read = |name: &str| whom_and_scope(name);
        assert_eq!(read("all_foreign_players_in_squad"), Some((Whom::Foreign, LimitScope::Squad)));
        assert_eq!(read("all_foreign_players_in_match_squad"), Some((Whom::Foreign, LimitScope::MatchSquad)));
        assert_eq!(read("all_foreign_players_in_starting_11"), Some((Whom::Foreign, LimitScope::Eleven)));
        assert_eq!(read("foreign_over_24_players_in_squad"), Some((Whom::ForeignOver(24), LimitScope::Squad)));
        assert_eq!(read("non_eec_players_in_11"), Some((Whom::NonEuropean, LimitScope::Eleven)));
        assert_eq!(
            read("homegrown_players_15_21_ignore_loans_from_club_in_squad"),
            Some((Whom::Homegrown { club: true, from_fifteen: true }, LimitScope::Squad))
        );
        // A name without an ending counts the squad.
        assert_eq!(
            read("homegrown_players_0_21_from_nation"),
            Some((Whom::Homegrown { club: false, from_fifteen: false }, LimitScope::Squad))
        );
        assert_eq!(
            read("non_homegrown_players_0_21_from_nation_in_match_squad"),
            Some((Whom::NotHomegrown { club: false, from_fifteen: false }, LimitScope::MatchSquad))
        );
        for other in [
            "max_squad_size",
            "goalkeepers_in_squad",
            "all_foreign_players_on_bench",
            "all_foreign_players_except_asian_in_squad",
            "u23_homegrown_players_0_19_for_1_year_from_nation_in_match_squad",
            "yearly_wage",
        ] {
            assert_eq!(read(other), None, "{other}");
        }
    }

    #[test]
    fn who_is_foreign() {
        const GERMANY: u32 = 771;
        const ITALY: u32 = 776;
        assert!(!foreign(Some(TURKIYE), &[], Some(TURKIYE), false));
        assert!(foreign(Some(ITALY), &[], Some(TURKIYE), false));
        // A second nationality counts, until senior caps tie him to the first.
        assert!(!foreign(Some(GERMANY), &[TURKIYE], Some(TURKIYE), false));
        assert!(foreign(Some(ITALY), &[TURKIYE], Some(TURKIYE), true));
        // Nobody is foreign to a league of no nation.
        assert!(!foreign(Some(ITALY), &[], None, false));
    }

    #[test]
    fn homegrown_rules_by_the_ages_they_name() {
        let trained = |rules: &[u8]| Passport { nation_rules: rules.to_vec(), ..Passport::default() };
        let (from_fifteen, from_birth) = (
            limit("homegrown_players_15_21_from_nation", false, 8),
            limit("homegrown_players_0_21_from_nation", false, 8),
        );
        for (rules, fifteen, birth) in [
            (&[1][..], true, true),
            (&[5], true, true),
            (&[2], false, true),
            (&[10], false, false),
            (&[], false, false),
        ] {
            assert_eq!(from_fifteen.counts(&trained(rules)), fifteen, "{rules:?}");
            assert_eq!(from_birth.counts(&trained(rules)), birth, "{rules:?}");
        }
    }

    #[test]
    fn a_squad_is_counted_against_each_limit() {
        let limits = SquadLimits {
            limits: vec![
                limit("all_foreign_players_in_squad", true, 2),
                limit("foreign_over_24_players_in_squad", true, 1),
                limit("all_foreign_players_in_11", true, 1),
                limit("homegrown_players_15_21_from_nation", false, 1),
            ],
            ..SquadLimits::default()
        };
        let squad = [
            (1, passport(true, true, 30)),
            (2, passport(true, false, 22)),
            (3, passport(false, false, 27)),
            (4, Passport { nation_rules: vec![1], ..passport(false, false, 20) }),
        ];
        let members: Vec<Vec<u32>> = limits.count(&squad, &[2, 3]).into_iter().map(|count| count.members).collect();
        // The one on the eleven counts those who start alone.
        assert_eq!(members, vec![vec![1, 2], vec![1], vec![2], vec![4]]);
        // One whose age is not known may be older than any.
        let unknown = Passport { age: None, ..passport(true, true, 0) };
        assert!(limits.limits[1].counts(&unknown));
    }

    #[test]
    fn a_leagues_rules_give_its_limits() {
        let rules = [
            SquadLimit::read(21, "all_foreign_players_in_match_squad", true, 12, None),
            SquadLimit::read(20, "all_foreign_players_in_squad", true, 14, None),
            SquadLimit::read(20, "all_foreign_players_in_squad", true, 12, Some("Tk24")),
            // In force for some clubs only, or of a kind the editor does not count.
            SquadLimit::read(22, "non_eec_players_in_squad", true, 8, Some("twbt")),
            SquadLimit::read(23, "max_squad_size", true, 28, None),
            SquadLimit::read(24, "homegrown_players_15_21_from_nation", false, 8, None),
        ];
        let read: Vec<(String, bool, i32)> = in_order(rules.into_iter().flatten())
            .into_iter()
            .map(|limit| (limit.name, limit.at_most, limit.value))
            .collect();
        assert_eq!(
            read,
            vec![
                ("all_foreign_players_in_squad".to_owned(), true, 12),
                ("homegrown_players_15_21_from_nation".to_owned(), false, 8),
                ("all_foreign_players_in_match_squad".to_owned(), true, 12),
            ]
        );
    }
}
