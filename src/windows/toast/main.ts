import "@fontsource/onest/400.css";
import "@fontsource/onest/500.css";
import "$lib/theme/base.css";
import { mount } from "svelte";
import Toast from "./Toast.svelte";

mount(Toast, { target: document.getElementById("app")! });
