import "$lib/theme/fonts";
import "$lib/theme/base.css";
import { mount } from "svelte";
import Sidebar from "./Sidebar.svelte";

mount(Sidebar, { target: document.getElementById("app")! });
