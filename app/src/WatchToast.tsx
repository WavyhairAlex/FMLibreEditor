// What the watch lists have to say at the foot of the window, for a few seconds: that a player was put in a list, or
// that notices came while the user played, with the button that shows them.

import { useCallback, useEffect, useState } from "react";
import { scoutingText } from "./labels";
import { saySomething, useSaid } from "./watch";

const text = scoutingText.watch;

/** How long a line stays, and how long the word of new notices does. */
const LINE_MS = 3500;
const NEWS_MS = 12_000;

export function WatchToast({ onShow }: { onShow: () => void }) {
  const said = useSaid();
  const [held, setHeld] = useState(false);
  const gone = useCallback(() => saySomething(null), []);
  useEffect(() => {
    if (said === null) {
      // Taken away under the pointer: no event tells that it left.
      setHeld(false);
      return;
    }
    if (held) {
      return;
    }
    const timer = window.setTimeout(gone, "line" in said ? LINE_MS : NEWS_MS);
    return () => window.clearTimeout(timer);
  }, [said, held, gone]);
  if (said === null) {
    return null;
  }
  return (
    <div
      className="written-notice watch-toast"
      data-news={"fresh" in said || undefined}
      role="status"
      onMouseEnter={() => setHeld(true)}
      onMouseLeave={() => setHeld(false)}
      onFocus={() => setHeld(true)}
      onBlur={() => setHeld(false)}
    >
      <span>{"line" in said ? said.line : text.fresh(said.fresh)}</span>
      {"fresh" in said && (
        <button
          type="button"
          onClick={() => {
            gone();
            onShow();
          }}
        >
          {text.show}
        </button>
      )}
    </div>
  );
}
