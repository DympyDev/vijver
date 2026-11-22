// The desktop wallpaper as a data URL, for theme previews (loaded once per window,
// reloaded when the wallpaper changes).
import { call } from "$lib/bridge";
import { wallpaper } from "$lib/services";

class Desk {
  url = $state<string | null>(null);
  private revision = -1;

  /** Call from a component; loads (or reloads) the wallpaper when needed. */
  use() {
    $effect(() => {
      const rev = wallpaper.value?.revision ?? 0;
      if (rev === this.revision) return;
      this.revision = rev;
      call<string | null>("wallpaper_data").then((d) => (this.url = d)).catch(() => (this.url = null));
    });
  }
}

export const desk = new Desk();
