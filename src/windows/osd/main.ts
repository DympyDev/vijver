import "@fontsource/onest/400.css";
import "@fontsource/onest/500.css";
import "$lib/theme/base.css";
import { mount } from "svelte";
import Osd from "./Osd.svelte";

mount(Osd, { target: document.getElementById("app")! });
