// A search for a player by name: a box with the best matches under it. The arrows move through them, Enter or a click
// picks one, and Escape puts the matches away. The box is emptied once a player is picked.

import { useEffect, useId, useRef, useState } from "react";
import { call } from "./api";
import { describeError } from "./format";
import { positionLabel, scoutingText } from "./labels";
import { PersonFace, PICTURE_SIZE, WithPicture } from "./Picture";
import type { PlayerPage, PlayerSummary } from "./types";

const DEBOUNCE_MS = 250;
/** How many players the search offers. */
const MATCHES = 8;

interface PlayerSearchProps {
  /** The box's name for assistive technology. */
  label: string;
  placeholder: string;
  onPick: (player: PlayerSummary) => void;
}

export function PlayerSearch({ label, placeholder, onPick }: PlayerSearchProps) {
  const listId = useId();
  const [query, setQuery] = useState("");
  const [matches, setMatches] = useState<PlayerSummary[] | null>(null);
  const [active, setActive] = useState(0);
  const [failed, setFailed] = useState<string | null>(null);
  const seq = useRef(0);

  useEffect(() => {
    const typed = query.trim();
    const mine = ++seq.current;
    if (typed.length < 2) {
      setMatches(null);
      return;
    }
    const timer = window.setTimeout(() => {
      call<PlayerPage>("search_players", { query: typed, limit: MATCHES }).then(
        (page) => {
          if (mine === seq.current) {
            setMatches(page.rows);
            setActive(0);
            setFailed(null);
          }
        },
        (e) => mine === seq.current && setFailed(describeError(e)),
      );
    }, DEBOUNCE_MS);
    return () => window.clearTimeout(timer);
  }, [query]);

  const pick = (player: PlayerSummary) => {
    setQuery("");
    setMatches(null);
    onPick(player);
  };

  return (
    <div className="scout-picker-box">
      <input
        type="search"
        role="combobox"
        aria-expanded={matches !== null && matches.length > 0}
        aria-controls={listId}
        aria-autocomplete="list"
        aria-label={label}
        placeholder={placeholder}
        value={query}
        // Escape puts the matches away before it closes a dialog around the box (see `useModal`).
        data-takes-escape={matches === null ? undefined : ""}
        onChange={(e) => setQuery(e.currentTarget.value)}
        onBlur={() => setMatches(null)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            setMatches(null);
          }
          if (!matches || matches.length === 0) {
            return;
          }
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            const step = e.key === "ArrowDown" ? 1 : -1;
            setActive((active + step + matches.length) % matches.length);
          } else if (e.key === "Enter") {
            e.preventDefault();
            pick(matches[active]);
          }
        }}
      />
      {matches !== null && (
        <ul id={listId} className="scout-picker-list" role="listbox" aria-label={label}>
          {matches.length === 0 && <li className="muted scout-picker-none">{scoutingText.similar.noMatch}</li>}
          {matches.map((player, i) => (
            <li
              key={player.uid}
              role="option"
              aria-selected={i === active}
              onMouseEnter={() => setActive(i)}
              onMouseDown={(e) => {
                e.preventDefault();
                pick(player);
              }}
            >
              <WithPicture
                picture={<PersonFace uid={player.uid} name={player.name} size={PICTURE_SIZE.rowFace} shirt club={player.clubUid} />}
              >
                <span className="name">{player.name}</span>
                <span className="sub muted">
                  {[player.club ?? scoutingText.freeAgent, player.positions.map(positionLabel).join(", ")]
                    .filter(Boolean)
                    .join(" · ")}
                </span>
              </WithPicture>
            </li>
          ))}
        </ul>
      )}
      {failed && <p className="muted">{failed}</p>}
    </div>
  );
}
