import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/500.css";
import "@fontsource/jetbrains-mono/600.css";
import App from "./App";
import { TrayPopover } from "./components/TrayPopover";
import { isTauriRuntime } from "./lib/tauri";
import "./styles/index.css";

function isTrayPopoverMode(): boolean {
  if (isTauriRuntime()) {
    try {
      if (getCurrentWebviewWindow().label === "tray-popover") {
        return true;
      }
    } catch {
      // Fallback to URL query param
    }
  }
  return new URLSearchParams(window.location.search).get("view") === "tray";
}

const trayMode = isTrayPopoverMode();

createRoot(document.getElementById("root")!).render(
  <StrictMode>{trayMode ? <TrayPopover /> : <App />}</StrictMode>,
);
