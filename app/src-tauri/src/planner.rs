//! The Scouting tab beyond the advice: the elevens and the formations of the user's club, a transfer planned before it is
//! made, the wonderkids, who brings players up best, and what a player may become. All of it only reads the game, and
//! what it estimates is the editor's own (see `fmlibre_core`).

use std::collections::HashMap;

use fmlibre_core::{
    Character, ClubSummary, ClubTactic, FutureProfile, NationalIndex, Outlook, PlacePlan, PlanRequest, PlayerSummary,
    Prospect, SquadLimits, SquadPlan, TransferPlan, Unavailable, ValueModel, WonderkidRequest, Wonderkids, YEARS_AHEAD,
    YouthQuality, decides_growth, future_profile,
};
use serde::Serialize;
use tauri::{Manager, State};

use crate::{
    AppState, Connection, Entity, Failure, data_changed, not_connected, not_found, scouting_buyer, scouting_club,
};

/// The tactic the club's first team plays, read through the game's tactics manager.
fn played_tactic(connection: &Connection, club: &ClubSummary) -> Result<ClubTactic, Failure> {
    let tactic = connection.session.played_tactic(club, 0)?;
    tactic.ok_or_else(|| Failure::new("scouting.noTactic", "The game has no tactic for this team."))
}

/// What the club's league limits its squad to, as far as the editor counts it: none until the squad rules are read
/// (see `read_squad_limits`), and no limits for a league without any.
pub(crate) fn squad_limits(connection: &Connection, club: &ClubSummary) -> Option<SquadLimits> {
    let rules = connection.rules.as_ref()?;
    let league = rules.iter().find(|rules| Some(rules.competition.uid) == club.league_uid);
    Some(league.map(SquadLimits::of).unwrap_or_default())
}

/// What `squad_plan` answers: the club, the style of its first team's tactic, the elevens and the rest of the squad
/// for it, and the players left out as injured or banned.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SquadPlanAnswer {
    club: ClubSummary,
    style: Option<String>,
    #[serde(flatten)]
    plan: SquadPlan,
    left_out: Vec<Unavailable>,
}

/// The squad of the human manager's club for the tactic its first team plays: the best eleven and the second one, who
/// is left to rotate, everyone who can play a place in order of fit, and how the squad fits other formations. The
/// injured and the banned are left out unless `with_unavailable`. Fails with `scouting.noTactic` where the tactic
/// cannot be read.
#[tauri::command(async)]
pub(crate) fn squad_plan(state: State<'_, AppState>, with_unavailable: bool) -> Result<SquadPlanAnswer, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let club = scouting_club(connection)?;
    let tactic = played_tactic(connection, club)?;
    let squad = connection.session.eleven_squad(club, 0, &connection.players, with_unavailable)?;
    Ok(SquadPlanAnswer {
        club: club.clone(),
        style: tactic.style,
        plan: fmlibre_core::squad_plan(&tactic.slots, &squad.squad),
        left_out: squad.left_out,
    })
}

/// The human manager's club as a transfer is planned against it: its best eleven, the injured and the banned among
/// them, what it can still pay, and its squad against its league's limits, once those are read.
#[tauri::command(async)]
pub(crate) fn transfer_plan(state: State<'_, AppState>) -> Result<TransferPlan, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let club = scouting_club(connection)?;
    let tactic = played_tactic(connection, club)?;
    let squad = connection.session.eleven_squad(club, 0, &connection.players, true)?;
    let buyer = scouting_buyer(connection, club)?;
    let limits = squad_limits(connection, club);
    Ok(connection.session.transfer_plan(&tactic, &squad.squad, &buyer, limits.as_ref()))
}

/// The players to sign for one place of the tactic, each with what it would do to the eleven, to the budgets and to the
/// squad's limits, and who drops out for him.
#[tauri::command(async)]
pub(crate) fn place_plan(state: State<'_, AppState>, request: PlanRequest) -> Result<PlacePlan, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let club = scouting_club(connection)?;
    let tactic = played_tactic(connection, club)?;
    let squad = connection.session.eleven_squad(club, 0, &connection.players, true)?;
    let buyer = scouting_buyer(connection, club)?;
    let limits = squad_limits(connection, club);
    let (players, clubs, humans) = (&connection.players, &connection.clubs, &connection.human_clubs);
    Ok(connection.session.place_plan(
        &request,
        &tactic.slots,
        &squad.squad,
        &buyer,
        players,
        clubs,
        humans,
        limits.as_ref(),
    )?)
}

/// Reads the squad rules of the competitions, which a plan's limits come from, unless they are read already. Whether
/// they are read now: not on a build of the game nobody has checked them on. Beside the connection, as it is a pass over
/// the game's memory, which takes a second or two.
#[tauri::command]
pub(crate) async fn read_squad_limits(app: tauri::AppHandle) -> Result<bool, Failure> {
    tauri::async_runtime::spawn_blocking(move || -> Result<bool, Failure> {
        let state = app.state::<AppState>();
        state.read_beside(
            |connection| connection.rules.is_none().then_some(()),
            |session, ()| session.checked_squad_rules().ok(),
            |connection, found| connection.rules = Some(found),
        );
        let guard = state.lock()?;
        Ok(guard.as_ref().ok_or_else(not_connected)?.rules.is_some())
    })
    .await?
}

