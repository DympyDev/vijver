<!-- A third-party widget (src-tauri/src/services/plugins.rs, docs/widget-api.md): its page
     in an iframe sandboxed to scripts only (an opaque origin: no Tauri IPC, no access to
     this page), served from the vwidget scheme. The widget talks to this card over
     postMessage (src-tauri/widget-sdk/vijver-widget.js); the card answers only the
     methods below, checks permissions from the manifest, and passes the widget its own
     settings, the theme and the collapsed state. Collapsed, Vijver shows the widget's
     icon and badge unless the manifest asks to draw that itself ("collapsed": "custom"). -->
<script lang="ts">
  import Card from "$lib/ui/Card.svelte";
  import { call, on } from "$lib/bridge";
  import { pluginBackends, plugins } from "$lib/services";
  import { themeTokens } from "$lib/theme/apply.svelte";
  import { cssVars } from "$lib/theme/derive";
  import { theme } from "$lib/services";
  import { collapseHeight, collapseWidth, lerp, ramp } from "$lib/motion";
  import { widgetSettings } from "./widgets";
  import { wantKeyboard } from "$lib/sidebar/keyboard";
  import { onDestroy } from "svelte";

  let { progress, id }: { progress: number; id: string } = $props();

  /** Where the vwidget scheme lives in a Tauri window on Windows. */
  const ORIGIN = "http://vwidget.localhost";

  const plugin = $derived(plugins.value?.widgets.find((w) => w.id === id && !w.error));
  const revision = $derived(plugins.value?.revision ?? 0);
  const custom = $derived(plugin?.collapsed === "custom");

  let iframe = $state<HTMLIFrameElement>();
  let reported = $state<number | null>(null);
  let badge = $state<string | null>(null);
  let started = $state(false);
  let failed = $state(false);

  // A reload (the widget's files changed) starts over.
  $effect(() => {
    void revision;
    started = false;
    failed = false;
    reported = null;
    badge = null;
    const t = setTimeout(() => !started && (failed = true), 6000);
    return () => clearTimeout(t);
  });

  const settings = $derived(widgetSettings(id));

  // The backend's latest state (plugin_backend.rs publishes it as plugin/<id>).
  let backendState = $state.raw<unknown>(null);
  $effect(() => {
    const name = `plugin/${id}`;
    let stop: (() => void) | undefined;
    let gone = false;
    on<unknown>(`state://${name}`, (v) => (backendState = v)).then((unlisten) => {
      if (gone) unlisten();
      else stop = unlisten;
      call<unknown>("state_get", { name }).then((v) => v !== null && backendState === null && (backendState = v)).catch(() => {});
    });
    return () => {
      gone = true;
      stop?.();
    };
  });
  const backendStatus = $derived(pluginBackends.value?.[id]);
  const collapsed = $derived(progress >= 0.56);
  const themePayload = $derived.by(() => {
    const css = getComputedStyle(document.documentElement);
    const fonts = {
      ui: css.getPropertyValue("--font-ui").trim() || "Segoe UI, sans-serif",
      title: css.getPropertyValue("--font-title").trim() || "Georgia, serif",
      clock: css.getPropertyValue("--font-clock-face").trim() || "Segoe UI, sans-serif",
    };
    const vars = `${cssVars(themeTokens.value)}; --font-ui: ${fonts.ui}; --font-title: ${fonts.title}; --font-clock: ${fonts.clock}`;
    return { vars, fonts, translucent: theme.value?.translucent ?? true };
  });

  function post(message: Record<string, unknown>) {
    iframe?.contentWindow?.postMessage({ vijver: 1, ...message }, "*");
  }
  // Keep a running widget current.
  $effect(() => {
    const data = $state.snapshot(settings);
    if (started) post({ event: "settings", data });
  });
  $effect(() => {
    const data = themePayload;
    if (started) post({ event: "theme", data });
  });
  $effect(() => {
    const data = collapsed;
    if (started) post({ event: "collapsed", data });
  });
  $effect(() => {
    const data = backendState;
    if (started) post({ event: "backend", data });
  });

  async function handle(method: string, params: Record<string, unknown>): Promise<unknown> {
    switch (method) {
      case "hello":
        started = true;
        failed = false;
        return { api: 3, settings: $state.snapshot(settings), theme: themePayload, collapsed, backend: backendState };
      case "setHeight": {
        const h = Number(params.height);
        if (!Number.isFinite(h)) throw new Error("height must be a number");
        reported = Math.max(32, Math.min(480, Math.round(h)));
        return null;
      }
      case "setBadge":
        badge = params.text == null ? null : String(params.text).slice(0, 4);
        return null;
      case "open": {
        if (!plugin?.permissions.open) throw new Error('needs "permissions": { "open": true } in widget.json');
        const url = String(params.url ?? "");
        if (!/^https?:\/\//i.test(url)) throw new Error("only http(s) links");
        return call("open_url", { url });
      }
      case "fetch":
        return call("plugin_fetch", {
          id,
          url: String(params.url ?? ""),
          method: typeof params.method === "string" ? params.method : null,
          headers: params.headers && typeof params.headers === "object" ? params.headers : null,
          body: typeof params.body === "string" ? params.body : null,
        });
      case "exec":
        return call("plugin_exec", {
          id,
          program: String(params.program ?? ""),
          args: Array.isArray(params.args) ? params.args.map(String) : [],
        });
      case "backend.call":
        if (!plugin?.permissions.backend) throw new Error('needs a "backend" in widget.json');
        return call("plugin_backend_call", {
          id,
          method: String(params.method ?? ""),
          params: params.params ?? null,
        });
      case "keyboard":
        // A field in the widget's frame has focus (or lost it).
        wantKeyboard(`frame:${id}`, params.on === true);
        return null;
      case "log":
        return call("plugin_log", { id, message: String(params.message ?? "") });
      case "storage.get":
        return call("plugin_storage_get", { id });
      case "storage.set":
        return call("plugin_storage_set", { id, value: params.value });
      default:
        throw new Error(`no method "${method}"`);
    }
  }

  // Only this card's own frame is listened to, and only well-formed requests.
  $effect(() => {
    const onMessage = (e: MessageEvent) => {
      if (!iframe || e.source !== iframe.contentWindow) return;
      const m = e.data;
      if (!m || m.vijver !== 1 || typeof m.id !== "number" || typeof m.method !== "string") return;
      const params = m.params && typeof m.params === "object" ? m.params : {};
      handle(m.method, params).then(
        (result) => post({ reply: m.id, result: result ?? null }),
        (err) => post({ reply: m.id, error: String(err?.message ?? err) }),
      );
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  });

  onDestroy(() => wantKeyboard(`frame:${id}`, false));

  const wp = $derived(collapseWidth(progress));
  const hp = $derived(collapseHeight(progress));
  const width = $derived(lerp(156, 48, wp));
  const expandedHeight = $derived(reported ?? plugin?.height ?? 80);
  const collapsedHeight = $derived(custom ? (reported ?? 48) : badge ? 64 : 48);
  // Room for the consent banner under the page while it waits for your OK.
  const banner = $derived(plugin?.consent === "pending" ? 28 : 0);
  const height = $derived(plugin ? lerp(expandedHeight + banner, collapsedHeight, hp) : 48);
  // Icon mode: the page fades out as the card narrows (it keeps running underneath).
  const pageOpacity = $derived(custom ? 1 : 1 - ramp(progress, 0, 0.3));
</script>

<Card {width} {height} radius={lerp(12, 16, wp)}>
  {#if !plugin}
    <span class="message">Widget "{id}" isn't available</span>
  {:else}
    {#key revision}
      <iframe
        bind:this={iframe}
        title={plugin.name}
        src="{ORIGIN}{plugin.entry}"
        sandbox="allow-scripts"
        referrerpolicy="no-referrer"
        style:width="{custom ? width : 156}px"
        style:height="{custom ? height : expandedHeight}px"
        style:opacity={pageOpacity}
        style:pointer-events={pageOpacity < 0.5 ? "none" : undefined}
      ></iframe>
    {/key}
    {#if !custom && collapsed}
      <div class="icon-mode" title={plugin.name}>
        {#if plugin.icon}
          <img src="{ORIGIN}{plugin.icon}" alt="" />
        {:else}
          <span class="initial">{plugin.name.slice(0, 1)}</span>
        {/if}
        {#if badge}<span class="badge">{badge}</span>{/if}
      </div>
    {/if}
    {#if plugin.consent === "pending" && !collapsed}
      <button class="consent" onclick={() => call("settings_open_page", { page: "sidebar" }).catch(console.warn)}>
        Needs permission · Review
      </button>
    {/if}
    {#if backendStatus?.status === "failed" && !collapsed}
      <span class="backend-failed" title={backendStatus.error}>Backend stopped: {backendStatus.error}</span>
    {/if}
    {#if failed && !started}
      <span class="message overlay">{plugin.name} didn't start</span>
    {/if}
  {/if}
</Card>

<style>
  iframe {
    position: absolute;
    left: 0;
    top: 0;
    border: none;
    background: transparent;
    color-scheme: dark;
  }
  .message {
    position: absolute;
    left: 14px;
    right: 12px;
    top: 16px;
    font-size: 12px;
    opacity: 0.6;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--sidebar-foreground);
  }
  .consent {
    position: absolute;
    left: 4px;
    right: 4px;
    bottom: 4px;
    height: 24px;
    border-radius: 8px;
    background: var(--status-warning);
    color: var(--on-status);
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .backend-failed {
    position: absolute;
    left: 10px;
    right: 10px;
    bottom: 6px;
    font-size: 11px;
    color: var(--status-danger);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .icon-mode {
    position: absolute;
    inset: 0;
    padding-top: 12px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    color: var(--sidebar-foreground);
  }
  .icon-mode img {
    width: 24px;
    height: 24px;
    object-fit: contain;
  }
  .initial {
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: calc(var(--control-roundness, 1) * 12px);
    background: var(--sidebar-button-selected);
    font-weight: 600;
    font-size: 13px;
  }
  .badge {
    font-size: 11px;
    font-weight: 600;
  }
</style>
