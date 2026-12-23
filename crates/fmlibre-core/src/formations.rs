//! Which formation suits a squad: the best eleven the squad has for each of the common ones, every player in the roles
//! of his position that suit him best, and how well it fits.
//!
//! The roles are left open on purpose: a formation is a shape, and the question is how many of the squad's best players
//! have a place in it. The tactic in use is weighed the same way beside them, so that its number compares with theirs;
//! how well the squad fits it with the roles it has is the best eleven's (see `best_eleven.rs`). A formation is taken to
//! be the same with the ball and without it.
//!
//! Nothing here reads the game: it works on the players as the lists have them.

use serde::Serialize;

use crate::best_eleven::{fit_of, gain_of, total_of, two_elevens};
use crate::players::PlayerSummary;
use crate::scout_lists::Measures;
use crate::scouting::Measured;

/// The formations weighed, each the positions of its eleven places, the goalkeeper first and then line by line from the
/// back, from the right to the left.
pub const FORMATIONS: &[[&str; 11]] = &[
    ["gk", "dr", "dc", "dc", "dl", "mc", "mc", "amr", "amc", "aml", "st"],
    ["gk", "dr", "dc", "dc", "dl", "dm", "dm", "amr", "amc", "aml", "st"],
    ["gk", "dr", "dc", "dc", "dl", "dm", "mc", "mc", "amr", "aml", "st"],
    ["gk", "dr", "dc", "dc", "dl", "mr", "mc", "mc", "ml", "st", "st"],
    ["gk", "dr", "dc", "dc", "dl", "mr", "mc", "mc", "ml", "amc", "st"],
    ["gk", "dr", "dc", "dc", "dl", "dm", "mr", "mc", "mc", "ml", "st"],
    ["gk", "dr", "dc", "dc", "dl", "dm", "mc", "mc", "amc", "st", "st"],
    ["gk", "dr", "dc", "dc", "dl", "mc", "mc", "mc", "amc", "st", "st"],
    ["gk", "dr", "dc", "dc", "dl", "mc", "mc", "mc", "amc", "amc", "st"],
    ["gk", "dr", "dc", "dc", "dl", "mc", "mc", "amr", "aml", "st", "st"],
    ["gk", "dr", "dc", "dc", "dl", "mc", "mc", "amc", "amc", "st", "st"],
    ["gk", "dc", "dc", "dc", "wbr", "wbl", "mc", "mc", "mc", "st", "st"],
    ["gk", "dc", "dc", "dc", "wbr", "wbl", "mc", "mc", "amr", "aml", "st"],
    ["gk", "dc", "dc", "dc", "wbr", "wbl", "mc", "mc", "amc", "amc", "st"],
    ["gk", "dc", "dc", "dc", "wbr", "wbl", "dm", "mc", "mc", "st", "st"],
    ["gk", "dr", "dc", "dc", "dc", "dl", "mc", "mc", "mc", "st", "st"],
    ["gk", "dr", "dc", "dc", "dc", "dl", "mr", "mc", "mc", "ml", "st"],
];

/// A formation's name by its lines, from the back ("4-2-3-1"), the way football writes it: wing-backs beside three
/// centre-backs count to the midfield, wide forwards without a number ten between them to the attack, and a holding
/// midfielder behind two others to the midfield of a 4-3-3. None for positions that are not those of an eleven.
pub fn formation_name(positions: &[&str]) -> Option<String> {
    let count = |keys: &[&str]| positions.iter().filter(|position| keys.contains(position)).count();
    if positions.len() != 11 || count(&["gk"]) != 1 {
        return None;
    }
    let (centre_backs, full_backs, wing_backs) = (count(&["dc"]), count(&["dr", "dl"]), count(&["wbr", "wbl"]));
    let (mut holding, mut midfield) = (count(&["dm"]), count(&["mr", "mc", "ml"]));
    let (mut behind, mut attack) = (count(&["amr", "amc", "aml"]), count(&["st"]));
    let mut back = centre_backs + full_backs;
    if centre_backs >= 3 && full_backs == 0 {
        // The wing-backs are the wide men of the midfield, or of the holding line where there is no other.
        if midfield == 0 {
            midfield = holding + wing_backs;
            holding = 0;
        } else {
            midfield += wing_backs;
        }
    } else {
        back += wing_backs;
    }
    if attack > 0 && behind > 0 && count(&["amc"]) == 0 {
        attack += behind;
        behind = 0;
        if holding > 0 && midfield > 0 && holding + midfield == 3 {
            midfield += holding;
            holding = 0;
        }
    }
    let lines = [back, holding, midfield, behind, attack];
    Some(lines.iter().filter(|&&line| line > 0).map(usize::to_string).collect::<Vec<_>>().join("-"))
}

