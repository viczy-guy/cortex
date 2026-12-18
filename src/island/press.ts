/**
 * A click is a press and a release on the same button: the island drawn again
 * in between (an agent's step, GitHub's answer) took the button away, and the
 * click with it (#305). While you press, the drawing waits. No imports:
 * `scripts/check-press.mjs` runs it in Node.
 */

/** A press held this long is not a click: what came is drawn. */
export const HELD_MS = 2000;

export interface Press {
  /** True while you press: the drawing is owed, and done once you let go. */
  holds: () => boolean;
  /** It became something else (a drag): draw as usual. */
  over: () => void;
}

export function watchPress(island: EventTarget, page: EventTarget, draw: () => void): Press {
  let pressed = false;
  let owed = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const over = (): void => {
    pressed = false;
    clearTimeout(timer);
  };
  const letGo = (): void => {
    over();
    if (!owed) return;
    owed = false;
    draw();
  };
  island.addEventListener("pointerdown", (event) => {
    if ((event as PointerEvent).button !== 0) return;
    over();
    pressed = true;
    timer = setTimeout(letGo, HELD_MS);
  }, { capture: true });
  // Its click comes right after the release: what it does may draw at once.
  page.addEventListener("click", over, { capture: true });
  for (const type of ["pointerup", "pointercancel", "blur"]) {
    page.addEventListener(type, (event) => {
      // A field losing the focus to the button you press is not the window losing it.
      if (pressed && (type !== "blur" || event.target === page)) setTimeout(letGo);
    }, { capture: true });
  }
  return {
    holds: () => {
      // Not held, the caller draws now: nothing is owed any more.
      owed = pressed;
      return pressed;
    },
    over,
  };
}
