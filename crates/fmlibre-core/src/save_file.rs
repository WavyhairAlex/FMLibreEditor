//! The file the game has its save in: the one it loaded the save from, or last wrote it to. Two copies of a career
//! have the same clubs, people and human managers, so nothing the editor reads of the save itself tells them apart;
//! the file does (see docs/recon/fm27-save-file.md).
//!
//! The game holds the file's path as one of its strings (`C:/Users/.../games/My career.fm`), in what its interface
//! keeps of its state: nothing the game plugin points at from a fixed place. So it is found by what it is: a string of
//! the game's (how many hold it, its length, then the text) that ends in `.fm`, in one pass over the game's memory.
//!
//! The path is there as a setting of the game's, the save it last loaded or saved, and the loaded save's need not be
//! the only one: another storefront's edition keeps its setting in the same folder, which can name a save this one
//! never had; a save from the cloud leaves the path of the copy it was read from; and a new game has no file until it
//! is saved, while the setting still names the save before it. So the game's save system is asked for the name of the
//! loaded save (see [`LoadedSave`]), and only a path of that name is the save's. Where the save system cannot be read,
//! a path is taken for the save's if no other save's is there. Where that leaves none, or more than one save, the file
//! is not known, and the app asks the user instead.

use fmlibre_mem::is_user_pointer;
use memchr::memmem;

use crate::locate::objects_of;
use crate::rtti;
use crate::session::Session;
use crate::text::read_fm_string;

/// What the path of a save file ends with, and the zero the game ends a string with.
const ENDING: &[u8] = b".fm\0";

/// The longest path taken for one, in bytes.
const LONGEST: usize = 1024;

/// The most holders a string is taken to have: more is not a count.
const MOST_HOLDERS: u32 = 1 << 20;

/// The file the game has its save in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveFile {
    /// Its path as the game holds it.
    pub path: String,
    /// What the user called the save: the file's name without `.fm`, and without the ` (v02)` the game adds to the
    /// copies it keeps of a save as it saves over and over.
    pub name: String,
}

impl SaveFile {
    /// The file `path` names; none where it names no save file.
    pub fn of(path: &str) -> Option<Self> {
        let file = path.rsplit(['/', '\\']).next()?;
        let stem = file.get(..file.len().checked_sub(3)?).filter(|_| file.to_ascii_lowercase().ends_with(".fm"))?;
        let name = without_copy_marks(stem);
        (!name.is_empty()).then(|| Self { path: path.to_owned(), name: name.to_owned() })
    }

    /// What tells this file from another save's: its folder and its name, whatever the case and the slashes, so that
    /// the copies the game keeps of one save (`My career (v02).fm`) are the same save.
    pub fn key(&self) -> String {
        let folder_len = self.path.len() - self.path.rsplit(['/', '\\']).next().map_or(0, str::len);
        let folder = self.path[..folder_len].replace('\\', "/");
        format!("{folder}{}", self.name).to_lowercase()
    }
}

/// What the game's save system says of the save the game has loaded (see [`crate::profile::SaveSystemLayout`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadedSave {
    /// The name of its file, without `.fm`; a copy's with its mark (`My career (v02)`).
    Named(String),
    /// It has no file yet: a new game that has not been saved.
    NotSaved,
}

/// `stem` without the ` (v02)`, ` (v03)`... the game ends the name of a rolling save's copies with, however many.
fn without_copy_marks(stem: &str) -> &str {
    let mut name = stem.trim_end();
    loop {
        let Some(open) = name.rfind(" (v") else {
            return name;
        };
        let mark = &name[open + 3..];
        let digits = mark.strip_suffix(')').filter(|digits| !digits.is_empty() && digits.len() <= 3);
        if !digits.is_some_and(|digits| digits.bytes().all(|b| b.is_ascii_digit())) {
            return name;
        }
        name = name[..open].trim_end();
    }
}

impl Session {
    /// The file the game has its save in; none for a new game not saved yet, and where the game holds no path of the
    /// loaded save, or more than one that could be its. One pass over the game's memory, about half a second. Only
    /// reads memory.
    pub fn save_file(&self) -> Option<SaveFile> {
        let loaded = self.loaded_save();
        if loaded == Some(LoadedSave::NotSaved) {
            return None;
        }
        let found = rtti::scan_heap(&self.process, &self.plugin, LONGEST + 8, |_, bytes, lead| paths_in(bytes, lead));
        file_of(loaded.as_ref(), found.ok()?.iter().filter_map(|path| SaveFile::of(path)))
    }

