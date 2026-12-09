import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import ErrorBoundary from "./components/common/ErrorBoundary";
import { api } from "./services/api";
import "./index.css";

async function bootstrap() {
  // In browser preview (outside Tauri), dynamically load browser mock only when needed
  if (typeof window !== "undefined" && !(window as any).__TAURI_INTERNALS__) {
    const { initBrowserMock } = await import("./browserMock");
    initBrowserMock();
  }

  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <ErrorBoundary fallbackTitle="LynTerminal encountered a rendering error">
        <App />
      </ErrorBoundary>
    </React.StrictMode>
  );

  // Reveal window when initial DOM tree has rendered
  requestAnimationFrame(() => {
    api.showMainWindow().catch(() => {});
  });
}

void bootstrap();