/// A player in a formation's best eleven: his position there, his fit (0–100), and the roles of the position that suit
/// him best.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormationPlayer {
    pub uid: u32,
    pub name: String,
    pub fit: u8,
    pub in_possession: Option<&'static str>,
    pub out_of_possession: Option<&'static str>,
}

/// How well a formation suits a squad.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormationFit {
    pub name: String,
    /// Whether two holding midfielders make its midfield: the shape that shares its name with one of central ones.
    pub holding: bool,
    pub positions: Vec<&'static str>,
    /// How well the best eleven fits it, 0–100 to one decimal, and the second one: a place nobody can play counts
    /// nothing.
    pub average: f32,
    pub second_average: f32,
    /// Whether it is the formation of the tactic in use.
    pub current: bool,
    /// The best eleven, by place.
    pub players: Vec<Option<FormationPlayer>>,
}

/// How well each of [`FORMATIONS`], and `current` when it is none of them, suits `players`, the best first.
pub(crate) fn formations_for(current: Option<&[&'static str]>, players: &[&PlayerSummary]) -> Vec<FormationFit> {
    let Ok(measures) = Measures::new() else {
        return Vec::new();
    };
    let sorted = |positions: &[&'static str]| {
        let mut out = positions.to_vec();
        out.sort_unstable();
        out
    };
    let now = current.filter(|positions| formation_name(positions).is_some()).map(sorted);
    let mut formations: Vec<(Vec<&'static str>, bool)> =
        FORMATIONS.iter().map(|positions| (positions.to_vec(), Some(sorted(positions)) == now)).collect();
    if let (Some(positions), Some(_)) = (current, &now)
        && !formations.iter().any(|(_, current)| *current)
    {
        formations.push((positions.to_vec(), true));
    }
    // Each player's measure at each position, once: the formations share them.
    let mut at: Vec<(&'static str, Vec<Option<Measured>>)> = Vec::new();
    for &position in formations.iter().flat_map(|(positions, _)| positions) {
        if !at.iter().any(|(known, _)| *known == position) {
            at.push((position, players.iter().map(|player| measures.of(position, player)).collect()));
        }
    }
    let measured = |position: &str| at.iter().find(|(known, _)| *known == position).map(|(_, row)| row);
    let mut out: Vec<(i64, FormationFit)> = formations
        .into_iter()
        .filter_map(|(positions, current)| {
            let rows: Vec<&Vec<Option<Measured>>> =
                positions.iter().map(|position| measured(position)).collect::<Option<_>>()?;
            let gains: Vec<Vec<i64>> = rows
                .iter()
                .map(|row| row.iter().map(|m| m.map_or(0, |m| gain_of(f32::from(m.fit), m.both))).collect())
                .collect();
            let [first, second] = two_elevens(&gains, players.len());
            let average = |eleven: &[Option<usize>]| {
                let tenths = fit_of(total_of(&gains, eleven)) as f32;
                (tenths / positions.len() as f32).round() / 10.0
            };
            let picks = first
                .iter()
                .enumerate()
                .map(|(place, pick)| {
                    let player = players[(*pick)?];
                    let m = rows[place][(*pick)?]?;
                    Some(FormationPlayer {
                        uid: player.uid,
                        name: player.name.clone(),
                        fit: m.fit,
                        in_possession: m.ip.map(|(_, key)| key),
                        out_of_possession: m.oop.map(|(_, key)| key),
                    })
                })
                .collect();
            let fit = FormationFit {
                name: formation_name(&positions)?,
                holding: positions.iter().filter(|&&position| position == "dm").count() == 2,
                average: average(&first),
                second_average: average(&second),
                current,
                players: picks,
                positions,
            };
            Some((total_of(&gains, &first), fit))
        })
        .collect();
    out.sort_by_key(|(total, _)| std::cmp::Reverse(*total));
    out.into_iter().map(|(_, fit)| fit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::details::ATTRIBUTE_GROUPS;
    use crate::filter::attribute_keys;
    use crate::scouting::scout_position;

    #[test]
    fn every_formation_is_an_eleven_of_positions_with_a_name_of_its_own() {
        let mut seen: Vec<(String, bool)> = Vec::new();
        for positions in FORMATIONS {
            assert!(positions.iter().all(|position| scout_position(position).is_some()), "{positions:?}");
            let name = formation_name(positions).unwrap();
            let lines: usize = name.split('-').map(|line| line.parse::<usize>().unwrap()).sum();
            assert_eq!(lines, 10, "{name}");
            let holding = positions.iter().filter(|&&position| position == "dm").count() == 2;
            assert!(!seen.contains(&(name.clone(), holding)), "{name} twice");
            seen.push((name, holding));
        }
    }

    #[test]
    fn formations_are_named_the_way_football_writes_them() {
        let names: Vec<String> = FORMATIONS.iter().map(|positions| formation_name(positions).unwrap()).collect();
        let expected = [
            "4-2-3-1",
            "4-2-3-1",
            "4-3-3",
            "4-4-2",
            "4-4-1-1",
            "4-1-4-1",
            "4-1-2-1-2",
            "4-3-1-2",
            "4-3-2-1",
            "4-2-4",
            "4-2-2-2",
            "3-5-2",
            "3-4-3",
            "3-4-2-1",
            "3-1-4-2",
            "5-3-2",
            "5-4-1",
        ];
        assert_eq!(names, expected);
        // Wing-backs on the holding line, with two holding midfielders and nobody ahead of them in the middle.
        let deep = ["gk", "dc", "dc", "dc", "wbr", "wbl", "dm", "dm", "amr", "aml", "st"];
        assert_eq!(formation_name(&deep).as_deref(), Some("3-4-3"));
        // Not an eleven.
        assert_eq!(formation_name(&deep[1..]), None);
        assert_eq!(formation_name(&["dc"; 11]), None);
    }

    /// A made-up player who plays `at` naturally, with every attribute at `level`.
    fn player(uid: u32, at: &str, level: u8) -> PlayerSummary {
        let mut ratings = [1u8; 15];
        ratings[crate::POSITIONS.iter().position(|&key| key == at).unwrap()] = 20;
        PlayerSummary {
            position_ratings: ratings,
            attributes: vec![level; attribute_keys(ATTRIBUTE_GROUPS).count()],
            ..PlayerSummary::test(uid, &format!("Player {uid}"))
        }
    }

    #[test]
    fn the_formation_with_places_for_the_best_players_comes_first() {
        // Two good strikers and no number ten or wide men: a 4-4-2 has a place for all eleven.
        let squad: Vec<PlayerSummary> = ["gk", "dr", "dc", "dc", "dl", "mr", "mc", "mc", "ml", "st", "st"]
            .iter()
            .enumerate()
            .map(|(i, at)| player(i as u32 + 1, at, 14))
            .collect();
        let players: Vec<&PlayerSummary> = squad.iter().collect();
        let own = ["gk", "dr", "dc", "dc", "dl", "dm", "mc", "mc", "amr", "aml", "st"];
        let found = formations_for(Some(&own), &players);
        assert_eq!(found.len(), FORMATIONS.len());
        assert_eq!((found[0].name.as_str(), found[0].average, found[0].second_average), ("4-4-2", 75.0, 0.0));
        assert!(found[0].players.iter().all(Option::is_some));
        // The tactic in use is among them, and marked.
        let current: Vec<&str> = found.iter().filter(|f| f.current).map(|f| f.name.as_str()).collect();
        assert_eq!(current, vec!["4-3-3"]);
        // Every one is in roles of his position.
        let striker = found[0].players[9].as_ref().unwrap();
        assert!(striker.in_possession.is_some() && striker.out_of_possession.is_some());
    }

    #[test]
    fn a_formation_of_ones_own_is_weighed_with_the_others() {
        let keeper = player(1, "gk", 14);
        let own = ["gk", "dc", "dc", "dc", "wbr", "wbl", "dm", "dm", "amr", "aml", "st"];
        let found = formations_for(Some(&own), &[&keeper]);
        assert_eq!(found.len(), FORMATIONS.len() + 1);
        assert_eq!(found.iter().filter(|f| f.current).count(), 1);
        // Without a tactic, only the common ones.
        assert_eq!(formations_for(None, &[&keeper]).len(), FORMATIONS.len());
    }
}
