// Dropping a widget's .zip on a sidebar or on Settings installs it: Vijver inspects it
// and offers it in Settings > Appearance > Sidebar (plugin_install.rs). Files dropped
// from Explorer reach Tauri, not the page, so this listens to the webview's drag-drop
// events. Create it while a component initialises.
import { call, isTauri } from "$lib/bridge";

const isZip = (path: string) => path.toLowerCase().endsWith(".zip");

export class ZipDrop {
  /** A .zip is being dragged over this window. */
  over = $state(false);

  constructor() {
    $effect(() => {
      if (!isTauri) return;
      let unlisten: (() => void) | undefined;
      let gone = false;
      import("@tauri-apps/api/webview")
        .then(({ getCurrentWebview }) =>
          getCurrentWebview().onDragDropEvent(({ payload: p }) => {
            if (p.type === "enter") this.over = p.paths.some(isZip);
            else if (p.type === "leave") this.over = false;
            else if (p.type === "drop") {
              this.over = false;
              if (p.paths.some(isZip)) call("plugin_zip_dropped", { paths: p.paths }).catch(console.warn);
            }
          }),
        )
        .then((u) => (gone ? u() : (unlisten = u)))
        .catch(console.warn);
      return () => {
        gone = true;
        unlisten?.();
      };
    });
  }
}
