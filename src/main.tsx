import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { directionFor, parseLanguage } from "./i18n";
import "./fonts.css";
import "./styles.css";

const storedTheme = window.localStorage.getItem("zylra-theme");
document.documentElement.dataset.theme =
  storedTheme === "light" || storedTheme === "system" ? storedTheme : "dark";
document.documentElement.dataset.accent = "coral";
const storedLanguage = parseLanguage(window.localStorage.getItem("zylra-language"));
document.documentElement.lang = storedLanguage;
document.documentElement.dir = directionFor(storedLanguage);

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
