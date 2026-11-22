<!-- Port of Pond's minimap/Map.qml for LeopardWM: one row per workspace with a 3-wide
     carousel of window icons that keeps the workspace's last-focused window in view.
     Collapsed: numbered rows, the active one listing its windows vertically.
     Window icons drag to another slot or workspace (moved on drop; LeopardWM can't
     preview it live). Reordering whole workspaces isn't possible with LeopardWM yet. -->
<script lang="ts">
  import Card from "$lib/ui/Card.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import WindowIcon from "$lib/minimap/WindowIcon.svelte";
  import { call } from "$lib/bridge";
  import { appIcon } from "$lib/icons.svelte";
  import { theme, workspaces, type WmWindow, type WmWorkspace } from "$lib/services";
  import { useSidebar } from "$lib/sidebar/context.svelte";
  import { collapseHeight, collapseWidth, lerp } from "$lib/motion";
  import plusIcon from "../../assets/pond/navigation/plus.svg";
  import { widgetSettings } from "./widgets";

  let { progress }: { progress: number } = $props();
  const ctx = useSidebar();

  // Theme.qml workspace metrics.
  const CONTROL = 40, GAP = 8, PITCH = CONTROL + GAP, ROW_GAP = 10, ROW_PITCH = CONTROL + ROW_GAP;
  const PAD = 10, COLUMNS = 3;
  const opts = $derived(widgetSettings("workspaces"));
  // Pond keeps room for three rows; [widgets.workspaces] min_rows changes that.
  const MIN_ROWS = $derived(Math.max(1, Math.min(9, Math.round(Number(opts.min_rows)))));
  const MIN_HEIGHT = $derived(PAD * 2 + MIN_ROWS * CONTROL + (MIN_ROWS - 1) * ROW_GAP);
  const C_CONTROL = 32, C_PITCH = 40, C_HEADER = 37;

  const wp = $derived(collapseWidth(progress));
  const hp = $derived(collapseHeight(progress));
  const collapsed = $derived(progress >= 0.56);
  const translucent = $derived(theme.value?.translucent ?? true);

  const monitor = $derived.by(() => {
    const ms = workspaces.value?.monitors ?? [];
    return ms.find((m) => m.device === ctx.monitor) ?? ms[0];
  });

  // LeopardWM has 9 fixed workspaces; show the ones in use (windows, a name, or active)
  // plus one empty "new workspace" row, like niri's trailing empty workspace in Pond.
  type Row = WmWorkspace & { active: boolean; creation: boolean };
  const rows = $derived.by((): Row[] => {
    if (!monitor) return [];
    const used = monitor.workspaces.filter((w) => w.windows.length || w.name || w.index === monitor.active);
    const spare = opts.spare_row ? monitor.workspaces.find((w) => !used.includes(w)) : undefined;
    return [...used, ...(spare ? [spare] : [])]
      .sort((a, b) => a.index - b.index)
      .map((w) => ({ ...w, active: w.index === monitor.active, creation: w === spare }));
  });
  const monitorHasWindows = $derived(rows.some((r) => r.windows.length > 0));

  // Carousel start per workspace, kept between updates (Pond: updateWindowStart).
  const memory = new Map<number, { start: number; first: number | null }>();
  function windowStart(row: Row): number {
    const m = memory.get(row.index) ?? { start: 0, first: null };
    const ids = row.windows.map((w) => w.hwnd);
    const first = ids.indexOf(m.first ?? -1);
    let start = first < 0 ? m.start : first;
    const active = ids.indexOf(row.activeWindow ?? -1);
    if (active >= 0) start = Math.max(active - COLUMNS + 1, Math.min(start, active));
    start = Math.max(0, Math.min(start, ids.length - COLUMNS));
    memory.set(row.index, { start, first: ids[start] ?? null });
    return start;
  }

  const expandedHeight = $derived(
    rows.length <= MIN_ROWS ? MIN_HEIGHT : PAD * 2 + rows.length * CONTROL + (rows.length - 1) * ROW_GAP,
  );
  const collapsedTarget = (r: Row) =>
    (r.active && r.windows.length ? C_HEADER + r.windows.length * C_PITCH - GAP + 4 : 41) + GAP;
  const collapsedHeight = $derived(rows.reduce((h, r) => h + collapsedTarget(r), 0) + 4);
  const height = $derived(lerp(expandedHeight, collapsedHeight, hp));
  const width = $derived(lerp(156, 48, wp));

  let cardHover = $state(false);
  let hoveredRow = $state(-1);

  const focusWorkspace = (index: number) => call("wm_focus_workspace", { index }).catch(console.warn);
  const focusWindow = (hwnd: number) => call("wm_focus_window", { hwnd }).catch(console.warn);
  // Pond's PlusButton: go to that workspace and open the launcher, so whatever gets
  // launched opens there (LeopardWM places new windows on the active workspace).
  const addOn = (index: number) =>
    call("wm_focus_workspace", { index })
      .then(() => call("launcher_show"))
      .catch(console.warn);

  // ---- drag and drop (Pond minimap/DragSession.qml) ----
  // Drag a window icon to another slot or workspace row; on release Vijver asks
  // LeopardWM to move it there (wm_move_window). LeopardWM can't move windows live
  // while dragging (Pond previews the move in niri's overview), so it happens on drop.
  type Drag = {
    win: WmWindow;
    fromRow: number;
    fromSlot: number;
    grabX: number;
    grabY: number;
    x: number;
    y: number;
    dest: { row: number; slot: number } | null;
    settling: boolean;
  };
  let drag = $state<Drag | null>(null);
  let pressed: { win: WmWindow; row: number; slot: number; sx: number; sy: number } | null = null;
  let suppressClick = false;
  let layer = $state<HTMLDivElement>();
  const VIEWPORT_X = 10 + PAD; // the carousel viewport's left edge inside .expanded

  function local(e: PointerEvent) {
    const r = layer!.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }
  /** Where an icon of `row` sits, given the row's carousel start (Pond rowOffset/slot math). */
  const slotX = (row: Row, slot: number) => VIEWPORT_X + (slot - windowStart(row)) * PITCH;

  function destination(x: number, y: number): Drag["dest"] {
    const r = Math.floor((y - PAD + ROW_GAP / 2) / ROW_PITCH);
    if (r < 0 || r >= rows.length || x < 0 || x > width + 10) return null;
    const row = rows[r];
    const others = row.windows.filter((w) => w.hwnd !== drag?.win.hwnd).length;
    const slot = Math.floor((x - VIEWPORT_X + windowStart(row) * PITCH + GAP / 2) / PITCH);
    return { row: r, slot: Math.max(0, Math.min(others, slot)) };
  }

  function down(e: PointerEvent, win: WmWindow, row: number, slot: number) {
    if (e.button !== 0 || progress !== 0 || drag) return;
    const p = local(e);
    const el = e.currentTarget as HTMLElement;
    pressed = { win, row, slot, sx: p.x, sy: p.y };
    el.setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    const p = local(e);
    if (!drag && pressed && Math.hypot(p.x - pressed.sx, p.y - pressed.sy) >= 6) {
      drag = {
        win: pressed.win,
        fromRow: pressed.row,
        fromSlot: pressed.slot,
        grabX: CONTROL / 2, // the lifted icon rides centred under the pointer
        grabY: CONTROL / 2,
        x: p.x,
        y: p.y,
        dest: null,
        settling: false,
      };
    }
    if (drag && !drag.settling) {
      drag.x = p.x;
      drag.y = p.y;
      drag.dest = destination(p.x, p.y);
    }
  }
  function up() {
    const press = pressed;
    pressed = null;
    if (drag?.settling) return;
    // Handle the click here: with the pointer captured by the slot, the icon button
    // may not get its own click (and must not get it after a drag).
    suppressClick = true;
    setTimeout(() => (suppressClick = false), 0);
    if (!drag) {
      if (press) focusWindow(press.win.hwnd);
      return;
    }
    const d = drag.dest;
    const noop = !d || (d.row === drag.fromRow && d.slot === drag.fromSlot);
    if (noop) {
      drag = null;
      return;
    }
    // Snap the lifted icon into its slot while LeopardWM catches up.
    const row = rows[d.row];
    drag.settling = true;
    drag.x = slotX(row, d.slot) + drag.grabX;
    drag.y = PAD + d.row * ROW_PITCH + drag.grabY;
    const hwnd = drag.win.hwnd;
    call("wm_move_window", { hwnd, workspace: row.index, slot: d.slot })
      .catch(console.warn)
      .finally(() => (drag = null));
  }

  /** Display position of window `i` in `row` while dragging: the dragged one leaves a
   *  hole that closes up, and the destination row opens a gap at the drop slot. */
  function shown(r: number, row: Row, i: number) {
    if (!drag) return i;
    const src = r === drag.fromRow ? drag.fromSlot : -1;
    const compact = src >= 0 && i > src ? i - 1 : i;
    return compact + (drag.dest?.row === r && compact >= drag.dest.slot ? 1 : 0);
  }
