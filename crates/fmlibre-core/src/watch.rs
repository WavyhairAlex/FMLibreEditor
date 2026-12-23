//! Watch lists: the players the user follows, in as many lists as they like, and the notices of what becomes of them as
//! the game's days go by: a contract with less than half a year left, a value that moved, ability gained, a new club;
//! and of the players the game has just made, above all those of the manager's own youth team.
//!
//! A list holds whom the user put in it, or keeps itself: the players the club has lent out, those whose contracts end
//! within a year, the youngsters of some club. What is kept from one check to the next is what was last told of each
//! player (see [`Followed`]), so that nothing is told twice. All of it is the editor's own: nothing here reads or
//! writes the game but [`Session::own_club`], which reads.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::clubs::ClubSummary;
use crate::date::FmDate;
use crate::players::{PlayerIndex, PlayerSummary};
use crate::scouting::{days_between, known_value};
use crate::session::Session;
use crate::squad::Loan;
use crate::timeline::Timeline;

/// The most lists a career has, players a list holds, and notices kept: past it the oldest notice goes.
pub const MOST_LISTS: usize = 50;
pub const MOST_WATCHED: usize = 500;
pub const MOST_NOTICES: usize = 200;

/// A contract with this many days left, or fewer, is told: half a year.
const ENDING_DAYS: i64 = 183;
/// A contract that ends within this many days is in the list that keeps those.
const LAST_YEAR_DAYS: i64 = 365;

/// How far a value must have moved from the one last told, in percent, and how much one of the two must be, pounds.
const VALUE_MOVED: i64 = 25;
const LEAST_VALUE: i32 = 100_000;

/// The points of current ability gained in how many days that are told, once in as many days.
const GREW: i32 = 5;
const GREW_DAYS: i64 = 91;

/// The oldest a club's youngsters are, and a player just made.
const YOUNG: u16 = 19;
/// The least potential of a player just made anywhere that is told; those of the club's own are told whatever theirs.
const TALENT: i16 = 160;

/// How many players a notice names; it counts them all.
const NAMED: usize = 20;

/// What fills a list by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "of")]
pub enum Keeps {
    /// The manager's club's players out on loan.
    Loans,
    /// Its players whose contracts end within a year.
    Contracts,
    /// The youngsters of the club with this UID, 19 or younger.
    Youth { club: u32 },
}

/// A player the user put in a list, with what he was then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Watched {
    pub uid: u32,
    /// For when the save no longer has him.
    pub name: String,
    pub added: Option<FmDate>,
    pub ability: u16,
    pub value: Option<i32>,
}

/// A list of players to watch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchList {
    pub id: u32,
    pub name: String,
    /// What fills it; none where the user does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keeps: Option<Keeps>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub players: Vec<Watched>,
}

/// What a notice tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoticeKind {
    /// Contracts with less than half a year left; the amount is the days.
    Contracts,
    /// Values up or down since they were last told; the amount is the percent.
    ValueUp,
    ValueDown,
    /// Ability gained in three months; the amount is the points.
    Grew,
    /// Players at another club than before, which `club` names.
    Moved,
    /// New players of the club's own youth team; the amount is their potential.
    Youth,
    /// New players anywhere with a high potential, the amount.
    Newgens,
}

/// A player of a notice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Told {
    pub uid: u32,
    pub name: String,
    pub amount: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub club: Option<String>,
}

/// Something that happened to the players of a list, or to several of them on the same day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub id: u32,
    pub date: FmDate,
    pub kind: NoticeKind,
    /// The list the players are in; none for players the game just made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<u32>,
    /// Whom it tells of, those with the most to tell first: at most [`NAMED`] of the `count`.
    pub players: Vec<Told>,
    pub count: usize,
    pub read: bool,
}

/// What was last told of a player in a list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Followed {
    /// The value a change is measured from: his when he was first looked at, then the last one told.
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<i32>,
    /// His club, 0 for none.
    #[serde(skip_serializing_if = "Option::is_none")]
    club: Option<u32>,
    /// The end of the contract that was told, and when it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    contract: Option<FmDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    contract_told: Option<FmDate>,
    /// When it was told what he gained.
    #[serde(skip_serializing_if = "Option::is_none")]
    grew: Option<FmDate>,
}

/// The lists of a career and the notices of their players: what the app keeps in a file for each career.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Watch {
    pub lists: Vec<WatchList>,
    /// The newest first.
    pub notices: Vec<Notice>,
    /// The last number given to a list or a notice.
    last_id: u32,
    followed: BTreeMap<u32, Followed>,
    /// The game's date of the last check.
    checked: Option<FmDate>,
    /// The last record of the career's development whose new players were told.
    made: Option<FmDate>,
}

