import "$lib/theme/fonts";
import "$lib/theme/base.css";
import { mount } from "svelte";
import Osd from "./Osd.svelte";

mount(Osd, { target: document.getElementById("app")! });