</script>

{#if workspaces.value && !workspaces.value.available}
  <Card {width} height={48}>
    <div class="offline" style:opacity={collapsed ? 0 : 0.6}>LeopardWM isn't running</div>
  </Card>
{:else}
  <Card {width} {height} radius={translucent ? lerp(12, 16, wp) : 16} clip={collapsed} shrink>
    {#if !collapsed}
      <!-- Pond's expandedLayer starts 10 px left of the card so the workspace numbers
           can sit in the screen-edge gutter. -->
      <div
        class="expanded"
        class:dragging={!!drag}
        bind:this={layer}
        role="presentation"
        onpointerenter={() => (cardHover = true)}
        onpointerleave={() => ((cardHover = false), (hoveredRow = -1))}
      >
        {#each rows as row, r (row.index)}
          {@const start = windowStart(row)}
          {@const slots = Math.max(COLUMNS, row.windows.length + 1)}
          <div
            class="row"
            role="presentation"
            style:top="{PAD + r * ROW_PITCH}px"
            onpointerenter={() => (hoveredRow = row.index)}
          >
            <div class="indicator" class:on={row.active || drag?.dest?.row === r} style:width="{width - 10}px"></div>
            <button class="row-hit" aria-label="Workspace {row.index + 1}" onclick={() => focusWorkspace(row.index)}></button>
            <div class="viewport" style:left="{10 + lerp(PAD, 8, wp)}px">
              <div
                class="carousel"
                class:animate={progress === 0}
                style:transform="translateX({-start * PITCH * (1 - wp)}px)"
              >
                {#each { length: slots } as _, i}
                  {@const win = row.windows[i]}
                  {@const isAdd = i === row.windows.length}
                  {@const plus = isAdd && progress === 0 && (hoveredRow === row.index || (!monitorHasWindows && row.creation))}
                  {@const size = lerp(CONTROL, 32, wp)}
                  <!-- svelte-ignore a11y_no_static_element_interactions -->
                  <div
                    class="slot"
                    class:lifted={!!win && drag?.win.hwnd === win.hwnd}
                    style:left="{(win ? shown(r, row, i) : i) * PITCH * (1 - wp)}px"
                    style:width="{size}px"
                    style:height="{size}px"
                    onpointerdown={(e) => win && down(e, win, r, i)}
                    onpointermove={move}
                    onpointerup={up}
                    onpointercancel={up}
                    onclickcapture={(e) => suppressClick && (e.stopPropagation(), e.preventDefault())}
                  >
                    {#if win}
                      <WindowIcon {win} {size} onactivate={focusWindow} />
                    {:else if i === 0 && row.active && !row.windows.length}
                      <div class="empty-active"></div>
                    {:else}
                      <div class="dot" style:opacity={plus ? 0 : 1}></div>
                    {/if}
                    {#if isAdd}
                      <button
                        class="plus"
                        class:revealed={plus && !drag}
                        aria-label="Open on this workspace"
                        onclick={(e) => (e.stopPropagation(), addOn(row.index))}
                      >
                        <Icon src={plusIcon} width={16} height={16} />
                      </button>
                    {/if}
                  </div>
                {/each}
              </div>
            </div>
            {#if cardHover}
              <button class="number" onclick={() => focusWorkspace(row.index)}>{row.index + 1}</button>
            {/if}
          </div>
        {/each}
        {#each { length: Math.max(0, MIN_ROWS - rows.length) } as _, f}
          <div class="filler" style:top="{PAD + (rows.length + f) * ROW_PITCH}px" style:left="{10 + PAD}px">
            {#each { length: COLUMNS } as _}<div class="slot static"><div class="dot"></div></div>{/each}
          </div>
        {/each}
        {#if drag?.dest && !drag.settling}
          {@const d = drag.dest}
          <!-- Pond: a dashed (classic) or tinted (translucent) circle where it'll land. -->
          <div
            class="drop"
            class:dashed={!translucent}
            style:left="{slotX(rows[d.row], d.slot)}px"
            style:top="{PAD + d.row * ROW_PITCH}px"
          ></div>
        {/if}
        {#if drag}
          <div class="ghost" class:settling={drag.settling} style:left="{drag.x - drag.grabX}px" style:top="{drag.y - drag.grabY}px">
            <WindowIcon win={drag.win} size={CONTROL} />
          </div>
        {/if}
      </div>
    {:else}
      <div class="collapsed" style:padding-top="{lerp(PAD, 4, hp)}px">
        {#each rows as row (row.index)}
          {@const target = collapsedTarget(row)}
          <button class="crow" style:height="{lerp(ROW_PITCH, target, hp)}px" onclick={() => focusWorkspace(row.index)}>
            <span class="cbg" class:on={row.active}></span>
            <span class="cnum" class:on={row.active}>{String(row.index + 1).padStart(2, "0")}</span>
            {#if row.active}
              {#each row.windows as win, i (win.hwnd)}
                <span class="cwin" style:top="{C_HEADER * hp + i * C_PITCH * hp}px">
                  <WindowIcon {win} size={C_CONTROL} onactivate={focusWindow} />
                </span>
              {/each}
            {:else if row.windows.length}
              <span class="dots">
                {#each row.windows.slice(0, 4) as win (win.hwnd)}
                  <span class="appdot" style:background={appIcon(win.iconKey)?.tint ?? "var(--workspace-placeholder-color)"}></span>
                {/each}
              </span>
            {/if}
          </button>
        {/each}
      </div>
    {/if}
  </Card>
{/if}

<style>
  .offline {
    padding: 15px 16px;
    font-size: 12px;
    white-space: nowrap;
  }
  .expanded {
    position: absolute;
    left: -10px;
    top: 0;
    right: 0;
    bottom: 0;
    overflow: hidden;
  }
  .row {
    position: absolute;
    left: 0;
    right: 0;
    height: 40px;
  }
  .indicator {
    position: absolute;
    left: 15px;
    top: -5px;
    height: 50px;
    border-radius: 10px;
    background: transparent;
    transition: background-color 180ms var(--hover-easing);
  }
  .indicator.on {
    background: var(--workspace-active-indicator-color);
  }
  .row-hit {
    position: absolute;
    left: 10px;
    top: -5px;
    width: 156px;
    height: 50px;
  }
  .viewport {
    position: absolute;
    top: 0;
    width: 136px; /* 3 x 40 + 2 x 8 */
    height: 40px;
    overflow: hidden;
    pointer-events: none;
  }
  .carousel {
    position: absolute;
    inset: 0;
  }
  .carousel.animate {
    transition: transform 220ms var(--motion);
  }
  .slot {
    position: absolute;
    top: 0;
    display: grid;
    place-items: center;
    pointer-events: auto;
  }
  .slot > :global(*) {
    grid-area: 1 / 1;
  }
  .dragging .slot {
    transition: left 110ms var(--hover-easing);
  }
  .slot.lifted {
    opacity: 0;
  }
  .drop {
    position: absolute;
    width: 40px;
    height: 40px;
    border-radius: calc(var(--control-roundness, 1) * 50%);
    background: var(--workspace-drop-fill);
    box-shadow: inset 0 0 0 1px var(--workspace-drop-stroke);
    pointer-events: none;
    transition: left 110ms var(--hover-easing), top 110ms var(--hover-easing);
  }
  .drop.dashed {
    box-shadow: none;
    border: 1px dashed var(--workspace-drop-stroke);
  }
  .ghost {
    position: absolute;
    z-index: 50;
    width: 40px;
    height: 40px;
    pointer-events: none;
    cursor: grabbing;
  }
  .ghost.settling {
    transition: left 110ms var(--hover-easing), top 110ms var(--hover-easing);
  }
  .ghost :global(.win) {
    background: var(--workspace-drag-background);
    box-shadow: 0 6px 16px rgb(0 0 0 / 0.35);
  }
  .slot.static {
    position: relative;
    width: 40px;
    height: 40px;
  }
  .dot {
    width: 4px;
    height: 4px;
    border-radius: 2px;
    background: var(--workspace-placeholder-color);
    transition: opacity var(--hover-duration) var(--hover-easing);
  }
  .empty-active {
    width: 100%;
    height: 100%;
    border-radius: calc(var(--control-roundness, 1) * 50%);
    background: var(--workspace-launcher-active);
    box-shadow: inset 0 0 0 1px var(--workspace-active-ring);
  }
  .plus {
    width: 100%;
    height: 100%;
    border-radius: calc(var(--control-roundness, 1) * 50%);
    display: grid;
    place-items: center;
    color: var(--sidebar-foreground);
    box-shadow: inset 0 0 0 1px var(--workspace-icon-outline);
    opacity: 0;
    scale: 0.65;
    pointer-events: none;
    transition:
      opacity var(--hover-duration) var(--hover-easing),
      scale var(--hover-duration) var(--hover-easing),
      background-color var(--hover-duration) var(--hover-easing);
  }
  .plus.revealed {
    opacity: 1;
    scale: 1;
    pointer-events: auto;
  }
  .plus:hover {
    background: var(--workspace-control-hover);
    box-shadow: none;
  }
  .number {
    position: absolute;
    left: 3px;
    top: 10px;
    width: 14px;
    height: 20px;
    border-radius: 10px;
    display: grid;
    place-items: center;
    background: var(--workspace-number-background);
    color: var(--workspace-number-text);
    font: 500 11px/1 var(--font-mono);
    letter-spacing: 0.11px;
    z-index: 3;
    transition: background-color 120ms var(--hover-easing);
  }
  .number:hover {
    background: var(--workspace-number-drag-background);
  }
  .filler {
    position: absolute;
    display: flex;
    gap: 8px;
  }
  .collapsed {
    display: flex;
    flex-direction: column;
    width: 48px;
  }
  .crow {
    position: relative;
    flex: none;
    width: 48px;
  }
  .cbg {
    position: absolute;
    left: 4px;
    top: 0;
    width: 40px;
    bottom: 8px;
    border-radius: 12px;
    background: var(--workspace-collapsed-active);
    opacity: 0;
    transition: opacity 180ms var(--hover-easing);
  }
  .cbg.on,
  .crow:hover .cbg {
    opacity: 1;
  }
  .cnum {
    position: absolute;
    left: 0;
    right: 0;
    top: 12px;
    text-align: center;
    font: 400 13px/1 var(--font-mono);
    opacity: 0.5;
    transition: opacity 180ms var(--hover-easing);
  }
  .cnum.on {
    opacity: 1;
  }
  .cwin {
    position: absolute;
    left: 8px;
  }
  .dots {
    position: absolute;
    left: 0;
    right: 0;
    top: 29px;
    display: flex;
    justify-content: center;
    gap: 2px;
  }
  .appdot {
    width: 4px;
    height: 4px;
    border-radius: 2px;
  }
</style>
