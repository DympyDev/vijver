import "@fontsource/onest/400.css";
import "@fontsource/onest/500.css";
import "@fontsource/onest/600.css";
import "@fontsource/ibm-plex-mono/400.css";
import "@fontsource/ibm-plex-mono/500.css";
import "@fontsource/instrument-serif/400.css";
import "@fontsource/advent-pro/400.css";
import "$lib/theme/base.css";
import { mount } from "svelte";
import Sidebar from "./Sidebar.svelte";

mount(Sidebar, { target: document.getElementById("app")! });
