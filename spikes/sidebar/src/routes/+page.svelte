<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { leopard } from "$lib/leopard.svelte";
  import { blurredWallpaper, type Backdrop } from "$lib/wallpaper";

  // Pond Theme.qml sizes (logical px).
  const MARGIN = 10, EXPANDED = 156, COLLAPSED = 48;

  let expanded = $state(true);
  let backdrop = $state<Backdrop | null>(null);
  let report = $state<any>(null);
  let error = $state("");
  let now = $state(new Date());

  const visible = $derived(
    leopard.workspaces.filter((w) => w.windows.length || w.name || w.index === leopard.active),
  );

  function initials(exe: string) {
    return (exe.replace(/\.exe$/i, "")[0] ?? "?").toUpperCase();
  }

  async function toggle() {
    expanded = !expanded;
  }

  // Reserve the new width once the CSS animation has finished (Pond does the same:
  // animate the cards, snap the exclusive zone).
  async function onCardTransitionEnd(e: TransitionEvent) {
    if (e.propertyName !== "width" || e.target !== e.currentTarget) return;
    report = await invoke("set_bar_width", { logical: MARGIN + (expanded ? EXPANDED : COLLAPSED) });
  }

  onMount(() => {
    const tick = setInterval(() => (now = new Date()), 1000);
    blurredWallpaper().then((b) => (backdrop = b)).catch((e) => (error = "wallpaper: " + e));
    leopard.start().catch((e) => (error = "lwm: " + e));
    return () => clearInterval(tick);
  });
</script>

<main
  class:collapsed={!expanded}
  style:--wall={backdrop ? `url(${backdrop.url})` : "none"}
  style:--wall-sharp={backdrop ? `url(${backdrop.sharp})` : "none"}
  style:--wall-size={backdrop ? `${backdrop.width}px ${backdrop.height}px` : "cover"}
>
  <div class="stack top">
    <section class="card clock" ontransitionend={onCardTransitionEnd}>
      <div class="time">{now.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}</div>
      {#if expanded}
        <div class="date">{now.toLocaleDateString([], { weekday: "short", day: "numeric", month: "short" })}</div>
      {/if}
    </section>

    <section class="card workspaces">
      {#each visible as ws (ws.index)}
        <div class="ws" class:active={ws.index === leopard.active}>
          <button class="ws-head" onclick={() => leopard.focusWorkspace(ws.index)} title={ws.name ?? ""}>
            <span class="num">{ws.index + 1}</span>
            {#if expanded}<span class="name">{ws.name ?? ""}</span>{/if}
          </button>
          <div class="grid">
            {#each ws.windows as hwnd (hwnd)}
              {@const w = leopard.windows[hwnd]}
              <button
                class="win"
                class:focused={hwnd === leopard.focused}
                title={w ? `${w.title} (${w.exe})` : String(hwnd)}
                onclick={() => leopard.focusWindow(hwnd, ws.index)}
              >{initials(w?.exe ?? "")}</button>
            {/each}
          </div>
        </div>
      {/each}
    </section>

    {#if expanded}
      <section class="card debug">
        <div>lwm: {leopard.status}</div>
        {#if error}<div class="err">{error}</div>{/if}
        {#if report}
          <div>bar {report.bar.right - report.bar.left}px · work L {report.work_area_before.left}→{report.work_area_after.left}</div>
        {/if}
        {#each leopard.log as line}<div class="ev">{line}</div>{/each}
      </section>
    {/if}
  </div>

  <div class="stack bottom">
    <section class="card controls">
      <button class="ctl" title="Wi-Fi (not in spike)">W</button>
      {#if expanded}
        <button class="ctl" title="Sound (not in spike)">S</button>
        <button class="ctl" title="Settings (not in spike)">⚙</button>
      {/if}
      <button class="ctl" onclick={toggle} title="Collapse">{expanded ? "«" : "»"}</button>
    </section>
  </div>
</main>

<style>
  :global(:root) {
    /* Pond "Daylight" tokens (themes/Daylight.qml + Unthemed.qml) */
    --card-fill: rgba(0, 0, 0, 0.12);
    --card-outline: rgb(249 239 255 / 0.1);
    --inner-outline: rgba(255, 255, 255, 0.2);
    --hover: rgba(255, 255, 255, 0.1);
    --active: rgba(255, 255, 255, 0.04);
    --fg: #f8f9f9;
    --accent: #cba6f7;
    --radius: 16px;
    --gap: 6px;
    font-family: "Onest", "Segoe UI Variable Text", "Segoe UI", sans-serif;
    color: var(--fg);
    font-size: 13px;
  }
  main {
    --card-w: 156px;
    height: 100vh;
    box-sizing: border-box;
    padding: 10px 0 10px 10px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    /* The strip itself looks like bare desktop, hiding columns that peek in behind it. */
    background: var(--wall-sharp) 0 0 / var(--wall-size) no-repeat fixed;
  }
  main.collapsed { --card-w: 48px; }
  .stack { display: flex; flex-direction: column; gap: var(--gap); }
  .card {
    width: var(--card-w);
    transition: width 180ms cubic-bezier(0.2, 0, 0, 1);
    box-sizing: border-box;
    border-radius: var(--radius);
    border: 1px solid var(--card-outline);
    overflow: hidden;
    /* The wallpaper slice behind this card, pre-blurred, plus Pond's card tint. */
    background:
      linear-gradient(var(--card-fill), var(--card-fill)),
      var(--wall) 0 0 / var(--wall-size) no-repeat fixed;
  }
  button { all: unset; cursor: default; }
  .clock { padding: 10px 14px; height: 58px; display: flex; flex-direction: column; justify-content: center; }
  .collapsed .clock { padding: 0; align-items: center; }
  .time { font-size: 20px; font-weight: 500; letter-spacing: -0.02em; white-space: nowrap; }
  .collapsed .time { font-size: 12px; }
  .date { opacity: 0.7; font-size: 12px; }
  .workspaces { padding: 8px 0; display: flex; flex-direction: column; gap: 6px; }
  .ws { padding: 4px 8px; border-radius: 12px; margin: 0 4px; }
  .ws.active { background: var(--active); outline: 1px solid var(--inner-outline); }
  .ws-head { display: flex; gap: 6px; align-items: center; padding: 2px 4px; font-size: 11px; opacity: 0.85; }
  .num { min-width: 16px; height: 16px; border-radius: 8px; background: #5b5b5b; display: grid; place-items: center; font-size: 10px; }
  .grid { display: grid; grid-template-columns: repeat(3, 40px); gap: 8px; padding: 4px 0; justify-content: center; }
  .collapsed .grid { grid-template-columns: 24px; gap: 4px; }
  .win {
    width: 40px; height: 40px; border-radius: 10px; display: grid; place-items: center;
    border: 1px solid var(--card-outline); font-weight: 600;
  }
  .collapsed .win { width: 24px; height: 24px; border-radius: 7px; font-size: 10px; }
  .win:hover, .ws-head:hover, .ctl:hover { background: var(--hover); }
  .win.focused { outline: 2px solid var(--accent); outline-offset: -2px; }
  .debug { padding: 8px 10px; font: 10px/1.35 "IBM Plex Mono", Consolas, monospace; opacity: 0.85; }
  .debug .ev { opacity: 0.6; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .err { color: #ffb4b4; }
  .controls { display: flex; justify-content: space-around; padding: 6px; height: 48px; align-items: center; }
  .collapsed .controls { flex-direction: column; height: auto; gap: 4px; }
  .ctl { width: 32px; height: 32px; border-radius: 10px; display: grid; place-items: center; }
</style>
