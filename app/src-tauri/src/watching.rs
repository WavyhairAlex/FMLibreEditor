//! The watch lists of a career and the notices of the players in them (see `fmlibre_core::Watch`): a file for each
//! career in the app's data folder, named as its history is, and the commands the window keeps them with. The lists are
//! looked at when the app reads the game, when the user changes one, and with every record of the players' development,
//! as the game's days go by.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use fmlibre_core::{FmDate, Keeps, Notice, PlayerSummary, Watch, WatchedRow, World};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::careers::clean_name;
use crate::planner::growth_edited;
use crate::{AppState, Connection, Entity, Failure, history_file_name, not_connected, not_found};

/// The folder in the app's data folder that keeps the watch lists of each career.
pub(crate) const WATCH_FOLDER: &str = "watch";

/// The name of the file of the watch lists of the career `save`.
pub(crate) fn watch_file_name(save: &str) -> String {
    history_file_name(save).replace(".jsonl", ".json")
}

/// The watch lists of the career the game has loaded, and the file they are kept in.
#[derive(Default)]
pub(crate) struct WatchFile {
    /// None without a data folder or a known career: then lists cannot be made, as they would be lost.
    path: Option<PathBuf>,
    watch: Watch,
    /// How often they changed since the app read them: the window asks for them again when this has moved on.
    revision: u32,
    /// Whether the file is behind the lists, as it could not be written.
    unsaved: bool,
}

/// The lists the file at `path` holds: none where there is no file. One whose content does not read is set aside under
/// another name, for the user to have, and the lists begin anew.
fn read_watch(path: &Path) -> std::io::Result<Watch> {
    // Another program may hold the file for a moment.
    let mut read = std::fs::read(path);
    for _ in 0..5 {
        if !read.as_ref().is_err_and(|err| err.kind() != ErrorKind::NotFound) {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
        read = std::fs::read(path);
    }
    let bytes = match read {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Watch::default()),
        Err(err) => return Err(err),
    };
    if let Ok(watch) = serde_json::from_slice(&bytes) {
        return Ok(watch);
    }
    let aside = (1..).map(|n| path.with_extension(format!("unreadable-{n}.json"))).find(|aside| !aside.exists());
    std::fs::rename(path, aside.unwrap_or_else(|| path.with_extension("unreadable.json")))?;
    Ok(Watch::default())
}

impl WatchFile {
    /// The lists of the career `save` in `folder`. Where its file is there but cannot be read, none can be kept either:
    /// the file is left as it is.
    pub(crate) fn open(folder: Option<&Path>, save: Option<&str>) -> Self {
        let path = folder.zip(save).map(|(folder, save)| folder.join(watch_file_name(save)));
        let read = path.as_deref().map(read_watch).transpose();
        let (path, watch) = read.map_or((None, None), |watch| (path, watch));
        Self { path, watch: watch.unwrap_or_default(), revision: 0, unsaved: false }
    }

    /// Whether there is a file to keep the lists in.
    pub(crate) fn is_kept(&self) -> bool {
        self.path.is_some()
    }

    /// Makes the lists of the earlier career in the file `from` this career's, before those made in this one already.
    pub(crate) fn continue_from(&mut self, from: &Path) -> std::io::Result<()> {
        if self.path.is_none() || !from.exists() {
            return Ok(());
        }
        let mut watch = read_watch(from)?;
        watch.take_lists(self.watch.clone());
        self.keep(watch)?;
        if from.exists() { std::fs::remove_file(from) } else { Ok(()) }
    }

    /// Writes the lists whole to their file, through one beside it, so that a write cut short never leaves half a file.
    fn write(&self, watch: &Watch) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let part = path.with_extension("json.part");
        std::fs::write(&part, serde_json::to_vec(watch)?)?;
        std::fs::rename(&part, path)
    }

    /// Keeps `changed` in place of the lists, unless it is the same. Where it cannot be written the lists stay as they
    /// were.
    fn keep(&mut self, changed: Watch) -> std::io::Result<()> {
        if changed == self.watch && !self.unsaved {
            return Ok(());
        }
        self.write(&changed)?;
        self.unsaved = false;
        if changed != self.watch {
            self.watch = changed;
            self.revision += 1;
        }
        Ok(())
    }

    /// Keeps what a check found, in the app alone where it cannot be written: the next change writes it too.
    fn keep_found(&mut self, found: Watch) {
        if self.keep(found.clone()).is_err() && found != self.watch {
            self.watch = found;
            self.revision += 1;
            self.unsaved = true;
        }
    }
}

