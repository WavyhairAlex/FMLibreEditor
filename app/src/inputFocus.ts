// How an input takes the focus where a new value is to be typed over the one it holds: with all of it selected.

import type { MouseEvent } from "react";

/** Gives `control` the focus, with what it holds selected where it is a number or text. */
export function focusControl(control: HTMLElement | null | undefined): void {
  control?.focus();
  if (control instanceof HTMLInputElement && (control.type === "text" || control.type === "number")) {
    control.select();
  }
}

/**
 * The `onMouseDown` of an input of a number: the click that gives it the focus selects all it holds, as Tab does. The
 * browser would put the caret under the pointer instead, so it is kept from that. A click in an input that already has
 * the focus puts the caret there, as anywhere. Not for a date: a click picks its day, its month or its year.
 */
export function selectOnClick(event: MouseEvent<HTMLInputElement>): void {
  if (event.button === 0 && document.activeElement !== event.currentTarget) {
    event.preventDefault();
    focusControl(event.currentTarget);
  }
}

/**
 * Drops the rest of a double-click whose first click put the inputs in place: the rows have moved since, and the second
 * one would give the focus to another input, or tick a box, that has come under the pointer. Until the next press that
 * is not part of it.
 */
export function dropSecondClick(): void {
  const drop = (event: globalThis.MouseEvent) => {
    if (event.detail > 1) {
      event.preventDefault();
      event.stopPropagation();
    } else if (event.type === "mousedown") {
      window.removeEventListener("mousedown", drop, true);
      window.removeEventListener("click", drop, true);
    }
  };
  window.addEventListener("mousedown", drop, true);
  window.addEventListener("click", drop, true);
}
