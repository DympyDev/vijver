// Turns the published theme into CSS variables (`--<token>`) on :root, a
// `data-translucent` flag, and the user's user.css. Call from a window's root component.
//
// The theme carries semantic tokens (and any per-element overrides); deriveTokens fills
// in every per-element token the components use (src/lib/theme/derive.ts).
//
// Tokens go into a <style> rule, not inline styles on <html>: inline styles would beat
// user.css, and user.css must be able to override any token.
import { theme } from "$lib/services";
import { cssVars, deriveTokens, isLight, type Tokens } from "./derive";

function styleTag(id: string): HTMLStyleElement {
  let el = document.getElementById(id) as HTMLStyleElement | null;
  if (!el) {
    el = document.createElement("style");
    el.id = id;
    document.head.append(el);
  }
  return el;
}

/** The current theme's complete tokens (semantic + derived), for code that needs values. */
class ThemeTokens {
  value = $derived<Tokens>(theme.value ? deriveTokens(theme.value.tokens) : {});
}
export const themeTokens = new ThemeTokens();

export function useTheme() {
  $effect(() => {
    const t = theme.value;
    if (!t) return;
    const root = document.documentElement;
    root.dataset.theme = t.id;
    root.dataset.translucent = String(t.translucent);
    // Light themes: native controls, scrollbars and a few images follow (base.css).
    root.dataset.scheme = isLight(themeTokens.value["panel-fill"]) ? "light" : "dark";

    styleTag("vijver-theme").textContent = `:root { ${cssVars(themeTokens.value)}; }`;
    // Created after the theme tag (and re-appended to stay last), so it wins.
    const user = styleTag("vijver-user-css");
    user.textContent = t.userCss;
    document.head.append(user);
  });
}
