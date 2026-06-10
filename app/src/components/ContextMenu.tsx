import type { AppContextMenu } from "../utils";

export function ContextMenu({
  menu,
  onToggleFavorite,
  onEditAlias,
  onRefreshOne,
  onCopyPackage,
  onClose,
}: {
  menu: AppContextMenu;
  onToggleFavorite: (app: AppContextMenu["app"]) => void;
  onEditAlias: (app: AppContextMenu["app"]) => void;
  onRefreshOne: (app: AppContextMenu["app"]) => void;
  onCopyPackage: (pkg: string) => void;
  onClose: () => void;
}) {
  return (
    <div
      className="context-menu"
      style={{ left: menu.x, top: menu.y }}
      onClick={(event) => event.stopPropagation()}
    >
      <button onClick={() => { onClose(); onToggleFavorite(menu.app); }}>
        {menu.app.favorite ? "☆ 取消收藏" : "★ 收藏"}
      </button>
      <button onClick={() => { onClose(); onEditAlias(menu.app); }}>✎ 改名</button>
      <hr />
      <button onClick={() => { onClose(); onRefreshOne(menu.app); }}>
        刷新图标
      </button>
      <hr />
      <button onClick={() => {
        const pkg = menu.app.packageName;
        onClose();
        onCopyPackage(pkg);
      }}>
        查看包名
      </button>
    </div>
  );
}