/// A list as the window's column of lists shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListView {
    id: u32,
    name: String,
    keeps: Option<Keeps>,
    /// The name of the club whose youngsters it keeps.
    club: Option<String>,
    count: usize,
    /// Whom the user put in it, by UID; nobody in a list that keeps itself.
    uids: Vec<u32>,
}

/// The watch lists of the career and its notices.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WatchView {
    lists: Vec<ListView>,
    notices: Vec<Notice>,
    unread: usize,
    revision: u32,
    /// Whether lists can be kept: not in a save with no human manager.
    kept: bool,
}

/// What the window asks for every little while: how many notices are not read, and whether the lists have changed.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WatchNews {
    unread: usize,
    revision: u32,
}

impl Connection {
    /// Calls `look` with the save as it is on the game's date: the players as `players` read them just now, or as the
    /// lists have them; `fresh` as in `World`. Nothing where the game's date is not known.
    fn with_world<T>(
        &self,
        players: Option<&[PlayerSummary]>,
        fresh: bool,
        look: impl FnOnce(&World<'_>) -> T,
    ) -> Option<T> {
        let today = self.session.game_date()?;
        let club = self.human_clubs.first().and_then(|&uid| self.clubs.get(uid));
        let own = club.and_then(|club| self.session.own_club(club, &self.players));
        let (timeline, edited) = (&self.records.timeline, growth_edited(self));
        let world = match players {
            Some(read) => World::new(today, read, timeline, own.as_ref(), &edited, fresh),
            None => World::new(today, self.players.iter(), timeline, own.as_ref(), &edited, fresh),
        };
        Some(look(&world))
    }

    /// Looks for news of the players in the watch lists and of the players the game has just made (see
    /// `fmlibre_core::Watch::check`), from `players` as read just now, or from the lists the
    /// app has just read. Not while a boost holds, nor on
    /// a build whose players do not check out: nothing is recorded then either (see `take_record`). A file that cannot
    /// be written is written with the next change.
    pub(crate) fn check_watch(&mut self, players: Option<&[PlayerSummary]>) {
        self.look_for_news(players, true);
    }

    /// The same, from lists that are not `fresh` (see `World`) where they were read a while ago.
    pub(crate) fn look_for_news(&mut self, players: Option<&[PlayerSummary]>, fresh: bool) {
        if !self.records_players() || self.frozen.boosts.values().any(|boost| boost.active) {
            return;
        }
        let mut watch = self.watch.watch.clone();
        if self.with_world(players, fresh, |world| watch.check(world)).is_some() {
            self.watch.keep_found(watch);
        }
    }

    fn watch_view(&self) -> WatchView {
        let watch = &self.watch.watch;
        let counts = self.with_world(None, false, |world| watch.counts(world));
        let lists = watch.lists.iter().enumerate().map(|(i, list)| ListView {
            id: list.id,
            name: list.name.clone(),
            keeps: list.keeps,
            club: match list.keeps {
                Some(Keeps::Youth { club }) => self.clubs.get(club).map(|club| club.name.clone()),
                _ => None,
            },
            count: counts.as_ref().map_or(list.players.len(), |counts| counts[i]),
            uids: list.players.iter().map(|watched| watched.uid).collect(),
        });
        WatchView {
            lists: lists.collect(),
            notices: watch.notices.clone(),
            unread: watch.unread(),
            revision: self.watch.revision,
            kept: self.watch.is_kept(),
        }
    }

    /// Changes the lists with `change` and looks at them again, so that what is to be told of a new list or player is
    /// told at once.
    fn change_watch(
        &mut self,
        change: impl FnOnce(&Connection, &mut Watch) -> Result<(), Failure>,
    ) -> Result<WatchView, Failure> {
        if !self.watch.is_kept() {
            return Err(Failure::new("career.none", "This save has no human manager."));
        }
        let mut watch = self.watch.watch.clone();
        change(self, &mut watch)?;
        self.watch.keep(watch).map_err(|err| Failure::new("watch.files", err.to_string()))?;
        self.look_for_news(None, false);
        Ok(self.watch_view())
    }
}

/// No list with that number: it was deleted meanwhile, or never was.
fn no_list(list: u32) -> Failure {
    Failure::new("watch.noList", format!("There is no watch list {list}."))
}

/// The app keeps no more lists, or no more players in one.
fn full() -> Failure {
    Failure::new("watch.full", "That is as many lists, or players in a list, as the app keeps.")
}

/// Puts all of `players` in the list, or fails where it has no room for them.
fn add_all(watch: &mut Watch, list: u32, players: Vec<&PlayerSummary>, today: Option<FmDate>) -> Result<(), Failure> {
    let uids: Vec<u32> = players.iter().map(|player| player.uid).collect();
    watch.add(list, players, today).ok_or_else(|| no_list(list))?;
    if uids.iter().all(|&uid| watch.holding(uid).contains(&list)) { Ok(()) } else { Err(full()) }
}

/// A list's name as it is kept (see `careers::clean_name`).
fn list_name(name: &str) -> Result<String, Failure> {
    clean_name(name).ok_or_else(|| Failure::new("watch.noName", "A list needs a name."))
}

/// The watch lists of the career and its notices, the newest first.
#[tauri::command(async)]
pub(crate) fn watch_lists(state: State<'_, AppState>) -> Result<WatchView, Failure> {
    let guard = state.lock()?;
    Ok(guard.as_ref().ok_or_else(not_connected)?.watch_view())
}

/// How many notices are not read and how often the lists have changed: asked every little while, so that the window
/// shows a notice soon after the game's days have brought it.
#[tauri::command(async)]
pub(crate) fn watch_news(state: State<'_, AppState>) -> Result<WatchNews, Failure> {
    let guard = state.lock()?;
    let kept = &guard.as_ref().ok_or_else(not_connected)?.watch;
    Ok(WatchNews { unread: kept.watch.unread(), revision: kept.revision })
}

/// The players of the watch list `list` as they are now, with what has changed since they were put in it.
#[tauri::command(async)]
pub(crate) fn watch_list(state: State<'_, AppState>, list: u32) -> Result<Vec<WatchedRow>, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let rows = connection.with_world(None, false, |world| connection.watch.watch.rows(list, world));
    rows.unwrap_or_else(|| connection.watch.watch.list(list).map(|_| Vec::new())).ok_or_else(|| no_list(list))
}

/// Makes a watch list, with the players `uids` in it, or one that keeps itself.
#[tauri::command(async)]
pub(crate) fn create_watch_list(
    state: State<'_, AppState>,
    name: String,
    keeps: Option<Keeps>,
    uids: Vec<u32>,
) -> Result<WatchView, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    let name = list_name(&name)?;
    connection.change_watch(|connection, watch| {
        let id = watch.create(name, keeps).ok_or_else(full)?;
        let players: Vec<_> = uids.iter().filter_map(|&uid| connection.players.get(uid)).collect();
        if players.is_empty() { Ok(()) } else { add_all(watch, id, players, connection.session.game_date()) }
    })
}

