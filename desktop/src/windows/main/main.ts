import { mount } from "svelte";
import "../../styles/app.css";
import MainApp from "./MainApp.svelte";

const target = document.getElementById("app");
if (!target) {
  throw new Error("Main mount target #app not found");
}

mount(MainApp, { target });