/// The manager's club, and whom it has under contract.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnClub {
    pub uid: u32,
    pub women: bool,
    /// Its players, those it has lent out among them, and those alone.
    pub players: Vec<u32>,
    pub lent: Vec<u32>,
}

/// The save as a check finds it.
pub struct World<'a> {
    pub today: FmDate,
    players: HashMap<u32, &'a PlayerSummary>,
    pub timeline: &'a Timeline,
    pub club: Option<&'a OwnClub>,
    /// When the editor last changed what decides a player's growth (see [`Timeline::lately`]).
    edited: &'a HashMap<u32, u64>,
    /// Whether the players were read just now. The lists the app keeps follow a player's values as the days go by, but
    /// not his club and his contract: those are judged from a fresh reading alone.
    fresh: bool,
}

impl<'a> World<'a> {
    pub fn new(
        today: FmDate,
        players: impl IntoIterator<Item = &'a PlayerSummary>,
        timeline: &'a Timeline,
        club: Option<&'a OwnClub>,
        edited: &'a HashMap<u32, u64>,
        fresh: bool,
    ) -> Self {
        let players = players.into_iter().map(|player| (player.uid, player)).collect();
        Self { today, players, timeline, club, edited, fresh }
    }

    /// Whether the player is the manager's own, wherever he plays, or plays for the club.
    fn own(&self, player: &PlayerSummary) -> bool {
        self.club.is_some_and(|club| player.club_uid == Some(club.uid) || club.players.contains(&player.uid))
    }

    /// The days left of a player's contract; none without one.
    fn days_left(&self, player: &PlayerSummary) -> Option<i64> {
        player.contract_expires.map(|ends| days_between(self.today, ends)).filter(|&days| days >= 0)
    }

    /// What each of the players gained in current ability by himself over [`GREW_DAYS`], where a record is that old.
    fn gained(&self, uids: &[u32]) -> HashMap<u32, i32> {
        let now = |uid: u32| self.players.get(&uid).map(|player| i32::from(player.current_ability));
        self.timeline.grown(uids, self.today, GREW_DAYS, self.edited, now)
    }
}

/// A row of a list: the player as he is now, and what has changed since he was put in it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedRow {
    pub uid: u32,
    pub name: String,
    /// None where the save no longer has him.
    pub player: Option<PlayerSummary>,
    /// Whether he is the manager's own: nobody to sign.
    pub own: bool,
    pub added: Option<FmDate>,
    /// The ability gained and the percent his value moved since then; none in a list that keeps itself.
    pub gained: Option<i32>,
    pub value_change: Option<i64>,
    /// The ability gained in three months, where the records go back that far.
    pub gained_lately: Option<i32>,
    /// The days left of his contract.
    pub contract_days: Option<i64>,
}

/// How far `now` is from `then`, in percent.
fn moved(then: i32, now: i32) -> Option<i64> {
    (then > 0).then(|| (i64::from(now) - i64::from(then)) * 100 / i64::from(then))
}

impl WatchList {
    /// Whom it holds in `world`: whom the user put in it, in that order, or those it keeps, the most pressing first.
    fn members(&self, world: &World<'_>) -> Vec<u32> {
        let Some(keeps) = self.keeps else {
            return self.players.iter().map(|watched| watched.uid).collect();
        };
        let own = |uids: fn(&OwnClub) -> &Vec<u32>| -> Vec<&PlayerSummary> {
            let uids = world.club.map(uids).into_iter().flatten();
            uids.filter_map(|uid| world.players.get(uid).copied()).collect()
        };
        let mut held = match keeps {
            Keeps::Loans => own(|club| &club.lent),
            Keeps::Contracts => {
                let mut ending = own(|club| &club.players);
                ending.retain(|player| world.days_left(player).is_some_and(|days| days <= LAST_YEAR_DAYS));
                ending
            }
            Keeps::Youth { club } => {
                let of_club = |player: &&PlayerSummary| player.club_uid == Some(club);
                let young = |player: &&PlayerSummary| player.age.is_some_and(|age| age <= YOUNG);
                world.players.values().copied().filter(of_club).filter(young).collect()
            }
        };
        match keeps {
            Keeps::Contracts => held.sort_by_key(|player| (player.contract_expires, player.uid)),
            _ => held.sort_by_key(|player| (std::cmp::Reverse(player.potential_ability), player.uid)),
        }
        held.into_iter().take(MOST_WATCHED).map(|player| player.uid).collect()
    }
}

