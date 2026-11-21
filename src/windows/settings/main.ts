import "@fontsource/onest/400.css";
import "@fontsource/onest/500.css";
import "@fontsource/ibm-plex-mono/600.css";
import "@fontsource/instrument-serif/400.css";
import "$lib/theme/base.css";
import { mount } from "svelte";
import Settings from "./Settings.svelte";

mount(Settings, { target: document.getElementById("app")! });
