<!-- Docker: containers with a status dot and Docker's status line, running first;
     hover a row to start or stop it (src-tauri/src/services/docker.rs). When the engine
     isn't running, a button starts Docker Desktop. Collapsed: one dot per container. -->
<script lang="ts">
  import Card from "$lib/ui/Card.svelte";
  import { call } from "$lib/bridge";
  import { docker } from "$lib/services";
  import { collapseHeight, collapseWidth, lerp, ramp } from "$lib/motion";
  import { widgetSettings } from "./widgets";

  let { progress }: { progress: number } = $props();

  const opts = $derived(widgetSettings("docker"));
  const d = $derived(docker.value);
  const ok = $derived(d?.status === "ok");
  const all = $derived(d?.containers ?? []);
  const running = $derived(all.filter((c) => c.state === "running").length);
  const listed = $derived((opts.all ? all : all.filter((c) => c.state === "running")).slice(0, Math.round(Number(opts.rows))));

  let busy = $state<Record<string, boolean>>({});
  let hovered = $state<string | null>(null);
  let error = $state("");
  async function act(id: string, action: "start" | "stop") {
    busy = { ...busy, [id]: true };
    error = "";
    try {
      await call("docker_action", { id, action });
    } catch (e) {
      error = String(e);
      setTimeout(() => (error = ""), 4000);
    } finally {
      busy = { ...busy, [id]: false };
    }
  }
  let starting = $state(false);
  const startDesktop = () => {
    starting = true;
    call("docker_desktop_start").catch((e) => ((error = String(e)), (starting = false)));
  };
  $effect(() => {
    if (ok) starting = false;
  });

  const dot = (state: string) =>
    state === "running"
      ? "var(--status-good)"
      : state === "paused" || state === "restarting"
        ? "var(--status-warning)"
        : state === "dead"
          ? "var(--status-danger)"
          : "var(--sidebar-divider)";
  /** Docker's durations, compact: "30 seconds" → "30s", "About an hour" → "1h". */
  function compact(text: string) {
    const t = text.trim().toLowerCase();
    if (t.startsWith("less than a second")) return "<1s";
    const about = /^about an? (second|minute|hour|day|week|month|year)/.exec(t);
    const m = about ? ["1", about[1]] : /^(\d+) (second|minute|hour|day|week|month|year)/.exec(t)?.slice(1);
    if (!m) return text;
    const unit: Record<string, string> = { second: "s", minute: "m", hour: "h", day: "d", week: "w", month: "mo", year: "y" };
    return `${m[0]}${unit[m[1]]}`;
  }
  /** "Up 30 seconds" → "30s", "Up 2 hours (Paused)" → "2h", "Exited (0) 3 days ago" → "Exited". */
  const short = (status: string) => (status.startsWith("Up ") ? compact(status.slice(3).replace(/ \(.*\)$/, "")) : status.replace(/ \(.*$/, ""));
  /** Compose containers without their project prefix ("shop-api-1" → "api-1"); the full
   *  name stays in the tooltip. */
  function display(c: { name: string; project: string }) {
    for (const sep of ["-", "_"]) {
      const prefix = c.project + sep;
      if (c.project && c.name.startsWith(prefix) && c.name.length > prefix.length) return c.name.slice(prefix.length);
    }
    return c.name;
  }

  const wp = $derived(collapseWidth(progress));
  const hp = $derived(collapseHeight(progress));
  const collapsed = $derived(progress >= 0.56);
  const ROW = 30;
  const expandedHeight = $derived(ok ? 34 + Math.max(1, listed.length) * ROW + (error ? 20 : 0) : 48);
  const collapsedHeight = $derived(ok ? 30 + Math.max(1, listed.length) * 14 : 48);
  const height = $derived(lerp(expandedHeight, collapsedHeight, hp));
  const width = $derived(lerp(156, 48, wp));
  const detail = $derived(1 - ramp(progress, 0, 0.3));
</script>

<Card {width} {height} radius={lerp(12, 16, wp)}>
  {#if !ok}
    <button
      class="message"
      disabled={d?.status !== "stopped" || starting}
      onclick={startDesktop}
      title={d?.status === "stopped" ? "Docker isn't running: start Docker Desktop" : undefined}
    >
      <span class="led" style:background={d?.status === "stopped" ? "var(--status-warning)" : "var(--sidebar-divider)"}></span>
      <span class="text" style:opacity={detail}>
        {#if starting}Starting Docker…
        {:else if d?.status === "stopped"}Start Docker
        {:else if d?.status === "missing"}No Docker found
        {:else}Checking Docker…{/if}
      </span>
    </button>
  {:else if collapsed}
    <div class="compact" title="{running} of {all.length} containers running">
      <span class="count">{running}</span>
      {#each listed as c (c.id)}
        <span class="led" style:background={dot(c.state)} title="{c.name}: {c.status}"></span>
      {/each}
    </div>
  {:else}
    <div class="head" style:opacity={detail}>
      <span>Containers</span>
      <span class="sum" title="{running} of {all.length} containers running">{running} running</span>
    </div>
    {#if !listed.length}
      <span class="empty" style:opacity={detail}>{all.length ? "None running" : "No containers"}</span>
    {/if}
    {#each listed as c, i (c.id)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="row"
        style:top="{30 + i * ROW}px"
        style:opacity={detail}
        title="{c.name}{c.project ? ` (${c.project})` : ''}\n{c.image}\n{c.status}{c.ports ? `\n${c.ports}` : ''}"
        onpointerenter={() => (hovered = c.id)}
        onpointerleave={() => hovered === c.id && (hovered = null)}
      >
        <span class="led" style:background={dot(c.state)}></span>
        <span class="name">{display(c)}</span>
        {#if hovered === c.id || busy[c.id]}
          <button
            class="act"
            disabled={busy[c.id]}
            onclick={() => act(c.id, c.state === "running" ? "stop" : "start")}
          >
            {busy[c.id] ? "…" : c.state === "running" ? "Stop" : "Start"}
          </button>
        {:else}
          <span class="status">{short(c.status)}</span>
        {/if}
      </div>
    {/each}
    {#if error}<span class="error" title={error}>{error}</span>{/if}
  {/if}
</Card>

<style>
  .message {
    position: absolute;
    inset: 4px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding-left: 14px;
    border-radius: 12px;
    color: var(--sidebar-foreground);
    font-weight: 500;
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
  }
  .message:not(:disabled):hover {
    background: var(--install-hover);
  }
  .message:disabled {
    cursor: default;
  }
  .text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .led {
    width: 8px;
    height: 8px;
    flex: none;
    border-radius: calc(var(--control-roundness, 1) * 4px);
  }
  .head {
    position: absolute;
    left: 14px;
    right: 12px;
    top: 10px;
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-size: 11px;
    color: var(--sidebar-foreground);
    opacity: 0.6;
    white-space: nowrap;
  }
  .empty {
    position: absolute;
    left: 14px;
    top: 36px;
    font-size: 12px;
    opacity: 0.5;
  }
  .row {
    position: absolute;
    left: 4px;
    right: 4px;
    height: 28px;
    padding: 0 8px 0 10px;
    display: flex;
    align-items: center;
    gap: 8px;
    border-radius: 10px;
    color: var(--sidebar-foreground);
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .row:hover {
    background: var(--install-hover);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 13px;
    font-weight: 500;
  }
  .status {
    flex: none;
    max-width: 64px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 11px;
    opacity: 0.55;
  }
  .act {
    flex: none;
    height: 22px;
    padding: 0 9px;
    border-radius: calc(var(--control-roundness, 1) * 11px);
    background: var(--sidebar-button-selected);
    color: inherit;
    font-size: 11px;
    font-weight: 500;
  }
  .act:hover:not(:disabled) {
    background: var(--sidebar-button-hover);
  }
  .error {
    position: absolute;
    left: 14px;
    right: 12px;
    bottom: 6px;
    font-size: 11px;
    color: var(--status-danger);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .compact {
    position: absolute;
    inset: 0;
    padding-top: 9px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }
  .count {
    font-size: 12px;
    font-weight: 500;
    color: var(--sidebar-foreground);
  }
</style>