/// Those of one list a check has something to tell of, by what it is.
#[derive(Default)]
struct Found(Vec<(NoticeKind, Vec<Told>)>);

impl Found {
    fn add(&mut self, kind: NoticeKind, player: &PlayerSummary, amount: i64) {
        let club = if kind == NoticeKind::Moved { player.club.clone() } else { None };
        let told = Told { uid: player.uid, name: player.name.clone(), amount, club };
        match self.0.iter_mut().find(|(known, _)| *known == kind) {
            Some((_, players)) => players.push(told),
            None => self.0.push((kind, vec![told])),
        }
    }
}

impl Watch {
    fn next_id(&mut self) -> u32 {
        self.last_id += 1;
        self.last_id
    }

    /// A new list, after the others; none once there are [`MOST_LISTS`].
    pub fn create(&mut self, name: String, keeps: Option<Keeps>) -> Option<u32> {
        if self.lists.len() >= MOST_LISTS {
            return None;
        }
        let id = self.next_id();
        self.lists.push(WatchList { id, name, keeps, players: Vec::new() });
        Some(id)
    }

    pub fn list(&self, id: u32) -> Option<&WatchList> {
        self.lists.iter().find(|list| list.id == id)
    }

    pub fn list_mut(&mut self, id: u32) -> Option<&mut WatchList> {
        self.lists.iter_mut().find(|list| list.id == id)
    }

    /// Takes the list out, and its notices with it. Whether there was one.
    pub fn delete(&mut self, id: u32) -> bool {
        let before = self.lists.len();
        self.lists.retain(|list| list.id != id);
        self.notices.retain(|notice| notice.list != Some(id));
        self.lists.len() < before
    }

