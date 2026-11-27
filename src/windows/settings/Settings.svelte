<!-- Port of Pond's settings/Window.qml (src-tauri/src/shell/settings.rs): a dimmed
     full-monitor overlay with the category cards and session buttons revealed in a
     shuffled stagger, the power-mode selector on the right edge, and pages as a
     centred modal. Escape goes back a page, then closes; clicking the dim closes. -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { settings } from "$lib/services";
  import { useTheme } from "$lib/theme/apply.svelte";
  import CategoryButton from "$lib/settings/CategoryButton.svelte";
  import SessionButton from "$lib/settings/SessionButton.svelte";
  import ProfileSelector from "$lib/settings/ProfileSelector.svelte";
  import Modal from "$lib/settings/Modal.svelte";
  import AppearancePage from "$lib/settings/AppearancePage.svelte";
  import SidebarPage from "$lib/settings/SidebarPage.svelte";
  import ThemeEditor from "$lib/settings/ThemeEditor.svelte";
  import SystemPage from "$lib/settings/SystemPage.svelte";
  import InformationPage from "$lib/settings/InformationPage.svelte";
  import UpdatesBadge from "$lib/settings/UpdatesBadge.svelte";
  import { picking } from "$lib/settings/picking";
  import { ZipDrop } from "$lib/widgetDrop.svelte";
  import appearanceIcon from "../../assets/pond/settings/appearance.svg";
  import bluetoothIcon from "../../assets/pond/settings/bluetooth.svg";
  import systemIcon from "../../assets/pond/settings/system.svg";
  import informationIcon from "../../assets/pond/settings/information.svg";
  import lockIcon from "../../assets/pond/lock.svg";
  import sleepIcon from "../../assets/pond/settings/sleep.svg";
  import restartIcon from "../../assets/pond/settings/restart.svg";
  import powerIcon from "../../assets/pond/settings/power.svg";

  useTheme();

  const categories = [
    { slot: 0, x: 0, y: 0, name: "Appearance", page: "appearance", icon: appearanceIcon, box: [48, 48], size: [48, 48] },
    { slot: 1, x: 274, y: 0, name: "Bluetooth", page: "", icon: bluetoothIcon, box: [30, 48], size: [30, 48] },
    { slot: 2, x: 0, y: 274, name: "System", page: "system", icon: systemIcon, box: [48, 48], size: [42, 36] },
    { slot: 3, x: 274, y: 274, name: "Information", page: "information", icon: informationIcon, box: [48, 48], size: [48, 48] },
  ] as const;
  const sessions = [
    { slot: 4, y: 0, action: "lock", name: "Lock screen", icon: lockIcon, hover: "var(--session-lock)", control: "var(--session-lock-control)" },
    { slot: 5, y: 137, action: "sleep", name: "Sleep", icon: sleepIcon, hover: "var(--session-sleep)", control: "var(--session-sleep-control)" },
    { slot: 6, y: 274, action: "restart", name: "Restart", icon: restartIcon, hover: "var(--session-restart)", control: "var(--session-restart-control)" },
    { slot: 7, y: 411, action: "shutdown", name: "Power off", icon: powerIcon, hover: "var(--session-power)", control: "var(--session-power-control)", dot: true },
  ] as const;
  const titles: Record<string, string> = { appearance: "Appearance", system: "System", information: "Information", "theme-editor": "Theme editor", sidebar: "Sidebar" };
  let editorTarget = $state<{ id: string | null; base: string }>({ id: null, base: "daylight" });

  const open = $derived(settings.value?.open ?? false);
  // Drop a widget's .zip anywhere on Settings to install it (Appearance > Sidebar).
  const drop = new ZipDrop();
  let page = $state("");
  let history: string[] = [];

  // Pond: cards appear one by one in a random order, 28 ms apart.
  let step = $state(-1);
  let ranks = $state<number[]>([]);
  let timer: ReturnType<typeof setInterval> | undefined;
  function reveal() {
    clearInterval(timer);
    const order = Array.from({ length: 8 }, (_, i) => i);
    for (let i = order.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [order[i], order[j]] = [order[j], order[i]];
    }
    ranks = order;
    step = -1;
    requestAnimationFrame(() => {
      step = 0;
      timer = setInterval(() => (step >= 7 ? clearInterval(timer) : step++), 28);
    });
  }

  let lastRevision = -1;
  $effect(() => {
    const s = settings.value;
    if (!s || s.revision === lastRevision) return;
    lastRevision = s.revision;
    if (s.open) {
      page = s.page;
      history = [];
      if (!s.page) reveal();
    } else {
      // Unmount the page so e.g. the theme editor drops its unsaved preview.
      page = "";
      history = [];
    }
  });

  const close = () => call("settings_close").catch(console.warn);
  function openPage(p: string) {
    history.push(page);
    page = p;
  }
  function back() {
    if (!history.length && !page) return close();
    if (!history.length) {
      page = "";
      reveal();
      return;
    }
    page = history.pop()!;
    if (!page) reveal();
  }
  function navigate(uri: string) {
    if (uri === "vijver:config") call("open_config").catch(console.warn);
    else call("open_settings", { page: uri.replace("ms-settings:", "") }).catch(console.warn);
    close();
  }

  let height = $state(800);
  let backdrop: HTMLDivElement;
  let center: HTMLDivElement;