    /// What the game's save system says of the save the game has loaded; `None` where the layout does not place it, the
    /// plugin points at no such object or at several, or the one it points at is not laid out as the layout says. Only
    /// reads memory.
    pub fn loaded_save(&self) -> Option<LoadedSave> {
        let layout = self.layout.save_system.as_ref()?;
        let [system] = objects_of(self, &layout.class)[..] else {
            return None;
        };
        let folder = self.process.read_u64(system + layout.folder).ok().filter(|&folder| is_user_pointer(folder))?;
        if rtti::class_of(&self.process, &self.plugin, folder)? != rtti::mangled(&layout.folder_class) {
            return None;
        }
        match self.process.read_u64(system + layout.name).ok()? {
            0 => Some(LoadedSave::NotSaved),
            name => read_fm_string(&self.process, name).map(LoadedSave::Named),
        }
    }
}

/// The file of the `loaded` save among `files`, those whose paths the game holds: the one of its name, whichever copy
/// of the save the name and the path are of. Where the game does not say which save it has loaded, the only one.
fn file_of(loaded: Option<&LoadedSave>, files: impl Iterator<Item = SaveFile>) -> Option<SaveFile> {
    match loaded {
        Some(LoadedSave::Named(name)) => {
            let name = without_copy_marks(name).to_lowercase();
            one_file(files.filter(|file| file.name.to_lowercase() == name))
        }
        Some(LoadedSave::NotSaved) => None,
        None => one_file(files),
    }
}

/// The one save `files` are of; none when there is none, or they are of more than one.
fn one_file(files: impl Iterator<Item = SaveFile>) -> Option<SaveFile> {
    let mut one: Option<SaveFile> = None;
    for file in files {
        match &one {
            Some(first) if first.key() != file.key() => return None,
            // The path without a copy's mark, where the game holds both.
            Some(first) if first.path.len() <= file.path.len() => {}
            _ => one = Some(file),
        }
    }
    one
}

/// The paths of save files among the game's strings in `bytes`: text that ends in `.fm` and a zero, with its length
/// just before it and, before that, a count of holders that is one. A string whose ending is all within the first
/// `lead` bytes is left to the stretch of memory before this one.
fn paths_in(bytes: &[u8], lead: usize) -> Vec<String> {
    let mut paths = Vec::new();
    for at in memmem::find_iter(bytes, ENDING).filter(|at| at + ENDING.len() > lead) {
        let end = at + ENDING.len() - 1;
        let floor = end.saturating_sub(LONGEST);
        let mut start = at;
        // The length's last bytes are zero for any path, so the text ends there.
        while start > floor && is_text(bytes[start - 1]) {
            start -= 1;
        }
        let word = |at: usize| bytes.get(at..at + 4).map(|word| u32::from_le_bytes(word.try_into().expect("4 bytes")));
        let (Some(holders), Some(len)) = (start.checked_sub(8).and_then(word), start.checked_sub(4).and_then(word))
        else {
            continue;
        };
        if len as usize != end - start || holders == 0 || holders > MOST_HOLDERS {
            continue;
        }
        if let Ok(path) = std::str::from_utf8(&bytes[start..end])
            && path.contains(['/', '\\'])
        {
            paths.push(path.to_owned());
        }
    }
    paths
}