    /// Puts `players` in the list `id`, one that does not keep itself, as they are on `today`; those in it already
    /// stay as they are. How many were put in, up to [`MOST_WATCHED`]; none where there is no such list.
    pub fn add<'a>(
        &mut self,
        id: u32,
        players: impl IntoIterator<Item = &'a PlayerSummary>,
        today: Option<FmDate>,
    ) -> Option<usize> {
        let list = self.list_mut(id).filter(|list| list.keeps.is_none())?;
        let before = list.players.len();
        for player in players {
            if list.players.len() < MOST_WATCHED && !list.players.iter().any(|watched| watched.uid == player.uid) {
                list.players.push(Watched {
                    uid: player.uid,
                    name: player.name.clone(),
                    added: today,
                    ability: player.current_ability,
                    value: known_value(player.transfer_value),
                });
            }
        }
        Some(list.players.len() - before)
    }

    /// Takes players out of the list `id`. How many there were.
    pub fn remove(&mut self, id: u32, uids: &[u32]) -> usize {
        self.list_mut(id).map_or(0, |list| {
            let before = list.players.len();
            list.players.retain(|watched| !uids.contains(&watched.uid));
            before - list.players.len()
        })
    }

    /// The lists the user filled that hold the player.
    pub fn holding(&self, uid: u32) -> Vec<u32> {
        let holds = |list: &&WatchList| list.players.iter().any(|watched| watched.uid == uid);
        self.lists.iter().filter(holds).map(|list| list.id).collect()
    }

    /// Takes over the lists of `other`, after its own; their notices are told anew.
    pub fn take_lists(&mut self, other: Watch) {
        for list in other.lists {
            let id = self.next_id();
            self.lists.push(WatchList { id, ..list });
        }
    }

    pub fn unread(&self) -> usize {
        self.notices.iter().filter(|notice| !notice.read).count()
    }

    /// How many players each list holds, in their order.
    pub fn counts(&self, world: &World<'_>) -> Vec<usize> {
        self.lists.iter().map(|list| list.members(world).len()).collect()
    }

    /// The players of the list `id` as they are now.
    pub fn rows(&self, id: u32, world: &World<'_>) -> Option<Vec<WatchedRow>> {
        let list = self.list(id)?;
        let members = list.members(world);
        let lately = world.gained(&members);
        let watched: HashMap<u32, &Watched> = list.players.iter().map(|watched| (watched.uid, watched)).collect();
        let row = |uid: u32| {
            let player = world.players.get(&uid).copied();
            let then = watched.get(&uid).copied();
            let value = player.and_then(|player| known_value(player.transfer_value));
            let name = player.map(|player| &player.name).or(then.map(|then| &then.name));
            WatchedRow {
                uid,
                name: name.cloned().unwrap_or_default(),
                added: then.and_then(|then| then.added),
                gained: player.zip(then).map(|(now, then)| i32::from(now.current_ability) - i32::from(then.ability)),
                value_change: then.and_then(|then| then.value).zip(value).and_then(|(then, now)| moved(then, now)),
                gained_lately: lately.get(&uid).copied(),
                contract_days: player.and_then(|player| world.days_left(player)),
                own: player.is_some_and(|player| world.own(player)),
                player: player.cloned(),
            }
        };
        Some(members.into_iter().map(row).collect())
    }

    /// Looks at the players of every list and at those just made, and tells what is new since the last check. How many
    /// notices that made. The first look at a player tells nothing of his value or his club: it is what later ones are
    /// told from.
    pub fn check(&mut self, world: &World<'_>) -> usize {
        let today = world.today;
        if self.checked.is_some_and(|checked| today < checked) {
            self.go_back(today);
        }
        let made = self.new_players(world);
        let mut told: Vec<(Option<u32>, Found)> = vec![(None, made)];

        // A player in several lists is told of for the first of them, those the user filled before the others.
        let mut members: Vec<(u32, bool, Vec<u32>)> =
            self.lists.iter().map(|list| (list.id, list.keeps.is_none(), list.members(world))).collect();
        members.sort_by_key(|&(_, chosen, _)| !chosen);
        let all: BTreeSet<u32> = members.iter().flat_map(|(.., uids)| uids.iter().copied()).collect();
        let gained = world.gained(&all.iter().copied().collect::<Vec<_>>());
        // The lists do not have the players the game made since they were read: they are not forgotten for that.
        if world.fresh {
            self.followed.retain(|uid, _| all.contains(uid));
        }
        let mut looked_at = BTreeSet::new();
        for (list, chosen, uids) in members {
            let mut found = Found::default();
            for uid in uids {
                let Some(player) = world.players.get(&uid).copied().filter(|_| looked_at.insert(uid)) else {
                    continue;
                };
                let judged = world.fresh || !self.followed.contains_key(&uid);
                let known = self.followed.entry(uid).or_default();
                if judged
                    && let Some(days) = world.days_left(player).filter(|&days| days <= ENDING_DAYS)
                    && known.contract != player.contract_expires
                {
                    known.contract = player.contract_expires;
                    known.contract_told = Some(today);
                    found.add(NoticeKind::Contracts, player, days);
                }
                if let Some(value) = known_value(player.transfer_value) {
                    let then = *known.value.get_or_insert(value);
                    let change = moved(then, value).unwrap_or(0);
                    if change.abs() >= VALUE_MOVED && then.max(value) >= LEAST_VALUE {
                        known.value = Some(value);
                        let kind = if change > 0 { NoticeKind::ValueUp } else { NoticeKind::ValueDown };
                        found.add(kind, player, change.abs());
                    }
                }
                let lately = known.grew.is_some_and(|told| days_between(told, today) < GREW_DAYS);
                if let Some(&points) = gained.get(&uid).filter(|&&points| points >= GREW && !lately) {
                    known.grew = Some(today);
                    found.add(NoticeKind::Grew, player, i64::from(points));
                }
                // A player lent out goes and comes back; one the user chose is told of when he moves.
                let club = player.club_uid.unwrap_or(0);
                if judged && known.club.replace(club).is_some_and(|before| before != club) && chosen {
                    found.add(NoticeKind::Moved, player, 0);
                }
            }
            told.push((Some(list), found));
        }
        self.checked = Some(today);

        let mut new = Vec::new();
        for (list, found) in told {
            for (kind, mut players) in found.0 {
                // The contract that ends first; the most of anything else.
                let first = |told: &Told| if kind == NoticeKind::Contracts { told.amount } else { -told.amount };
                players.sort_by_key(|told| (first(told), told.uid));
                let count = players.len();
                players.truncate(NAMED);
                new.push(Notice { id: self.next_id(), date: today, kind, list, players, count, read: false });
            }
        }
        let count = new.len();
        self.notices.splice(0..0, new);
        self.notices.truncate(MOST_NOTICES);
        count
    }

    /// The players who came into the save since they were last told, as the development records have it: those of the
    /// club's own youth, and the most talented of the others. Nothing the first time, which only marks the day.
    fn new_players(&mut self, world: &World<'_>) -> Found {
        let mut found = Found::default();
        let Some(last) = world.timeline.last_date() else {
            return found;
        };
        let Some(told) = self.made.replace(last).filter(|&told| told < last) else {
            return found;
        };
        let club = world.club;
        let women = club.is_some_and(|club| club.women);
        for player in world.players.values().copied() {
            let own = club.is_some_and(|club| player.club_uid == Some(club.uid));
            if player.made_by_game != Some(false)
                && player.age.is_some_and(|age| age <= YOUNG)
                && player.woman.unwrap_or(false) == women
                && (own || player.potential_ability >= TALENT)
                && world.timeline.arrived(player.uid).is_some_and(|came| came > told)
            {
                let kind = if own { NoticeKind::Youth } else { NoticeKind::Newgens };
                found.add(kind, player, i64::from(player.potential_ability));
            }
        }
        found
    }

    /// The game has gone back to a save of an earlier day: what was told of the days after it never was, and values and
    /// clubs are followed anew from there.
    fn go_back(&mut self, today: FmDate) {
        self.notices.retain(|notice| notice.date <= today);
        self.made = self.made.map(|made| made.min(today));
        for known in self.followed.values_mut() {
            let told = known.contract_told.is_some_and(|told| told <= today);
            *known = if told {
                Followed { contract: known.contract, contract_told: known.contract_told, ..Followed::default() }
            } else {
                Followed::default()
            };
        }
    }

    /// Marks the notices as read, or only those of `ids`.
    pub fn mark_read(&mut self, ids: Option<&[u32]>) {
        let chosen = |notice: &&mut Notice| ids.is_none_or(|ids| ids.contains(&notice.id));
        self.notices.iter_mut().filter(chosen).for_each(|notice| notice.read = true);
    }
}