/// What `wonderkids` answers.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WonderkidsAnswer {
    club_uid: u32,
    /// Whether the career's development is recorded, which what a player gained is told from.
    recorded: bool,
    #[serde(flatten)]
    found: Wonderkids,
}

/// The young players with the most to come, for the human manager's club, each with what the editor expects of him.
#[tauri::command(async)]
pub(crate) fn wonderkids(state: State<'_, AppState>, request: WonderkidRequest) -> Result<WonderkidsAnswer, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let club = scouting_club(connection)?;
    let buyer = scouting_buyer(connection, club)?;
    let timeline = &connection.records.timeline;
    let (players, clubs, edited) = (&connection.players, &connection.clubs, growth_edited(connection));
    let found = connection.session.wonderkids(&request, &buyer, players, clubs, timeline, &edited);
    Ok(WonderkidsAnswer { club_uid: club.uid, recorded: !timeline.is_empty(), found })
}

/// The nations and the clubs by how good they are at bringing players up. No nations where this build's national teams
/// are not read.
#[tauri::command(async)]
pub(crate) fn youth_quality(state: State<'_, AppState>) -> Result<YouthQuality, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let club = scouting_club(connection)?;
    let none = NationalIndex::new(Vec::new());
    let nationals = connection.nationals.as_ref().unwrap_or(&none);
    Ok(connection.session.youth_quality(club, &connection.players, &connection.clubs, nationals))
}

/// When the editor last changed what decides the growth of each player it did so for, in milliseconds since 1970, as
/// far as the career's history goes: what he gained before says nothing of how he grows now.
pub(crate) fn growth_edited(connection: &Connection) -> HashMap<u32, u64> {
    let mut edited: HashMap<u32, u64> = HashMap::new();
    for logged in connection.log.iter().filter(|logged| logged.undone_at.is_none()) {
        let change = &logged.change;
        if change.entity == Entity::Player && decides_growth(&change.field) {
            let at = edited.entry(change.uid).or_default();
            *at = logged.at.max(*at);
        }
    }
    edited
}

/// The training facilities of the club with this UID, 1–20.
fn training_at(connection: &Connection, club: Option<u32>) -> Option<u8> {
    connection.session.training(connection.clubs.get(club?)?)
}

/// The player for the growth model, were he to train with facilities of `training` from now on, and his character.
/// Fails where the game changed him meanwhile.
fn prospect_of(
    connection: &Connection,
    player: &PlayerSummary,
    training: Option<u8>,
    edited: &HashMap<u32, u64>,
) -> Result<(Prospect, Character), Failure> {
    let session = &connection.session;
    let (age, character) = session.exact_age(player).zip(session.character(player)).ok_or_else(data_changed)?;
    let lately = session
        .game_date()
        .and_then(|today| connection.records.timeline.lately(&[player.uid], today, edited).remove(&player.uid));
    let there = training_at(connection, player.club_uid);
    Ok((Prospect::new(player, age, character, training).after(lately, there), character))
}

/// What the player `uid` may be in one to five years: his attributes and his value with little growth, as expected, and
/// with his potential reached. Counts on the training facilities of the club he is at.
#[tauri::command(async)]
pub(crate) fn player_future(state: State<'_, AppState>, uid: u32) -> Result<FutureProfile, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let player = connection.players.get(uid).ok_or_else(|| not_found(Entity::Player, uid))?;
    let training = training_at(connection, player.club_uid);
    let (prospect, _) = prospect_of(connection, player, training, &growth_edited(connection))?;
    let values = ValueModel::of(&connection.players, player.woman.unwrap_or(false));
    Ok(future_profile(player, &prospect, training, values.as_ref()))
}

/// One of the players `prospects` weighs against each other.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WeighedProspect {
    uid: u32,
    character: Character,
    outlook: Outlook,
    /// For each of the players asked for, in their order: how likely this one is to be the better of the two in five
    /// years, in percent; none against himself.
    better: Vec<Option<u8>>,
}

/// What the players `uids` may become, and how likely each is to be better than each other one in five years, were they
/// all to train at the human manager's club; at a typical one where he has none.
#[tauri::command(async)]
pub(crate) fn prospects(state: State<'_, AppState>, uids: Vec<u32>) -> Result<Vec<WeighedProspect>, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let training = training_at(connection, connection.human_clubs.first().copied());
    let edited = growth_edited(connection);
    let weighed: Vec<(u32, Character, Prospect)> = uids
        .into_iter()
        .map(|uid| {
            let player = connection.players.get(uid).ok_or_else(|| not_found(Entity::Player, uid))?;
            let (prospect, character) = prospect_of(connection, player, training, &edited)?;
            Ok((uid, character, prospect))
        })
        .collect::<Result<_, Failure>>()?;
    Ok(weighed
        .iter()
        .map(|&(uid, character, prospect)| WeighedProspect {
            uid,
            character,
            outlook: prospect.outlook(),
            better: weighed
                .iter()
                .map(|(other, _, against)| (*other != uid).then(|| prospect.better_than(against, YEARS_AHEAD)))
                .collect(),
        })
        .collect())
}
