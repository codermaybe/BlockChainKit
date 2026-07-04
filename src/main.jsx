import React from "react";
import ReactDOM from "react-dom/client";
import "./index.css";
import App from "./App.jsx";
import { I18nProvider } from "./lib/i18n.jsx";
import { ThemeProvider } from "./lib/theme.jsx";
import { AppSettingsProvider } from "./state/AppSettingsContext";
import { TaskLogProvider } from "./state/TaskLogContext";

const root = ReactDOM.createRoot(document.getElementById("root"));
root.render(
  <React.StrictMode>
    <I18nProvider>
      <ThemeProvider>
        <AppSettingsProvider>
          <TaskLogProvider>
            <App />
          </TaskLogProvider>
        </AppSettingsProvider>
      </ThemeProvider>
    </I18nProvider>
  </React.StrictMode>
);