impl Session {
    /// The players `club` has under contract, those lent out among them, as its teams list them now.
    pub fn own_club(&self, club: &ClubSummary, players: &PlayerIndex) -> Option<OwnClub> {
        let teams = self.club_teams(club, players).ok()?;
        let mut own = OwnClub { uid: club.uid, women: club.women, ..OwnClub::default() };
        let mut seen = BTreeSet::new();
        for member in teams.iter().flat_map(|team| &team.players) {
            if member.loan != Some(Loan::In) && seen.insert(member.uid) {
                own.players.push(member.uid);
                if member.loan == Some(Loan::Out) {
                    own.lent.push(member.uid);
                }
            }
        }
        Some(own)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::timeline_values;

    fn date(year: u16, month: u8, day: u8) -> FmDate {
        FmDate { year, month, day }
    }

    /// A player at the club 7, 18 years old, with an ability of 100, a value of a million and a contract for years.
    fn player(uid: u32, name: &str) -> PlayerSummary {
        let mut player = PlayerSummary::test(uid, name);
        (player.club_uid, player.club, player.age) = (Some(7), Some("Lisbon".to_owned()), Some(18));
        (player.current_ability, player.potential_ability) = (100, 150);
        (player.transfer_value, player.contract_expires) = (Some(1_000_000), Some(date(2040, 6, 30)));
        (player.woman, player.made_by_game) = (Some(false), Some(true));
        player
    }

    /// A save the days of which pass: its players, its records and the watch lists of it.
    struct Save {
        players: Vec<PlayerSummary>,
        timeline: Timeline,
        own: OwnClub,
        watch: Watch,
        edited: HashMap<u32, u64>,
    }

    impl Save {
        fn new(players: Vec<PlayerSummary>) -> Self {
            let own = OwnClub { uid: 7, players: players.iter().map(|p| p.uid).collect(), ..OwnClub::default() };
            Self { players, timeline: Timeline::new(), own, watch: Watch::default(), edited: HashMap::new() }
        }

        /// The game is on `today`: the players are recorded, and the lists checked. The notices that made.
        fn on(&mut self, today: FmDate) -> Vec<Notice> {
            let values = self.players.iter().map(|player| (player.uid, timeline_values(player, None)));
            self.timeline.record(today, 0, values);
            let world = World::new(today, &self.players, &self.timeline, Some(&self.own), &self.edited, true);
            let count = self.watch.check(&world);
            self.watch.notices[..count].to_vec()
        }

        fn rows(&self, list: u32, today: FmDate) -> Vec<WatchedRow> {
            let world = World::new(today, &self.players, &self.timeline, Some(&self.own), &self.edited, true);
            self.watch.rows(list, &world).expect("the list")
        }
    }

    /// What a notice tells, how many it counts, and the players it names with their amounts.
    type InShort = (NoticeKind, usize, Vec<(u32, i64)>);

    fn told(notices: &[Notice]) -> Vec<InShort> {
        let players = |notice: &Notice| notice.players.iter().map(|told| (told.uid, told.amount)).collect();
        notices.iter().map(|notice| (notice.kind, notice.count, players(notice))).collect()
    }

    #[test]
    fn contracts_are_told_once_when_half_a_year_is_left() {
        let mut save = Save::new(vec![player(1, "A"), player(2, "B"), player(3, "C"), player(4, "D")]);
        save.players[0].contract_expires = Some(date(2030, 6, 30));
        save.players[1].contract_expires = Some(date(2030, 5, 31));
        // One who is in no list is not told of.
        save.players[3].contract_expires = Some(date(2030, 5, 31));
        let list = save.watch.create("Targets".to_owned(), None).unwrap();
        assert_eq!(save.watch.add(list, &save.players[..3], Some(date(2029, 11, 1))), Some(3));
        assert_eq!(save.on(date(2029, 11, 1)), []);
        // The one with the fewest days left first.
        let notices = save.on(date(2030, 1, 5));
        assert_eq!(told(&notices), [(NoticeKind::Contracts, 2, vec![(2, 146), (1, 176)])]);
        assert_eq!((notices[0].list, notices[0].date, notices[0].read), (Some(list), date(2030, 1, 5), false));
        assert_eq!(save.on(date(2030, 2, 5)), []);
        // A new contract that runs out in its turn is told again.
        save.players[0].contract_expires = Some(date(2031, 6, 30));
        assert_eq!(save.on(date(2030, 6, 5)), []);
        assert_eq!(told(&save.on(date(2031, 2, 1))), [(NoticeKind::Contracts, 1, vec![(1, 149)])]);
        assert_eq!(save.watch.unread(), 2);
        save.watch.mark_read(None);
        assert_eq!(save.watch.unread(), 0);
    }

    #[test]
    fn values_are_told_from_the_last_one_told() {
        let mut save = Save::new(vec![player(1, "A"), player(2, "B")]);
        save.players[1].transfer_value = Some(20_000);
        let list = save.watch.create("Stars".to_owned(), None).unwrap();
        save.watch.add(list, &save.players, None);
        assert_eq!(save.on(date(2030, 1, 1)), []);
        save.players[0].transfer_value = Some(800_000);
        // Small change is no news, a fifth less is not enough.
        save.players[1].transfer_value = Some(5_000);
        assert_eq!(save.on(date(2030, 1, 8)), []);
        save.players[0].transfer_value = Some(720_000);
        assert_eq!(told(&save.on(date(2030, 1, 15))), [(NoticeKind::ValueDown, 1, vec![(1, 28)])]);
        assert_eq!(save.on(date(2030, 1, 22)), []);
        save.players[0].transfer_value = Some(1_440_000);
        assert_eq!(told(&save.on(date(2030, 1, 29))), [(NoticeKind::ValueUp, 1, vec![(1, 100)])]);
        // The row tells it from the day he was put in the list.
        assert_eq!(save.rows(list, date(2030, 1, 29))[0].value_change, Some(44));
    }

    #[test]
    fn what_players_on_loan_gained_is_told_every_three_months_at_most() {
        let mut save = Save::new(vec![player(1, "A"), player(2, "B")]);
        save.own.lent = vec![1];
        let list = save.watch.create("On loan".to_owned(), Some(Keeps::Loans)).unwrap();
        assert_eq!(save.on(date(2030, 1, 1)), []);
        (save.players[0].current_ability, save.players[1].current_ability) = (108, 120);
        assert_eq!(save.on(date(2030, 2, 15)), []);
        assert_eq!(told(&save.on(date(2030, 4, 2))), [(NoticeKind::Grew, 1, vec![(1, 8)])]);
        save.players[0].current_ability = 116;
        assert_eq!(save.on(date(2030, 5, 20)), []);
        assert_eq!(save.rows(list, date(2030, 5, 20))[0].gained_lately, Some(8));
        // He goes to another club for his loan: that is no news of a player lent out.
        save.players[0].club_uid = Some(9);
        assert_eq!(told(&save.on(date(2030, 7, 3))), [(NoticeKind::Grew, 1, vec![(1, 8)])]);
        // Unless the user follows him in a list of theirs too, wherever it stands.
        let chosen = save.watch.create("Future stars".to_owned(), None).unwrap();
        save.watch.add(chosen, &save.players[..1], None);
        save.players[0].club_uid = Some(11);
        let notices = save.on(date(2030, 7, 10));
        assert_eq!(told(&notices), [(NoticeKind::Moved, 1, vec![(1, 0)])]);
        assert_eq!(notices[0].list, Some(chosen));
    }

    #[test]
    fn a_chosen_player_who_moves_is_told() {
        let mut save = Save::new(vec![player(1, "A")]);
        let list = save.watch.create("Targets".to_owned(), None).unwrap();
        save.watch.add(list, &save.players, None);
        assert_eq!(save.on(date(2030, 1, 1)), []);
        (save.players[0].club_uid, save.players[0].club) = (Some(9), Some("Porto".to_owned()));
        let notices = save.on(date(2030, 1, 8));
        assert_eq!(told(&notices), [(NoticeKind::Moved, 1, vec![(1, 0)])]);
        assert_eq!(notices[0].players[0].club.as_deref(), Some("Porto"));
        // Without a club, and taken out of the list: nothing is followed any more.
        save.players[0].club_uid = None;
        assert_eq!(save.on(date(2030, 1, 15)).len(), 1);
        assert_eq!((save.watch.remove(list, &[1]), save.watch.remove(list, &[1])), (1, 0));
        assert_eq!(save.on(date(2030, 1, 22)), []);
        assert!(save.watch.followed.is_empty());
    }

    #[test]
    fn clubs_and_contracts_are_judged_from_a_fresh_reading_alone() {
        let mut save = Save::new(vec![player(1, "A")]);
        save.players[0].contract_expires = Some(date(2030, 5, 31));
        let stale = save.players.clone();
        let list = save.watch.create("Targets".to_owned(), None).unwrap();
        save.watch.add(list, &save.players, None);
        assert_eq!(save.on(date(2030, 1, 1)).len(), 1);
        // He moves, and signs for years there; the lists the app keeps still have him where he was.
        (save.players[0].club_uid, save.players[0].contract_expires) = (Some(9), Some(date(2034, 6, 30)));
        assert_eq!(told(&save.on(date(2030, 1, 8))), [(NoticeKind::Moved, 1, vec![(1, 0)])]);
        let edited = HashMap::new();
        let world = World::new(date(2030, 1, 9), &stale, &save.timeline, Some(&save.own), &edited, false);
        assert_eq!(save.watch.check(&world), 0);
        assert_eq!(save.on(date(2030, 1, 15)), []);
    }

    #[test]
    fn what_the_editor_gave_a_player_is_not_told_as_growth() {
        let mut save = Save::new(vec![player(1, "A"), player(2, "B")]);
        let list = save.watch.create("Stars".to_owned(), None).unwrap();
        save.watch.add(list, &save.players, None);
        assert_eq!(save.on(date(2030, 1, 1)), []);
        (save.players[0].current_ability, save.players[1].current_ability) = (150, 107);
        save.edited.insert(1, 5);
        assert_eq!(told(&save.on(date(2030, 4, 2))), [(NoticeKind::Grew, 1, vec![(2, 7)])]);
        assert_eq!(save.rows(list, date(2030, 4, 2))[0].gained_lately, None);
    }

    #[test]
    fn new_players_are_told_the_clubs_own_apart() {
        let mut save = Save::new(vec![player(1, "A")]);
        assert_eq!(save.on(date(2030, 1, 1)), []);
        // An intake: two of the club's own, a talent elsewhere, and others nobody needs to hear of.
        for (uid, club, potential) in [(10, 7, 120), (11, 7, 176), (12, 9, 181), (13, 9, 120)] {
            let mut new = player(uid, "N");
            (new.club_uid, new.age, new.potential_ability) = (Some(club), Some(15), potential);
            save.players.push(new);
        }
        // One of the database's, just put in the save, and a woman.
        let (mut real, mut woman) = (player(14, "R"), player(15, "W"));
        (real.made_by_game, real.potential_ability) = (Some(false), 180);
        (woman.woman, woman.potential_ability) = (Some(true), 180);
        save.players.extend([real, woman]);
        let notices = save.on(date(2030, 3, 12));
        let mut found = told(&notices);
        found.sort_by_key(|(kind, ..)| *kind as u8);
        assert_eq!(
            found,
            [(NoticeKind::Youth, 2, vec![(11, 176), (10, 120)]), (NoticeKind::Newgens, 1, vec![(12, 181)])]
        );
        assert!(notices.iter().all(|notice| notice.list.is_none()));
        assert_eq!(save.on(date(2030, 3, 19)), []);
    }

    #[test]
    fn an_older_save_takes_back_what_was_told_after_it() {
        let mut save = Save::new(vec![player(1, "A")]);
        let list = save.watch.create("Stars".to_owned(), None).unwrap();
        save.watch.add(list, &save.players, None);
        save.on(date(2030, 1, 1));
        save.players[0].transfer_value = Some(2_000_000);
        save.players[0].contract_expires = Some(date(2030, 6, 30));
        assert_eq!(save.on(date(2030, 2, 1)).len(), 2);
        // Back in January, with the value he had then: that is no news, and the contract is told again, once.
        save.players[0].transfer_value = Some(1_000_000);
        assert_eq!(told(&save.on(date(2030, 1, 8))), [(NoticeKind::Contracts, 1, vec![(1, 173)])]);
        assert_eq!((save.watch.notices.len(), save.on(date(2030, 1, 9)).len()), (1, 0));
        save.players[0].transfer_value = Some(2_000_000);
        assert_eq!(told(&save.on(date(2030, 1, 15))), [(NoticeKind::ValueUp, 1, vec![(1, 100)])]);
    }

    #[test]
    fn lists_that_keep_themselves_hold_whom_they_are_for() {
        let mut save = Save::new(vec![player(1, "A"), player(2, "B"), player(3, "C"), player(4, "D")]);
        save.players[1].contract_expires = Some(date(2030, 6, 30));
        save.players[2].contract_expires = Some(date(2030, 3, 31));
        (save.players[3].club_uid, save.players[3].potential_ability) = (Some(9), 170);
        save.own.players = vec![1, 2, 3];
        save.own.lent = vec![3];
        let contracts = save.watch.create("Ending".to_owned(), Some(Keeps::Contracts)).unwrap();
        let loans = save.watch.create("Loans".to_owned(), Some(Keeps::Loans)).unwrap();
        let rivals = save.watch.create("Rivals".to_owned(), Some(Keeps::Youth { club: 9 })).unwrap();
        let today = date(2030, 1, 1);
        let uids = |list: u32| save.rows(list, today).iter().map(|row| row.uid).collect::<Vec<_>>();
        assert_eq!((uids(contracts), uids(loans), uids(rivals)), (vec![3, 2], vec![3], vec![4]));
        assert_eq!(save.rows(contracts, today)[0].contract_days, Some(89));
        let world = World::new(today, &save.players, &save.timeline, Some(&save.own), &save.edited, true);
        assert_eq!(save.watch.counts(&world), [2, 1, 1]);
        // Nobody is put in by hand.
        assert_eq!(save.watch.add(loans, &save.players, None), None);
        // A player in two lists is told of once, for the first of them.
        let notices = save.on(today);
        assert_eq!(told(&notices), [(NoticeKind::Contracts, 2, vec![(3, 89), (2, 180)])]);
        assert_eq!(notices[0].list, Some(contracts));
        assert!(save.watch.delete(contracts) && !save.watch.delete(contracts));
        assert_eq!(save.watch.notices, []);
    }

    #[test]
    fn lists_are_kept_as_they_were_written() {
        let mut save = Save::new(vec![player(1, "A"), player(2, "B")]);
        let list = save.watch.create("Stars".to_owned(), None).unwrap();
        assert_eq!(save.watch.add(list, &save.players, Some(date(2030, 1, 1))), Some(2));
        assert_eq!(save.watch.add(list, &save.players, Some(date(2030, 1, 2))), Some(0));
        save.watch.create("Loans".to_owned(), Some(Keeps::Youth { club: 9 })).unwrap();
        save.on(date(2030, 1, 1));
        save.players[0].transfer_value = Some(3_000_000);
        save.on(date(2030, 1, 8));
        let written = serde_json::to_string(&save.watch).unwrap();
        assert_eq!(serde_json::from_str::<Watch>(&written).unwrap(), save.watch);
        assert_eq!((save.watch.holding(1), save.watch.holding(5)), (vec![list], vec![]));
        // A player the save no longer has stays in the list, by his name.
        save.players.remove(0);
        let rows = save.rows(list, date(2030, 1, 8));
        assert_eq!((rows[0].name.as_str(), rows[0].player.is_none(), rows[0].gained), ("A", true, None));
        assert_eq!((rows[1].name.as_str(), rows[1].gained), ("B", Some(0)));
        // Past the most there may be, no list is made.
        while save.watch.lists.len() < MOST_LISTS {
            save.watch.create("L".to_owned(), None).unwrap();
        }
        assert_eq!(save.watch.create("One more".to_owned(), None), None);
    }
}
