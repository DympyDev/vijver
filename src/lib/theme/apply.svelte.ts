// Turns the published theme into CSS variables (`--<token>`) on :root, a
// `data-translucent` flag, and the user's user.css. Call from a window's root component.
//
// Tokens go into a <style> rule, not inline styles on <html>: inline styles would beat
// user.css, and user.css must be able to override any token.
import { theme } from "$lib/services";

function styleTag(id: string): HTMLStyleElement {
  let el = document.getElementById(id) as HTMLStyleElement | null;
  if (!el) {
    el = document.createElement("style");
    el.id = id;
    document.head.append(el);
  }
  return el;
}

export function useTheme() {
  $effect(() => {
    const t = theme.value;
    if (!t) return;
    const root = document.documentElement;
    root.dataset.theme = t.id;
    root.dataset.translucent = String(t.translucent);

    const tokens = Object.entries(t.tokens).map(([k, v]) => `  --${k}: ${v};`).join("\n");
    styleTag("vijver-theme").textContent = `:root {\n${tokens}\n}`;
    // Created after the theme tag (and re-appended to stay last), so it wins.
    const user = styleTag("vijver-user-css");
    user.textContent = t.userCss;
    document.head.append(user);
  });
}
