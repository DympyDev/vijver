import "$lib/theme/fonts";
import "$lib/theme/base.css";
import { mount } from "svelte";
import Toast from "./Toast.svelte";

mount(Toast, { target: document.getElementById("app")! });