#[tauri::command(async)]
pub(crate) fn rename_watch_list(state: State<'_, AppState>, list: u32, name: String) -> Result<WatchView, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    let name = list_name(&name)?;
    connection.change_watch(|_, watch| {
        watch.list_mut(list).ok_or_else(|| no_list(list))?.name = name;
        Ok(())
    })
}

/// Deletes a watch list, and its notices with it.
#[tauri::command(async)]
pub(crate) fn delete_watch_list(state: State<'_, AppState>, list: u32) -> Result<WatchView, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    connection.change_watch(|_, watch| if watch.delete(list) { Ok(()) } else { Err(no_list(list)) })
}

/// Which way `watch_players` moves players.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum WatchStep {
    Add,
    Remove,
}

/// Puts the players `uids` in the watch list `list`, or takes them out.
#[tauri::command(async)]
pub(crate) fn watch_players(
    state: State<'_, AppState>,
    list: u32,
    uids: Vec<u32>,
    step: WatchStep,
) -> Result<WatchView, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    connection.change_watch(|connection, watch| {
        if step == WatchStep::Remove {
            watch.remove(list, &uids);
            return Ok(());
        }
        let find = |&uid: &u32| connection.players.get(uid).ok_or_else(|| not_found(Entity::Player, uid));
        let players = uids.iter().map(find).collect::<Result<Vec<_>, _>>()?;
        add_all(watch, list, players, connection.session.game_date())
    })
}

