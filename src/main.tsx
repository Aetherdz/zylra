import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./fonts.css";
import "./styles.css";

const storedTheme = window.localStorage.getItem("zylra-theme");
if (storedTheme) {
  document.documentElement.dataset.theme = storedTheme;
}
const storedAccent = window.localStorage.getItem("zylra-accent");
if (storedAccent) {
  document.documentElement.dataset.accent = storedAccent;
}
const stored = window.localStorage.getItem("zylra-language");
if (stored === "ar") {
  document.documentElement.lang = "ar";
  document.documentElement.dir = "rtl";
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
