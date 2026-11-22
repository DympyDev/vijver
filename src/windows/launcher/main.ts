import "$lib/theme/fonts";
import "$lib/theme/base.css";
import { mount } from "svelte";
import Launcher from "./Launcher.svelte";

mount(Launcher, { target: document.getElementById("app")! });
