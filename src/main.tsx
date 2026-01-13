import React from "react";
import ReactDOM from "react-dom/client";
import App from './App.tsx';
import "./styles/globals.css";
import "./styles/fonts.css"; // Import our custom Minecraft fonts
import ModpackConfigProvider from './components/ModpackConfigProvider.tsx';

// Get the server URL from environment or use default
const serverUrl = import.meta.env.VITE_SERVER_URL || "http://localhost:3000";

// Make server URL available globally for path resolution
(window as any).__SERVER_URL__ = serverUrl;

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ModpackConfigProvider serverUrl={serverUrl}>
      <App />
    </ModpackConfigProvider>
  </React.StrictMode>,
);

