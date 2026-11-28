import { mount } from "svelte";
import App from "./App.svelte";
import "./styles/tokens.css";

// Prototype-pollution hardening, applied to OUR window only.
// (Tauri's `freezePrototype` option injects this freeze into every window, including the login
// window that displays roblox.com, which breaks that page's rendering. So we disable it and freeze
// the prototype ourselves here: the Roblox page never runs this script.)
Object.freeze(Object.prototype);

const target = document.getElementById("app");
if (!target) throw new Error("#app not found");

export default mount(App, { target });
