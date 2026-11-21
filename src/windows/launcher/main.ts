import "@fontsource/onest/400.css";
import "@fontsource/onest/500.css";
import "@fontsource/onest/600.css";
import "@fontsource/instrument-serif/400.css";
import "$lib/theme/base.css";
import { mount } from "svelte";
import Launcher from "./Launcher.svelte";

mount(Launcher, { target: document.getElementById("app")! });
