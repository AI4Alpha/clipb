import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import TrayPanel from "./TrayPanel";
import "./styles.css";

const isPanel = new URLSearchParams(location.search).has("tray");

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>{isPanel ? <TrayPanel /> : <App />}</React.StrictMode>,
);