/// Whether a byte can be part of a path: no control character.
fn is_text(byte: u8) -> bool {
    byte >= 0x20 && byte != 0x7f
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One of the game's strings as memory holds it: capacity, a tag, the holders, the length, the text and a zero.
    fn string(text: &str, holders: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        for word in [text.len() as u32 + 9, 0x2bc, holders, text.len() as u32] {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend(text.bytes());
        bytes.push(0);
        bytes
    }

    const PATH: &str = "C:/Users/someone/Documents/Sports Interactive/Football Manager 27/games/Lisbon - year 3.fm";

    #[test]
    fn a_save_path_is_found_among_other_text() {
        let mut memory = b"...the end of other text.fm\0 and more, database_record_sends\0\0fm\0".to_vec();
        memory.extend(string("Ignore any teams in relegation playoff place", 1));
        memory.extend(string(PATH, 3));
        memory.extend(string("Sagawa Tokyo", 1));
        // A string nobody holds any more, and one whose length is not its own.
        memory.extend(string("C:/games/Given up.fm", 0));
        let mut wrong = string("C:/games/Cut short.fm", 1);
        wrong[12] += 1;
        memory.extend(wrong);
        assert_eq!(paths_in(&memory, 0), [PATH]);
        // A stretch of memory that begins after the string leaves it to the one before.
        assert!(paths_in(&memory, memory.len()).is_empty());
    }

    #[test]
    fn a_save_is_known_by_its_folder_and_name_whatever_copy_of_it_the_game_keeps() {
        let file = SaveFile::of(PATH).expect("a save file");
        assert_eq!(file.name, "Lisbon - year 3");
        let copy = SaveFile::of(&PATH.replace(".fm", " (v03) (v02).fm").replace('/', "\\")).expect("a copy");
        assert_eq!(copy.name, "Lisbon - year 3");
        assert_eq!(copy.key(), file.key());
        assert_eq!(
            file.key(),
            "c:/users/someone/documents/sports interactive/football manager 27/games/lisbon - year 3"
        );
        // Another name, or the same name in another folder, is another save.
        let test = SaveFile::of(&PATH.replace("year 3", "year 3 test")).expect("a save file");
        assert_ne!(test.key(), file.key());
        assert_ne!(SaveFile::of("D:/elsewhere/Lisbon - year 3.fm").expect("a save file").key(), file.key());
        // Brackets that are no copy's mark stay.
        assert_eq!(SaveFile::of("C:/games/Wolves (v2 squad).fm").expect("a save file").name, "Wolves (v2 squad)");
        assert_eq!(SaveFile::of("C:/games/notes.txt"), None);
        assert_eq!(SaveFile::of("C:/games/.fm"), None);
    }

    #[test]
    fn only_one_save_is_a_known_save() {
        let files = |paths: &[&str]| one_file(paths.iter().filter_map(|path| SaveFile::of(path)));
        assert_eq!(files(&[]), None);
        assert_eq!(files(&[PATH, PATH]).map(|file| file.path), Some(PATH.to_owned()));
        let copy = PATH.replace(".fm", " (v02).fm");
        assert_eq!(files(&[&copy, PATH, &copy]).map(|file| file.path), Some(PATH.to_owned()));
        assert_eq!(files(&[PATH, "C:/games/Another.fm"]), None);
    }

    #[test]
    fn the_loaded_save_is_told_from_the_others_by_its_name() {
        let file = |loaded: Option<LoadedSave>, paths: &[&str]| {
            file_of(loaded.as_ref(), paths.iter().filter_map(|path| SaveFile::of(path))).map(|file| file.path)
        };
        let named = |name: &str| Some(LoadedSave::Named(name.to_owned()));
        let (other, cloud) = ("C:/games/Another.fm", "C:/Users/someone/AppData/Local/Temporary/Lisbon cloud (v03).fm");
        // Its own path, whatever other saves' are there; a save from the cloud by the path of its local copy.
        assert_eq!(file(named("Lisbon - year 3"), &[other, PATH, cloud, PATH]).as_deref(), Some(PATH));
        assert_eq!(file(named("Lisbon cloud (v03)"), &[other, PATH, cloud]).as_deref(), Some(cloud));
        // Whichever copy of the save each is of, and whatever the case.
        assert_eq!(file(named("lisbon - Year 3 (v02)"), &[other, PATH]).as_deref(), Some(PATH));
        assert_eq!(file(named("Lisbon cloud"), &[other, cloud]).as_deref(), Some(cloud));
        // Another save's path is never taken for it, not even the only one: not for a save whose own is not there, nor
        // for a new game. Nor is a guess made between two folders' saves of the same name.
        assert_eq!(file(named("Lisbon"), &[PATH]), None);
        assert_eq!(file(Some(LoadedSave::NotSaved), &[PATH]), None);
        assert_eq!(file(named("Lisbon - year 3"), &[PATH, "D:/elsewhere/Lisbon - year 3.fm"]), None);
        // Where the game does not say, the only save there is.
        assert_eq!(file(None, &[PATH, PATH]).as_deref(), Some(PATH));
        assert_eq!(file(None, &[PATH, other]), None);
    }
}
