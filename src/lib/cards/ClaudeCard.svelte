<!-- Claude Code: recent sessions (src-tauri/src/services/claude.rs reads Claude Code's
     own transcripts) with their title, project and branch, and what they're doing:
     working, needs your approval (exact, with Vijver's Claude Code hooks installed),
     waiting on a tool or approval (inferred without hooks), your turn, or idle.
     Collapsed: one dot per session. Clicking a session brings its window to the
     front, or resumes it in a terminal once it has ended (claude_open). -->
<script lang="ts">
  import Card from "$lib/ui/Card.svelte";
  import { call } from "$lib/bridge";
  import { claude } from "$lib/services";
  import { collapseHeight, collapseWidth, lerp, ramp } from "$lib/motion";
  import { widgetSettings } from "./widgets";

  let { progress }: { progress: number } = $props();

  const opts = $derived(widgetSettings("claude"));
  const c = $derived(claude.value);
  const sessions = $derived((c?.sessions ?? []).filter((s) => opts.idle || s.state !== "idle"));

  const LABEL: Record<string, string> = {
    working: "Working",
    approval: "Needs approval",
    tool: "Tool or approval",
    done: "Your turn",
    idle: "Idle",
  };
  const COLOR: Record<string, string> = {
    working: "var(--accent)",
    approval: "var(--status-warning)",
    tool: "var(--status-warning)",
    done: "var(--accent)",
    idle: "var(--sidebar-divider)",
  };
  const waiting = (state: string) => state === "done" || state === "tool" || state === "approval";
  const attention = $derived(sessions.filter((s) => waiting(s.state)).length);

  // Relative times for tooltips, refreshed each minute.
  let now = $state(Date.now());
  $effect(() => {
    const id = setInterval(() => (now = Date.now()), 60_000);
    return () => clearInterval(id);
  });
  function ago(ms: number) {
    const m = Math.round((now - ms) / 60_000);
    return m < 1 ? "just now" : m < 60 ? `${m} min ago` : `${Math.round(m / 60)} h ago`;
  }

  /** Why the last click couldn't open a session, shown for a few seconds. */
  let error = $state("");
  const wp = $derived(collapseWidth(progress));
  const hp = $derived(collapseHeight(progress));
  const collapsed = $derived(progress >= 0.56);
  const ROW = 44;
  const expandedHeight = $derived(30 + Math.max(1, sessions.length) * ROW + 4 + (error ? 18 : 0));
  const collapsedHeight = $derived(16 + Math.max(1, sessions.length) * 16);
  const height = $derived(c ? lerp(expandedHeight, collapsedHeight, hp) : 48);
  const width = $derived(lerp(156, 48, wp));
  const detail = $derived(1 - ramp(progress, 0, 0.3));
  let timer: ReturnType<typeof setTimeout> | undefined;
  async function open(id: string) {
    try {
      await call("claude_open", { id });
      error = "";
    } catch (e) {
      error = String(e);
      clearTimeout(timer);
      timer = setTimeout(() => (error = ""), 4000);
    }
  }

  const tip = (s: (typeof sessions)[number]) =>
    `${s.title}\n${[s.project, s.branch].filter(Boolean).join(" · ")}\n${LABEL[s.state]}, ${ago(s.updated)}${s.exact ? "" : " (inferred)"}\nClick to open`;
</script>

<Card {width} {height} radius={lerp(12, 16, wp)}>
  {#if !c}
    <span class="message">Looking for Claude Code…</span>
  {:else if collapsed}
    <div class="compact">
      {#each sessions as s (s.id)}
        <button class="dot-button" title={tip(s)} aria-label="Open {s.title}" onclick={() => open(s.id)}>
          <span class="dot" class:pulse={s.state === "working" || s.state === "tool" || s.state === "approval"} style:background={COLOR[s.state]}></span>
        </button>
      {:else}
        <span class="dot" title="No recent Claude Code sessions"></span>
      {/each}
    </div>
  {:else}
    <div class="head" style:opacity={detail}>
      <span>Claude Code</span>
      {#if attention}<span class="sum" title="Sessions that finished or wait for a tool or your approval">{attention} waiting</span>{/if}
    </div>
    {#if !c.available}
      <span class="empty" style:opacity={detail}>Claude Code isn't set up here</span>
    {:else if !sessions.length}
      <span class="empty" style:opacity={detail}>No recent sessions</span>
    {/if}
    {#each sessions as s, i (s.id)}
      <button class="row" style:top="{28 + i * ROW}px" style:opacity={detail} title={tip(s)} onclick={() => open(s.id)}>
        <span class="dot" class:pulse={s.state === "working" || s.state === "tool" || s.state === "approval"} style:background={COLOR[s.state]}></span>
        <div class="lines">
          <span class="title">{s.title}</span>
          <span class="meta">
            <span class="state" class:strong={waiting(s.state)}>{LABEL[s.state]}</span>
            {#if s.project}· {s.project}{/if}{#if s.branch}&nbsp;· {s.branch}{/if}
          </span>
        </div>
      </button>
    {/each}
    {#if error}<span class="error" title={error}>{error}</span>{/if}
  {/if}
</Card>

<style>
  .message,
  .empty {
    position: absolute;
    left: 14px;
    right: 12px;
    font-size: 12px;
    opacity: 0.55;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--sidebar-foreground);
  }
  .message {
    top: 16px;
  }
  .empty {
    top: 34px;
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
  .sum {
    color: var(--accent);
    opacity: 1;
  }
  .row {
    position: absolute;
    left: 4px;
    right: 4px;
    height: 40px;
    padding: 0 8px 0 10px;
    display: flex;
    align-items: center;
    gap: 9px;
    border-radius: 10px;
    color: var(--sidebar-foreground);
    text-align: left;
    cursor: pointer;
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .row:hover {
    background: var(--install-hover);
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
  .dot-button {
    display: grid;
    place-items: center;
    width: 20px;
    height: 16px;
    border-radius: 6px;
  }
  .dot-button:hover {
    background: var(--install-hover);
  }
  .lines {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .title,
  .meta {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .title {
    font-size: 12.5px;
    font-weight: 500;
  }
  .meta {
    font-size: 10.5px;
    opacity: 0.55;
  }
  .state.strong {
    color: var(--accent);
  }
  .dot {
    width: 8px;
    height: 8px;
    flex: none;
    border-radius: calc(var(--control-roundness, 1) * 4px);
    background: var(--sidebar-divider);
  }
  .dot.pulse {
    animation: pulse 1.4s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }
  .compact {
    position: absolute;
    inset: 0;
    padding-top: 12px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }
</style>
