import "$lib/theme/fonts";
import "$lib/theme/base.css";
import { mount } from "svelte";
import Popup from "./Popup.svelte";

mount(Popup, { target: document.getElementById("app")! });
