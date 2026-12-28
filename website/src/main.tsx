import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./styles.css";

/* Tells the pre-paint boot guard in index.html that the bundle loaded, so a
   failed or blocked script never leaves prerendered sections hidden. */
(window as unknown as { __zylraReady?: boolean }).__zylraReady = true;

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
