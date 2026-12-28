import { mount } from "svelte";
import "../../styles/app.css";
import OverlayApp from "./OverlayApp.svelte";

const target = document.getElementById("app");
if (!target) {
  throw new Error("Overlay mount target #app not found");
}

mount(OverlayApp, { target });
