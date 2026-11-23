// Keyboard input in the sidebar. The sidebar never takes focus (clicks mustn't steal it
// from your app), so keys can't reach a text field in it; while one is being edited,
// shell::sidebar_keyboard lets the sidebar take focus, and gives it back afterwards.
//
// Sources ask for the keyboard: the page itself while a typeable field has focus, and
// each third-party widget while a field in its frame has focus (it can't be seen from
// here; the SDK reports it). The keyboard is taken while any source wants it.
import { call } from "$lib/bridge";

const sources = new Set<string>();
let active = false;

function update() {
  const want = sources.size > 0;
  if (want === active) return;
  active = want;
  call("sidebar_keyboard", { on: want }).catch(console.warn);
}

export function wantKeyboard(source: string, on: boolean) {
  if (on) sources.add(source);
  else sources.delete(source);
  update();
}

/** Stop typing everywhere (the sidebar lost focus to another window). */
export function dropKeyboard() {
  sources.clear();
  update();
}

export const keyboardActive = () => active;

const NOT_TYPEABLE = new Set(["range", "checkbox", "radio", "color", "button", "submit", "reset", "file", "image", "hidden"]);

/** A field that takes typed text. */
export function typeable(el: Element | null): boolean {
  if (!(el instanceof HTMLElement)) return false;
  if (el.isContentEditable || el instanceof HTMLTextAreaElement) return true;
  return el instanceof HTMLInputElement && !NOT_TYPEABLE.has(el.type) && !el.readOnly && !el.disabled;
}
