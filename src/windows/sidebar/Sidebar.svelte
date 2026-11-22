<!-- Port of Pond's Sidebar.qml layout: a top stack of cards from config, and the
     bottom controls. One instance per monitor. -->
<script lang="ts">
  import { Tween } from "svelte/motion";
  import { call } from "$lib/bridge";
  import { config, sidebar } from "$lib/services";
  import { MOTION, SIZE } from "$lib/motion";
  import { useTheme } from "$lib/theme/apply.svelte";
  import { BackdropState } from "$lib/theme/backdrop.svelte";
  import { registry } from "$lib/cards/registry";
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
  const backdrop = new BackdropState();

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

  const cards = $derived(
    (config.value?.sidebar.cards ?? [])
      .map((name) => ({ name, entry: registry[name] }))
      .filter((c): c is { name: string; entry: NonNullable<typeof c.entry> } => !!c.entry),
  );
  const bd = $derived(backdrop.value);

  // Pond's input mask: only the two stacks take clicks; the gap between them passes
  // through to the windows behind (shell::sidebar_input_region). Some slack keeps
  // things that poke out of a stack (slider bubble, "Copy'd" tag) drawn and clickable.
  let topStack: HTMLDivElement;
  let bottomStack: HTMLDivElement;
  $effect(() => {
    let sent = [-1, -1];
    let frame = 0;
    const report = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        const topEnd = Math.ceil(topStack.getBoundingClientRect().bottom + 8);
        const bottomStart = Math.floor(bottomStack.getBoundingClientRect().top - 24);
        if (topEnd === sent[0] && bottomStart === sent[1]) return;
        sent = [topEnd, bottomStart];
        call("sidebar_input_region", { topEnd, bottomStart }).catch(() => {});
      });
    };
    const observer = new ResizeObserver(report);
    observer.observe(topStack);
    observer.observe(bottomStack);
    window.addEventListener("resize", report);
    report();
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", report);
      cancelAnimationFrame(frame);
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
  style:--backdrop-blurred={bd ? `url(${bd.blurred})` : "none"}
  style:--backdrop-size={bd ? `${bd.width}px ${bd.height}px` : "cover"}
  style:padding="{SIZE.outerMargin}px 0 {SIZE.outerMargin}px {SIZE.outerMargin}px"
>
  <div class="stack top" bind:this={topStack}>
    {#each cards as { name, entry } (name)}
      <entry.component progress={progress.current} {...entry.props} />
    {/each}
    {#if inlineFeedback === "keyboard" && keyboard.value}
      <Card width={156} height={20 + 28 * keyboard.value.layouts.length} radius={12}>
        <KeyboardLayouts layouts={keyboard.value.layouts} index={keyboard.value.index} />
      </Card>
    {/if}
  </div>
  <div class="stack" bind:this={bottomStack}>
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
</style>
