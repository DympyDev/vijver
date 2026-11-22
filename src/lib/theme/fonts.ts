// The typefaces Vijver bundles, available in every window so a theme can use any of
// them for any role (font, font-display, font-clock). Fontsource only declares
// @font-face rules; a file is loaded the first time something uses it.
import "@fontsource/onest/400.css";
import "@fontsource/onest/500.css";
import "@fontsource/onest/600.css";
import "@fontsource/instrument-serif/400.css";
import "@fontsource/advent-pro/400.css";
import "@fontsource/ibm-plex-mono/400.css";
import "@fontsource/ibm-plex-mono/500.css";
import "@fontsource/ibm-plex-mono/600.css";

/** Bundled families, listed first in the editor's font picker. */
export const BUNDLED_FONTS = ["Onest", "Instrument Serif", "Advent Pro", "IBM Plex Mono"];
