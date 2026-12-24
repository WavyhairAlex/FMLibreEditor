// The menu at the end of a row of the squad table, behind three dots: Make captain and Make vice-captain for the player
// of that row, and Remove unhappiness, which does what Remove all does in his profile. Whether anything makes him
// unhappy is read as the menu opens; with nothing to remove, the item is dimmed and says so.

import { useRef, useState } from "react";
import { profileText, squadText as text } from "./labels";
import { playerDetails } from "./scoutApi";
import { TeamActionMenu, type MenuAction } from "./TeamActionMenu";
import type { CaptainRole, SquadPlayer } from "./types";

/** What is done to one player of the squad: he takes a role, or his reasons to be unhappy go. */
export type RowAction = CaptainRole | "removeUnhappiness";

interface SquadRowMenuProps {
  player: SquadPlayer;
  /** The role he holds, which the menu does not offer again. */
  holds: CaptainRole | null;
  /** Whether the game can be written to: without it the button is dimmed, and says why. */
  editable: boolean;
  /** Whether a change is under way: the menu waits for it. */
  busy: boolean;
  onPick: (action: RowAction) => void;
}

/** The button of a row and, once it is pressed, its menu. */
export function SquadRowMenu({ player, holds, editable, busy, onPick }: SquadRowMenuProps) {
  // Whether something makes him unhappy, as last read; null until it is known.
  const [unhappy, setUnhappy] = useState<boolean | null>(null);
  // The number of the latest read: the answer to an earlier one is dropped.
  const reads = useRef(0);

  const look = () => {
    const read = ++reads.current;
    const know = (is: boolean) => {
      if (read === reads.current) {
        setUnhappy(is);
      }
    };
    setUnhappy(null);
    playerDetails(player.uid).then(
      ({ contract }) => know(contract?.concerns.some((concern) => concern.ended === null) ?? false),
      // The item is offered all the same: picked, it says what is wrong.
      () => know(true),
    );
  };

  const removes =
    player.concernedTeammates > 0
      ? `${profileText.removeUnhappinessTitle}\n${profileText.removeUnhappinessFollows}`
      : profileText.removeUnhappinessTitle;
  const roles: MenuAction<RowAction>[] = [
    { action: "captain", label: text.makeCaptain, title: "", waiting: false },
    { action: "viceCaptain", label: text.makeViceCaptain, title: "", waiting: false },
  ];

  return (
    <TeamActionMenu<RowAction>
      icon
      actions={[
        ...roles.filter(({ action }) => action !== holds),
        {
          action: "removeUnhappiness",
          label: text.removeUnhappiness,
          title: unhappy === false ? profileText.noUnhappiness : removes,
          waiting: unhappy !== true,
          rule: true,
        },
      ]}
      editable={editable}
      busy={busy}
      onPick={onPick}
      onOpen={look}
      label={text.menuLabel(player.name)}
      title={text.menuTitle}
      className="icon-button squad-menu-toggle"
    />
  );
}
