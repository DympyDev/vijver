<!-- Port of Pond's Sidebar.qml layout: a top stack of cards from config, and a bottom
     stack of cards above the controls. One instance per monitor. -->
<script lang="ts">
  import { Tween } from "svelte/motion";
  import { call } from "$lib/bridge";
  import { config, sidebar } from "$lib/services";
  import { MOTION, SIZE, ramp } from "$lib/motion";
  import { themeTokens, useTheme } from "$lib/theme/apply.svelte";
  import { BackdropState } from "$lib/theme/backdrop.svelte";
  import { registry, type CardEntry } from "$lib/cards/registry";
  import PluginCard from "$lib/cards/PluginCard.svelte";
  import { dropKeyboard, keyboardActive, typeable, wantKeyboard } from "$lib/sidebar/keyboard";
  import { plugins } from "$lib/services";
  import { ZipDrop } from "$lib/widgetDrop.svelte";
  import BottomControls from "$lib/sidebar/BottomControls.svelte";
  import { provideSidebar } from "$lib/sidebar/context.svelte";
  import { audio, brightness, feedback, keyboard, popup, settings, wifi } from "$lib/services";
  import Card from "$lib/ui/Card.svelte";
  import BrightnessIndicator from "$lib/feedback/BrightnessIndicator.svelte";
  import KeyboardLayouts from "$lib/feedback/KeyboardLayouts.svelte";
  import ScreenshotPreview from "$lib/sidebar/ScreenshotPreview.svelte";
  import wifiIcon from "../../assets/pond/wifi.svg";
  import noInternetIcon from "../../assets/pond/wifi/no-internet.svg";
  import disconnectedIcon from "../../assets/pond/wifi/disconnected.svg";
  import ethernetIcon from "../../assets/pond/wifi/ethernet.svg";
  import ethernetNoInternetIcon from "../../assets/pond/wifi/ethernet-no-internet.svg";

  useTheme();
  const ctx = provideSidebar();
  // A widget's .zip dragged over the sidebar: outline the cards; dropping it opens
  // Settings to install it.
  const drop = new ZipDrop();

  // A panel counts as open (button highlighted) only if it was opened from this sidebar.
  const openHere = $derived(popup.value?.monitor === ctx.label ? popup.value?.name : null);
  const toggle = (name: string) => call("popup_toggle", { name }).catch(console.warn);

  // Pond wifi/State.qml statusIcon.
  const networkIcon = $derived.by(() => {
    const w = wifi.value;
    if (!w) return { src: wifiIcon, w: 13.9972, h: 10.2141 };
    if (w.wired) return { src: w.internet ? ethernetIcon : ethernetNoInternetIcon, w: 14, h: 14 };
    if (w.connected) return w.internet ? { src: wifiIcon, w: 13.9972, h: 10.2141 } : { src: noInternetIcon, w: 14, h: 14 };
    return { src: disconnectedIcon, w: 14, h: 14 };
  });
  const backdrop = new BackdropState(() => ({
    enabled: themeTokens.value["card-backdrop"] === "wallpaper",
    blur: Number(themeTokens.value["card-blur"] ?? 24),
    saturation: Number(themeTokens.value["card-saturation"] ?? 1),
  }));
  const bd = $derived(backdrop.value);

  // 0 = expanded, 1 = collapsed (Pond's collapseProgress).
  const progress = new Tween(0, { duration: MOTION.duration, easing: MOTION.easing });
  let first = true;
  $effect(() => {
    const s = sidebar.value;
    if (!s) return;
    const target = s.expanded ? 0 : 1;
    if (first) {
      first = false;
      progress.set(target, { duration: 0 });
      return;
    }
    progress.set(target).then(() => call("sidebar_settled", { expanded: s.expanded }));
  });

  type Placed = { name: string; entry: CardEntry; fold: boolean };
  const stacks = $derived.by(() => {
    const s = config.value?.sidebar;
    const top = s?.cards ?? [];
    // A name listed twice in config.toml shows once, in the first place it's listed (a
    // duplicate would break the list).
    const seen = new Set<string>();
    const fold = new Set(s?.hide_collapsed ?? []);
    const place = (names: string[]) =>
      names.flatMap((name): Placed[] => {
        if (seen.has(name)) return [];
        seen.add(name);
        // A built-in card, or a usable third-party widget with that id.
        const entry =
          registry[name] ??
          (plugins.value?.widgets.some((w) => w.id === name && !w.error) ? ({ component: PluginCard, props: { id: name } } as CardEntry) : null);
        return entry ? [{ name, entry, fold: fold.has(name) }] : [];
      });
    return { top: place(top), bottom: place(s?.bottom ?? []) };
  });

  // Cards set to hide while collapsed fade, then fold their height away (and the gap
  // after them), and come back the same way on expanding. Fully folded they're
  // display: none, so they leave the window region; they stay mounted, so a widget's
  // frame doesn't reload on every expand.
  const fade = $derived(1 - ramp(progress.current, 0, 0.35));
  const folded = $derived(ramp(progress.current, 0.1, 0.7));

  // The sidebar window exists only where its cards are (shell::sidebar_region): every
  // element marked data-region (cards, the screenshot, the slider's value bubble while
  // shown) becomes a rounded rectangle of the window region. Outside it clicks pass
  // through to the windows behind, and glass themes' blur stays inside the cards.
  let root: HTMLElement;
  $effect(() => {
    let sent = "";
    let frame = 0;
    const resize = new ResizeObserver(() => report());
    const report = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        const elements = [...root.querySelectorAll<HTMLElement>("[data-region]")];
        resize.disconnect();
        const shapes = elements.flatMap((el) => {
          resize.observe(el);
          const b = el.getBoundingClientRect();
          if (b.width < 1 || b.height < 1) return [];
          const r = Math.min(parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0, b.width / 2, b.height / 2);
          return [{ x: b.left, y: b.top, w: b.width, h: b.height, r }];
        });
        const key = JSON.stringify(shapes);
        if (key === sent) return;
        sent = key;
        call("sidebar_region", { shapes }).catch(() => {});
      });
    };
    // Cards move when one above them grows, animate on collapse, and come and go.
    const mutations = new MutationObserver(report);
    mutations.observe(root, { subtree: true, childList: true, attributes: true, attributeFilter: ["data-region", "style", "class"] });
    window.addEventListener("resize", report);
    report();
    return () => {
      resize.disconnect();
      mutations.disconnect();
      window.removeEventListener("resize", report);
      cancelAnimationFrame(frame);
    };
  });

  // Keyboard input ($lib/sidebar/keyboard.ts): the sidebar takes focus while one of its
  // text fields has focus. The page gets no focus events while the sidebar doesn't have
  // focus (which is always, until it takes it), so it checks right after every press
  // (the field may appear a moment later, like the Stopwatch label's), and four times a
  // second (programmatic focus, and fields removed without a blur).
  $effect(() => {
    const check = () => wantKeyboard("page", typeable(document.activeElement));
    const soon = () => [0, 30, 100, 250].forEach((ms) => setTimeout(check, ms));
    document.addEventListener("pointerdown", soon, true);
    const onBlur = () => {
      // Focus moving into a widget's frame isn't leaving the sidebar.
      if (document.activeElement instanceof HTMLIFrameElement) return;
      if (!keyboardActive()) return;
      // Another window took focus: end typing here.
      (document.activeElement as HTMLElement | null)?.blur();
      dropKeyboard();
    };
    document.addEventListener("focusin", check);
    document.addEventListener("focusout", () => setTimeout(check, 50));
    window.addEventListener("blur", onBlur);
    const poll = setInterval(check, 250);
    return () => {
      document.removeEventListener("pointerdown", soon, true);
      document.removeEventListener("focusin", check);
      window.removeEventListener("blur", onBlur);
      clearInterval(poll);
      dropKeyboard();
    };
  });

  // Feedback drawn inside this (expanded) sidebar; otherwise the osd window shows it.
  const inlineFeedback = $derived.by(() => {
    const f = feedback.value;
    return f?.inline && f.monitor === ctx.label && progress.current < 0.56 ? f.kind : null;
  });
  const out = $derived(audio.value?.output);
  const setVolume = (volume: number) => call("audio_set_volume", { kind: "output", volume }).catch(console.warn);