/// Marks the notices `ids` as read, or all of them when none are given; with `clear`, forgets all of them.
#[tauri::command(async)]
pub(crate) fn read_notices(
    state: State<'_, AppState>,
    ids: Option<Vec<u32>>,
    clear: bool,
) -> Result<WatchView, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    connection.change_watch(|_, watch| {
        if clear {
            watch.notices.clear();
        } else {
            watch.mark_read(ids.as_deref());
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watch_lists_are_kept_in_a_file_for_each_career() {
        let folder = std::env::temp_dir().join(format!("fmlibre-watch-{}", std::process::id()));
        assert_eq!(watch_file_name("Steam:1@00ff"), "Steam-1-00ff.json");
        let mut kept = WatchFile::open(Some(&folder), Some("Steam:1"));
        assert_eq!(kept.watch, Watch::default());
        let mut watch = kept.watch.clone();
        watch.create("Future stars".to_owned(), None).expect("a list");
        kept.keep(watch.clone()).expect("written");
        assert_eq!((kept.revision, &kept.watch), (1, &watch));
        // The same lists again are no change.
        kept.keep(watch.clone()).expect("nothing to write");
        assert_eq!(kept.revision, 1);
        assert_eq!(WatchFile::open(Some(&folder), Some("Steam:1")).watch, watch);
        assert_eq!(WatchFile::open(Some(&folder), Some("Steam:2")).watch, Watch::default());
        // Without a career there is nowhere to keep them; a file that does not read is set aside.
        assert!(WatchFile::open(Some(&folder), None).path.is_none());
        std::fs::write(folder.join("Steam-1.json"), b"{\"lists\":[{").expect("written");
        assert_eq!(WatchFile::open(Some(&folder), Some("Steam:1")).watch, Watch::default());
        let aside = std::fs::read(folder.join("Steam-1.unreadable-1.json")).expect("set aside");
        assert_eq!(aside, b"{\"lists\":[{");

        // The lists of an earlier career come before those made in this one already.
        let named = |name: &str| {
            let mut watch = Watch::default();
            watch.create(name.to_owned(), None).expect("a list");
            watch
        };
        let names = |kept: &WatchFile| kept.watch.lists.iter().map(|list| list.name.clone()).collect::<Vec<_>>();
        WatchFile::open(Some(&folder), Some("Steam:3")).keep(named("Earlier")).expect("written");
        let mut kept = WatchFile::open(Some(&folder), Some("Steam:4"));
        kept.keep(named("New")).expect("written");
        kept.continue_from(&folder.join("Steam-3.json")).expect("continued");
        assert_eq!(names(&kept), ["Earlier", "New"]);
        assert_ne!(kept.watch.lists[0].id, kept.watch.lists[1].id);
        assert_eq!(names(&WatchFile::open(Some(&folder), Some("Steam:4"))), ["Earlier", "New"]);
        assert!(!folder.join("Steam-3.json").exists());

        // A change that cannot be written is not kept; what a check found is, and is written with the next change.
        kept.path = Some(folder.join("Steam-4.json").join("under a file.json"));
        kept.keep(named("Lost")).expect_err("no such folder");
        assert_eq!(names(&kept), ["Earlier", "New"]);
        kept.keep_found(named("Found"));
        assert_eq!((names(&kept), kept.unsaved), (vec!["Found".to_owned()], true));
        kept.path = Some(folder.join("Steam-4.json"));
        kept.keep(named("Found")).expect("written");
        assert_eq!(names(&WatchFile::open(Some(&folder), Some("Steam:4"))), ["Found"]);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_list_is_named() {
        assert_eq!(list_name("  January targets ").expect("a name"), "January targets");
        assert_eq!(list_name("  ").unwrap_err().code, "watch.noName");
    }
}
