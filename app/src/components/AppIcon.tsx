import { memo } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { AppEntry } from "../types";
import { displayName, fallbackIconLetter } from "../utils";

export const AppIcon = memo(function AppIcon({ app }: { app: AppEntry }) {
  if (app.iconCachePath) {
    return (
      <span className="app-icon-wrap" aria-hidden="true">
        <span className="app-icon">
          <img src={convertFileSrc(app.iconCachePath)} alt="" />
        </span>
      </span>
    );
  }

  return (
    <span className="app-icon-wrap" aria-hidden="true">
      <span className="app-icon app-icon-fallback">{fallbackIconLetter(app)}</span>
    </span>
  );
});
