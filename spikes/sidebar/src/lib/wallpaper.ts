// Spike D: pre-blur the desktop wallpaper once at monitor size, so every card can show
// its slice with `background-attachment: fixed` (viewport origin == monitor origin).
import { invoke } from "@tauri-apps/api/core";
import { currentMonitor } from "@tauri-apps/api/window";

export type Backdrop = { url: string; sharp: string; width: number; height: number; path: string };

function render(img: HTMLImageElement, w: number, h: number, blur: number): Promise<string> {
  const canvas = document.createElement("canvas");
  canvas.width = Math.ceil(w);
  canvas.height = Math.ceil(h);
  const ctx = canvas.getContext("2d")!;
  // "Fill" (cover) placement, which is the Windows default wallpaper fit.
  const cover = Math.max(canvas.width / img.width, canvas.height / img.height);
  const dw = img.width * cover, dh = img.height * cover;
  const pad = blur * 2; // overdraw so the blur has no dark edges
  if (blur) ctx.filter = `blur(${blur}px)`;
  ctx.drawImage(img, (canvas.width - dw) / 2 - pad, (canvas.height - dh) / 2 - pad, dw + pad * 2, dh + pad * 2);
  return new Promise((r) => canvas.toBlob((b) => r(URL.createObjectURL(b!)), "image/png"));
}

function load(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = reject;
    img.src = src;
  });
}

export async function blurredWallpaper(radius = 36): Promise<Backdrop> {
  const monitor = await currentMonitor();
  const scale = monitor?.scaleFactor ?? window.devicePixelRatio;
  const width = Math.round((monitor?.size.width ?? screen.width * scale) / scale);
  const height = Math.round((monitor?.size.height ?? screen.height * scale) / scale);

  const wp = await invoke<{ path: string; data_url: string }>("wallpaper");
  const img = await load(wp.data_url);

  // Blurred copy at quarter resolution (blur hides the detail, much cheaper);
  // sharp copy at device resolution for the strip itself.
  const down = 4;
  const [url, sharp] = await Promise.all([
    render(img, width / down, height / down, radius / down),
    render(img, width * scale, height * scale, 0),
  ]);
  return { url, sharp, width, height, path: wp.path };
}
