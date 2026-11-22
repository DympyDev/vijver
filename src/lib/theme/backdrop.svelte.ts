// The optional sidebar backdrop (`card-backdrop: "wallpaper"`): glass cards show a
// pre-blurred copy of the wallpaper, as in Pond. A page's backdrop-filter can't reach
// the windows behind a transparent window, and Windows' own blur ignores the
// card-shaped window region, so this is the only blur glass cards can have. The
// theme's `card-blur` and `card-saturation` set how it's drawn. It's drawn with
// `background-attachment: fixed`, which lines them up because the sidebar window's
// top-left is the monitor's top-left.
import { call, isTauri } from "$lib/bridge";
import { wallpaper } from "$lib/services";

export type Backdrop = { blurred: string; width: number; height: number };

function load(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = reject;
    img.src = src;
  });
}

/** Only the left strip is ever visible behind the sidebar, so only that much is drawn
 *  (full-monitor copies cost ~20 MB each once decoded). */
const STRIP_CSS_WIDTH = 200;

/** Draw the left `cropW` of the wallpaper as Windows would place it on a w x h monitor
 *  (default "Fill" fit: cover, centred), at `res` pixels per CSS px. */
function render(img: HTMLImageElement, w: number, h: number, cropW: number, res: number, blur: number, saturation: number): Promise<string> {
  const canvas = document.createElement("canvas");
  canvas.width = Math.ceil(cropW * res);
  canvas.height = Math.ceil(h * res);
  const ctx = canvas.getContext("2d")!;
  const cover = Math.max((w * res) / img.width, (h * res) / img.height);
  const dw = img.width * cover, dh = img.height * cover;
  const pad = blur * 2; // overdraw so the blur has no dark edges
  const filters = [blur ? `blur(${blur}px)` : "", saturation !== 1 ? `saturate(${saturation})` : ""].filter(Boolean);
  if (filters.length) ctx.filter = filters.join(" ");
  ctx.drawImage(img, (w * res - dw) / 2 - pad, (h * res - dh) / 2 - pad, dw + pad * 2, dh + pad * 2);
  return new Promise((r) => canvas.toBlob((b) => r(URL.createObjectURL(b!)), "image/png"));
}

async function monitorSize() {
  if (isTauri) {
    const { currentMonitor } = await import("@tauri-apps/api/window");
    const m = await currentMonitor();
    if (m) return { width: m.size.width / m.scaleFactor, height: m.size.height / m.scaleFactor, scale: m.scaleFactor };
  }
  return { width: screen.width, height: screen.height, scale: devicePixelRatio };
}

export type Look = { enabled: boolean; blur: number; saturation: number };

export class BackdropState {
  value = $state.raw<Backdrop | null>(null);
  private loaded = "";
  private image: { revision: number; img: HTMLImageElement | null } | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;

  /** `look` is read reactively: a new wallpaper or theme redraws the backdrop. */
  constructor(look: () => Look) {
    $effect(() => {
      const rev = wallpaper.value?.revision;
      const { enabled, blur, saturation } = look();
      if (!enabled) {
        // Off: drop the image too (only worth keeping while it's shown).
        clearTimeout(this.timer);
        this.loaded = "";
        this.image = null;
        if (this.value) this.swap(null);
        return;
      }
      const key = `${rev}/${blur}/${saturation}`;
      if (rev === undefined || key === this.loaded) return;
      this.loaded = key;
      // Coalesced while a theme editor slider is being dragged.
      clearTimeout(this.timer);
      this.timer = setTimeout(() => this.build(rev, blur, saturation).catch((e) => console.warn("backdrop:", e)), 60);
    });
  }

  private async build(revision: number, blur: number, saturation: number) {
    if (this.image?.revision !== revision) {
      const dataUrl = await call<string | null>("wallpaper_data");
      this.image = { revision, img: dataUrl ? await load(dataUrl) : null };
    }
    const img = this.image.img;
    if (!img) return this.swap(null);
    const { width, height } = await monitorSize();
    // Drawn at quarter resolution when blurred (the blur hides the detail and it's far
    // cheaper); sharper when the blur is small.
    const down = blur >= 16 ? 4 : blur >= 4 ? 2 : 1;
    const crop = Math.min(width, STRIP_CSS_WIDTH);
    const blurred = await render(img, width, height, crop, 1 / down, blur / down, saturation);
    if (`${revision}/${blur}/${saturation}` !== this.loaded) return URL.revokeObjectURL(blurred); // superseded
    this.swap({ blurred, width: crop, height });
  }

  private swap(next: Backdrop | null) {
    const old = this.value;
    this.value = next;
    if (old) setTimeout(() => URL.revokeObjectURL(old.blurred), 1000);
  }
}
