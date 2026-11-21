// The sidebar backdrop (Phase 0 spike D). The strip shows the sharp wallpaper; cards
// show a pre-blurred copy. Both are monitor-sized and drawn with
// `background-attachment: fixed`, which lines them up because the sidebar window's
// top-left is the monitor's top-left.
import { call, isTauri } from "$lib/bridge";
import { wallpaper } from "$lib/services";

export type Backdrop = { sharp: string; blurred: string; width: number; height: number };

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
function render(img: HTMLImageElement, w: number, h: number, cropW: number, res: number, blur: number): Promise<string> {
  const canvas = document.createElement("canvas");
  canvas.width = Math.ceil(cropW * res);
  canvas.height = Math.ceil(h * res);
  const ctx = canvas.getContext("2d")!;
  const cover = Math.max((w * res) / img.width, (h * res) / img.height);
  const dw = img.width * cover, dh = img.height * cover;
  const pad = blur * 2; // overdraw so the blur has no dark edges
  if (blur) ctx.filter = `blur(${blur}px)`;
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

export class BackdropState {
  value = $state.raw<Backdrop | null>(null);
  private loaded = -1;

  constructor(private blurRadius = 36) {
    $effect(() => {
      const rev = wallpaper.value?.revision;
      if (rev === undefined || rev === this.loaded) return;
      this.loaded = rev;
      this.build().catch((e) => console.warn("backdrop:", e));
    });
  }

  private async build() {
    const dataUrl = await call<string | null>("wallpaper_data");
    if (!dataUrl) return this.swap(null);
    const [img, { width, height, scale }] = await Promise.all([load(dataUrl), monitorSize()]);
    // Blurred copy at quarter resolution (the blur hides the detail and it's far cheaper).
    const down = 4;
    const crop = Math.min(width, STRIP_CSS_WIDTH);
    const [sharp, blurred] = await Promise.all([
      render(img, width, height, crop, scale, 0),
      render(img, width, height, crop, 1 / down, this.blurRadius / down),
    ]);
    this.swap({ sharp, blurred, width: crop, height });
  }

  private swap(next: Backdrop | null) {
    const old = this.value;
    this.value = next;
    if (old) setTimeout(() => [old.sharp, old.blurred].forEach(URL.revokeObjectURL), 1000);
  }
}