</script>

<svelte:window
  bind:innerHeight={height}
  onblur={() => {
    // The colour picker and Windows dialogs opened from Settings aren't leaving it.
    if (picking.active) return;
    if ((document.activeElement as HTMLInputElement | null)?.type !== "color") close();
  }}
  onkeydown={(e) => {
    if (e.key === "Escape") page ? back() : close();
  }}
/>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
  class="overlay"
  class:open
  bind:this={backdrop}
  onclick={(e) => (e.target === backdrop || e.target === center) && close()}
>
  <div class="dim"></div>

  <div class="center" bind:this={center}>
    {#if !page}
      <div class="composition">
        {#each categories as c (c.slot)}
          <div style:position="absolute" style:left="{c.x}px" style:top="{c.y}px">
            <CategoryButton
              name={c.name}
              icon={c.icon}
              box={[c.box[0], c.box[1]]}
              size={[c.size[0], c.size[1]]}
              revealed={open && step >= ranks[c.slot]}
              onclick={() => (c.page ? openPage(c.page) : call("settings_bluetooth").catch(console.warn))}
            />
          </div>
        {/each}
        {#each sessions as s (s.slot)}
          <div style:position="absolute" style:left="548px" style:top="{s.y}px">
            <SessionButton
              name={s.name}
              icon={s.icon}
              hover={s.hover}
              control={s.control}
              dot={"dot" in s}
              revealed={open && step >= ranks[s.slot]}
              onclick={() => call("settings_session", { action: s.action }).catch(console.warn)}
            />
          </div>
        {/each}
      </div>
    {:else}
      <div class="page" class:shown={open}>
        <Modal title={titles[page] ?? page} maxHeight={Math.max(200, height - 70)} width={page === "theme-editor" ? 900 : 580} onback={back}>
          {#if page === "appearance"}
            <AppearancePage onnavigate={navigate} onedit={(t) => ((editorTarget = t), openPage("theme-editor"))} onpage={openPage} />
          {:else if page === "theme-editor"}
            {#key editorTarget}<ThemeEditor target={editorTarget} onclose={back} />{/key}
          {:else if page === "sidebar"}
            <SidebarPage />
          {:else if page === "system"}
            <SystemPage onnavigate={navigate} />
          {:else if page === "information"}
            <InformationPage />
          {/if}
        </Modal>
      </div>
    {/if}
  </div>

  {#if !page}
    <div class="profiles" class:shown={open}>
      <ProfileSelector />
    </div>
    <div class="updates" class:shown={open}>
      <UpdatesBadge />
    </div>
  {/if}
  {#if drop.over}
    <div class="drop-hint">Drop to install this widget</div>
  {/if}
</div>

<style>
  :global(body) {
    background: transparent;
    overflow: hidden;
  }
  .overlay {
    position: fixed;
    inset: 0;
  }
  .drop-hint {
    position: absolute;
    left: 50%;
    top: 40px;
    translate: -50% 0;
    padding: 10px 18px;
    border-radius: calc(var(--panel-radius, 8px) * 1.5);
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 500;
    pointer-events: none;
  }
  .dim {
    position: absolute;
    inset: 0;
    background: var(--overlay-tint);
    opacity: 0;
    pointer-events: none;
    transition: opacity 180ms cubic-bezier(0.33, 1, 0.68, 1);
  }
  .open .dim {
    opacity: var(--overlay-opacity);
  }
  .center {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
  }
  .composition {
    position: relative;
    width: 675px;
    height: 538px;
  }
  .page {
    opacity: 0;
    scale: 0.96;
    transition:
      opacity 180ms cubic-bezier(0.33, 1, 0.68, 1),
      scale 180ms cubic-bezier(0.33, 1, 0.68, 1);
  }
  .page.shown {
    opacity: 1;
    scale: 1;
  }
  .profiles {
    position: absolute;
    right: 10px;
    top: 50%;
    translate: 0 -50%;
    opacity: 0;
    transition: opacity 180ms cubic-bezier(0.33, 1, 0.68, 1);
  }
  .profiles.shown {
    opacity: 1;
  }
  .updates {
    position: absolute;
    left: 50%;
    bottom: 15px;
    translate: -50% 0;
    opacity: 0;
    transition: opacity 180ms cubic-bezier(0.33, 1, 0.68, 1);
  }
  .updates.shown {
    opacity: 1;
  }
</style>
