// Font families for the theme editor's picker: the bundled ones first, then every
// installed family (fonts_list, DirectWrite). Loaded once per window, on first use.
import { call } from "$lib/bridge";
import { BUNDLED_FONTS } from "./fonts";

class FontList {
  value = $state<string[]>(BUNDLED_FONTS);
  private loading = false;

  use() {
    if (this.loading) return;
    this.loading = true;
    call<string[]>("fonts_list")
      .then((installed) => {
        const bundled = new Set(BUNDLED_FONTS.map((f) => f.toLowerCase()));
        this.value = [...BUNDLED_FONTS, ...installed.filter((f) => !bundled.has(f.toLowerCase()))];
      })
      .catch(console.warn);
  }
}

export const fontList = new FontList();
