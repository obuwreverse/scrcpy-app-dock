import { memo, type MouseEvent } from "react";
import type { AppEntry, DeviceInfo } from "../types";
import { appConfigKey, displayName } from "../utils";
import { AppIcon } from "./AppIcon";

export const AppTile = memo(function AppTile({
  app,
  activeDevice,
  launch,
  setDraggingKey,
  dropOnApp,
  handleAppContextMenu,
}: {
  app: AppEntry;
  activeDevice: DeviceInfo | undefined;
  launch: (device: DeviceInfo, app: AppEntry) => Promise<void>;
  setDraggingKey: (key: string | null) => void;
  dropOnApp: (app: AppEntry) => Promise<void>;
  handleAppContextMenu: (event: MouseEvent, app: AppEntry) => void;
}) {
  return (
    <article
      className={app.favorite ? "app-tile favorite" : "app-tile"}
      draggable
      onDragStart={() => setDraggingKey(appConfigKey(app))}
      onDragOver={(event) => event.preventDefault()}
      onDrop={() => void dropOnApp(app)}
      onDragEnd={() => setDraggingKey(null)}
      onContextMenu={(event) => handleAppContextMenu(event, app)}
    >
      {app.favorite && <span className="favorite-badge" aria-label="已收藏">★</span>}
      <button className="app-launch" onClick={() => activeDevice && launch(activeDevice, app)}>
        <AppIcon app={app} />
        <span className="app-label">{displayName(app)}</span>
      </button>
    </article>
  );
});
