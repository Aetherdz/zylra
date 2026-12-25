import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { directionFor, parseLanguage } from "./i18n";
import "./fonts.css";
import "./styles.css";

const storedTheme = window.localStorage.getItem("zylra-theme");
if (storedTheme) {
  document.documentElement.dataset.theme = storedTheme;
}
document.documentElement.dataset.accent = "amber";
const storedLanguage = parseLanguage(window.localStorage.getItem("zylra-language"));
document.documentElement.lang = storedLanguage;
document.documentElement.dir = directionFor(storedLanguage);

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
