import "$lib/theme/fonts";
import "$lib/theme/base.css";
import { mount } from "svelte";
import Settings from "./Settings.svelte";

mount(Settings, { target: document.getElementById("app")! });
