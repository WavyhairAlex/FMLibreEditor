# The file a save is in

Read on FM 27.2.0 (Game Pass 0.9.2667.0, Windows), 2026-12-15, with a save loaded from the documents folder, and on
FM 27.2.1 (Game Pass 0.9.2701.0), 2026-12-23, while saves were loaded from the computer and from the cloud, a game was
saved under other names in both, and new ones were begun.

## Why

Two copies of a career have the same clubs, people and human managers. The editor told careers apart by the
storefront and the UIDs of the human managers, so a copy kept as a test save shared the frozen values, development
speeds and history of the career it was copied from (#350). Nothing the editor reads of the save itself differs
between the two. The file they are in does.

## Where the game keeps the path

The game holds the path of the save's file as one of its own strings, with forward slashes:

```
C:/Users/<user>/Documents/Sports Interactive/Football Manager 27/games/<name>.fm
```

A string of the game's is laid out as everywhere else: a capacity, a word that was `0x2BC` here, the count of
holders, the length, then the text and a zero. What points at one points at its length.

```
-0x0C  u32  capacity (0x5F for a text of 0x56 bytes)
-0x08  u32  0x2BC
-0x04  u32  holders
+0x00  u32  length in bytes
+0x04       the text, UTF-8, then 0
```

The path was there twice, as two strings of the same text, held once and three times. What holds them are slots of
the interface's own tables of values, pairs of a pointer to a type and a value:

```
0x2bc434d7628  ->  <the string>      a text
0x2bc434d75c8  ->  4                 a number
0x2bc434d7658  ->  <an object>
```

Nothing in `game_plugin.dll` points at those tables from a fixed place that was found, and the game's own object
(`game_plugin.dll+0x545F8B8` on this build) holds only two strings, the version and the leagues picked. So there is
no chain of pointers to follow.

The name without its folder and `.fm` is also there as UTF-16, seven times, as strings of the interface's managed
side.

## Whose path it is

The two strings are two settings, both of the save last loaded or saved. The game reads its settings when it starts and
keeps them in memory:

- in `%LOCALAPPDATA%\Sports Interactive\Football Manager 27\Preferences\version 6`, `last_saved_game.xml` (`lasg`):
  the string held once. The Steam edition writes it. The Game Pass edition reads it and leaves it as it is;
- in the folder of the player's account in that one, `last_saved_game.xml`, `last_saved_career.xml` and
  `last_saved_career_like.xml` (`lasg`, `lsCa`, `lsCL`): the string held three times. The Game Pass edition writes them
  at every load and every Save Game As.

So a computer that has both editions keeps the path of a save of the other's in memory as long as the game runs, and a
path there is not always the loaded save's. On 0.9.2701.0:

| The game has | Paths in memory | Name in the save system |
|---|---|---|
| a save from the computer | its own, and that of the Steam edition's last save | its own |
| the Load Game list open | those of the saves listed as well, held by nobody | the loaded save's |
| another save loaded, or the game saved under another name | the new one's at once, in the account's settings | the new one's at once |
| a save in the cloud | the account's settings hold its name alone; the path of the copy the game writes when it saves there and reads the save from, `.../AppData/Local/Sports Interactive/Football Manager 27/Temporary/<name>.fm`, which stays there after another save is loaded | its own |
| a new game, not saved yet | that of the save before it, in the account's settings | none |

## What the game calls the loaded save

The game's one object of the class `SAVE_SYSTEM` is there while a game is loaded, and a static of the plugin points at
it (`game_plugin.dll+0x544DC50` on 0.9.2701.0, 0x50 after the second static of `GAME_UI`):

```
+0x18  ->  the folder of the saves on the computer, a sicore::PATH_ITEM_WINDOWS
+0x28  ->  the name of the loaded save, a string as above: its file's name without .fm, a copy's with its mark;
           0 while a new game has not been saved
```

The name and the file's are the same: the game does not let characters that no file's name can hold be typed. While the
game writes a save under another name, some seconds for one of 200 MB, the name is already the new one and the path is
not there yet.

## How the editor finds it

The path is found by what it is. In all of the game's memory (5 GB) `.fm` followed by a zero came up eight times. Two
of them were strings of the game's with the right length before them: the two copies of the path. The other six were the
ends of other texts and of file names in the plugin's data.

`Session::save_file` (`save_file.rs`) asks the save system for the loaded save's name first (`Session::loaded_save`):
it asks each object the plugin's data points at for its class, takes the one `SAVE_SYSTEM`, and checks that it keeps a
folder where one is expected. That took 0.01 s. Then it makes one pass over the game's data, as the pass for objects by
class does, and takes each text that ends in `.fm` and a zero, has its own length just before it, at least one holder
before that, and a slash in it (0.4 to 0.6 s). Of those, the path of the save's name is the save's, whatever the case
and the marks of its copies. A new game not saved yet has none. Where the save system cannot be read, or is laid out
otherwise, a path is the save's if no other save's is there.

Where that leaves no path, or the paths of more than one save, it says that it does not know the file, and the app asks
the user instead of guessing.

The probe prints both: `fmlibre-probe save-file`.

## What tells two saves apart

The folder and the name, whatever the case and the slashes. The game adds ` (v02)`, ` (v03)` to the copies it keeps
of a save as it saves over and over (rolling saves), sometimes more than once (`<name> (v03) (v02).fm` was among
the saves seen): those marks are left out, so the copies of one save are one save. A save in the cloud is told by the
folder of its copy, so one of the same name on the computer is another save. With the paths of both in memory, as after
loading one and then the other, the editor asks.

## Not known yet

The save system on Steam on Windows. The statics around it are as far apart there as on Game Pass, and where it is not
found, or is laid out otherwise, the editor goes by the paths alone.

## macOS

Read on FM 27.2.0 (Steam build 27154886, Apple silicon), 2026-12-15. The game holds the path the same way, as one of
its strings with the length before the text, and `Session::save_file` finds it as it is (0.4 s, 40,316 players):

```
/Users/<user>/Library/Application Support/Sports Interactive/Football Manager 27/games/<name>.fm
```

A name with letters outside ASCII is held as UTF-8 and read whole.

The save system is there too, laid out as on Windows (Steam build 27314995, Apple silicon, 2026-12-24): one
`SAVE_SYSTEM`, one static that points at it (`game_plugin+0x57E0BC0`, 0x60 after the first static of `GAME_UI`), the
folder of the saves at `+0x18`, a `sicore::PATH_ITEM_DARWIN`, and the name of the loaded save at `+0x28`. The editor
reads the name in 0.01 s.

It behaves as on Windows. A new career begun after another save had no name, while the only path in memory was that
save's; once saved, it had its name within a second and its path two seconds later. While the game loaded a save, the
name could not be read for about five seconds, with the path of the save before it still there. The Intel half of the
plugin has both classes too (looked up in the file, not read in a running game).