</script>

<main
  bind:this={root}
  class:dropping={drop.over}
  style:--backdrop-blurred={bd ? `url(${bd.blurred})` : "none"}
  style:--backdrop-size={bd ? `${bd.width}px ${bd.height}px` : "cover"}
  style:padding="{SIZE.outerMargin}px 0 {SIZE.outerMargin}px {SIZE.outerMargin}px"
>
  {#snippet placed({ entry, fold }: Placed)}
    {#if fold}
      <div
        class="fold"
        class:folding={folded > 0}
        style:grid-template-rows="{1 - folded}fr"
        style:opacity={fade}
        style:margin-bottom="calc(var(--sidebar-card-gap) * {-folded})"
        style:display={folded >= 1 ? "none" : undefined}
      >
        <div class="fold-inner"><entry.component progress={progress.current} {...entry.props} /></div>
      </div>
    {:else}
      <entry.component progress={progress.current} {...entry.props} />
    {/if}
  {/snippet}

  <div class="stack top">
    {#each stacks.top as card (card.name)}
      {@render placed(card)}
    {/each}
    {#if inlineFeedback === "keyboard" && keyboard.value}
      <Card width={156} height={20 + 28 * keyboard.value.layouts.length} radius={12}>
        <KeyboardLayouts layouts={keyboard.value.layouts} index={keyboard.value.index} />
      </Card>
    {/if}
  </div>
  <div class="stack">
    {#each stacks.bottom as card (card.name)}
      {@render placed(card)}
    {/each}
    <ScreenshotPreview progress={progress.current} />
    {#if inlineFeedback === "brightness"}
      <Card width={156} height={36} radius={16}>
        <BrightnessIndicator value={brightness.value?.value ?? 0} />
      </Card>
    {/if}
    <BottomControls
      progress={progress.current}
      {networkIcon}
      selected={{ wifi: openHere === "wifi", sound: openHere === "audio", settings: !!settings.value?.open && settings.value.monitor === ctx.label }}
      onWifi={() => toggle("wifi")}
      onSound={() => toggle("audio")}
      onSettings={() => call("settings_toggle").catch(console.warn)}
      onCollapse={() => call("sidebar_toggle")}
      volume={out?.available ? { value: out.volume, muted: out.muted } : undefined}
      volumeFeedback={inlineFeedback === "volume"}
      onVolume={setVolume}
    />
  </div>
</main>

<style>
  main {
    height: 100vh;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    /* Transparent like Pond's: LeopardWM columns scroll in behind the sidebar and show
       around the cards (which carry their own blurred-wallpaper backdrop). */
    background: transparent;
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: var(--sidebar-card-gap);
  }
  /* Lets the minimap give up height before the bottom controls are pushed off-screen. */
  .stack.top {
    min-height: 0;
    flex: 0 1 auto;
    margin-bottom: var(--sidebar-card-gap);
  }
  .dropping :global(.card) {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .fold {
    display: grid;
    flex: none;
  }
  .fold-inner {
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  /* Clip only while folding: some cards draw past their edge (clip=false). */
  .fold.folding .fold-inner {
    overflow: hidden;
  }
</style>
