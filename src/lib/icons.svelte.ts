// App icons by key (see src-tauri/src/services/icons.rs), loaded once per window, plus
// each icon's average colour for the collapsed minimap's app dots (Pond tints them too).
import { SvelteMap } from "svelte/reactivity";
import { call } from "./bridge";

export type AppIcon = { url: string; tint: string };

const cache = new SvelteMap<string, AppIcon | null>();
const pending = new Set<string>();

function averageColour(url: string): Promise<string> {
  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => {
      const c = document.createElement("canvas");
      c.width = c.height = 16;
      const ctx = c.getContext("2d", { willReadFrequently: true })!;
      ctx.drawImage(img, 0, 0, 16, 16);
      const d = ctx.getImageData(0, 0, 16, 16).data;
      let r = 0, g = 0, b = 0, n = 0;
      for (let i = 0; i < d.length; i += 4) {
        if (d[i + 3] < 128) continue;
        r += d[i]; g += d[i + 1]; b += d[i + 2]; n++;
      }
      resolve(n ? `rgb(${Math.round(r / n)}, ${Math.round(g / n)}, ${Math.round(b / n)})` : "var(--workspace-placeholder-color)");
    };
    img.onerror = () => resolve("var(--workspace-placeholder-color)");
    img.src = url;
  });
}

export function appIcon(key: string | undefined): AppIcon | null {
  if (!key) return null;
  if (!cache.has(key) && !pending.has(key)) {
    pending.add(key);
    call<string | null>("app_icon", { key })
      .then(async (url) => cache.set(key, url ? { url, tint: await averageColour(url) } : null))
      .catch(() => cache.set(key, null))
      .finally(() => pending.delete(key));
  }
  return cache.get(key) ?? null;
}
