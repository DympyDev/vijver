<!-- Port of Pond's bluetooth/ panel (Devices, Nearby, DeviceRow, Pairing, Details).
     Windows has no public API to connect/disconnect a paired classic device, so clicking
     a paired device opens Windows' Bluetooth settings (LE devices reconnect on their own). -->
<script lang="ts">
  import DeviceList from "./DeviceList.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import { call } from "$lib/bridge";
  import { bluetooth, type BtDevice } from "$lib/services";
  import btIcon from "../../assets/pond/bluetooth/bluetooth.svg";
  import searchIcon from "../../assets/pond/bluetooth/search.svg";
  import infoIcon from "../../assets/pond/bluetooth/info.svg";
  import checkIcon from "../../assets/pond/bluetooth/check.svg";
  import failedIcon from "../../assets/pond/bluetooth/failed.svg";
  import connecting1 from "../../assets/pond/bluetooth/connecting-1.svg";
  import connecting2 from "../../assets/pond/bluetooth/connecting-2.svg";
  import searching1 from "../../assets/pond/bluetooth/searching-1.svg";
  import searching2 from "../../assets/pond/bluetooth/searching-2.svg";
  import headphone from "../../assets/pond/bluetooth/headphone.svg";
  import speaker from "../../assets/pond/bluetooth/speaker.svg";
  import keyboard from "../../assets/pond/bluetooth/keyboard.svg";
  import mouse from "../../assets/pond/bluetooth/mouse.svg";
  import phone from "../../assets/pond/bluetooth/phone.svg";

  const icons: Record<string, string> = { bluetooth: btIcon, headphone, speaker, keyboard, mouse, phone };

  type Page = { kind: "devices" } | { kind: "nearby" } | { kind: "details"; dev: BtDevice };
  let page = $state<Page>({ kind: "devices" });
  const s = $derived(bluetooth.value);

  // Discovery runs only while the Nearby page is showing.
  $effect(() => {
    if (page.kind !== "nearby") return;
    call("bt_discover", { on: true }).catch(console.warn);
    return () => void call("bt_discover", { on: false }).catch(() => {});
  });

  const settings = () => call("bt_open_settings").catch(console.warn);
  async function pair(dev: BtDevice) {
    try {
      await call("bt_pair", { id: dev.id, name: dev.name });
      page = { kind: "devices" };
    } catch {}
  }
  let hovered = $state<string | null>(null);

  const emptyDevices = $derived(
    !s?.available ? "No Bluetooth adapter found."
      : !s.enabled ? "Bluetooth is off."
      : "No paired devices. Search nearby to pair a device.",
  );
</script>

{#snippet frames(a: string, b: string, size: number)}
  <span class="frames" style:width="{size}px" style:height="{size}px">
    <span class="f1"><Icon src={a} width={size} height={size} /></span>
    <span class="f2"><Icon src={b} width={size} height={size} /></span>
  </span>
{/snippet}

{#snippet deviceRow(dev: BtDevice, onclick: () => void, info: boolean)}
  {@const busy = s?.busy.includes(dev.id)}
  {@const failed = s?.failed.includes(dev.id)}
  <div class="row" role="presentation" onpointerenter={() => (hovered = dev.id)} onpointerleave={() => hovered === dev.id && (hovered = null)}>
    <button class="hit" aria-label={dev.name} title={dev.connected ? "" : "Connect from Windows Settings"} {onclick}></button>
    <span class="lead"><Icon src={icons[dev.icon] ?? btIcon} width={20} height={20} /></span>
    <span class="name" style:width="{hovered === dev.id ? 192 : 224}px">{dev.name}</span>
    {#if info && hovered === dev.id}
      <button class="info" aria-label="Details" onclick={() => (page = { kind: "details", dev })}>
        <Icon src={infoIcon} width={16} height={16} />
      </button>
    {/if}
    <span class="state">
      {#if busy}
        {@render frames(connecting1, connecting2, 16)}
      {:else if failed}
        <Icon src={failedIcon} width={16} height={16} />
      {:else}
        <span class="radio" class:on={dev.connected}>{#if dev.connected}<Icon src={checkIcon} width={12} height={12} />{/if}</span>
      {/if}
    </span>
  </div>
{/snippet}

{#if s?.pairing}
  <div class="pin">
    <span class="title">Pair with {s.pairing.name}?</span>
    <span class="hint">Check that this code is shown on the device.</span>
    <span class="code">{s.pairing.pin}</span>
    <div class="actions">
      <button class="pill" onclick={() => call("bt_pair_confirm", { accept: false })}>Cancel</button>
      <button class="pill primary" onclick={() => call("bt_pair_confirm", { accept: true })}>Pair</button>
    </div>
  </div>
{:else if page.kind === "devices"}
  <DeviceList
    title="Bluetooth"
    titleIcon={btIcon}
    height={292}
    empty={!s?.enabled || (s?.paired.length ?? 0) === 0}
    emptyText={emptyDevices}
    message={s?.errorText ?? ""}
  >
    {#snippet header()}
      <Toggle
        checked={!!s?.enabled}
        disabled={!s?.available}
        trackAlpha={0.12}
        label="Bluetooth"
        onchange={(enabled) => call("bt_set_enabled", { enabled }).catch(console.warn)}
      />
    {/snippet}
    {#snippet rows()}
      {#if s?.enabled}
        {#each s.paired as dev (dev.id)}
          {@render deviceRow(dev, settings, true)}
        {/each}
      {/if}
    {/snippet}
    {#snippet footer()}
      <button class="row footer" disabled={!s?.enabled} onclick={() => (page = { kind: "nearby" })}>
        <span class="lead"><Icon src={searchIcon} width={20} height={20} /></span>
        <span class="name big">Search nearby devices</span>
      </button>
    {/snippet}
  </DeviceList>
{:else if page.kind === "nearby"}
  <DeviceList
    title="Nearby devices"
    height={316}
    listTop={68}
    empty={(s?.nearby.length ?? 0) === 0}
    emptyText={!s?.enabled ? "Bluetooth is off." : s.discovering ? "Searching for devices…\nMake sure your device is in pairing mode." : "No nearby devices found."}
    message={s?.errorText ?? ""}
    onback={() => (page = { kind: "devices" })}
  >
    {#snippet header()}
      {#if s?.discovering}<span class="searching">{@render frames(searching1, searching2, 28)}</span>{/if}
    {/snippet}
    {#snippet rows()}
      {#each s?.nearby ?? [] as dev (dev.id)}
        {@render deviceRow(dev, () => pair(dev), false)}
      {/each}
    {/snippet}
  </DeviceList>
{:else if page.kind === "details"}
  {@const shown = page.dev}
  {@const dev = s?.paired.find((d) => d.id === shown.id) ?? shown}
  <div class="details">
    <button class="back" aria-label="Back" onclick={() => (page = { kind: "devices" })}>‹</button>
    <span class="dtitle"><Icon src={icons[dev.icon] ?? btIcon} width={20} height={20} />{dev.name}</span>
    <dl>
      <dt>Status</dt><dd>{dev.connected ? "Connected" : "Not connected"}</dd>
    </dl>
    <div class="actions">
      <button class="pill" onclick={settings}>Windows settings</button>
      <button class="pill" onclick={() => call("bt_unpair", { id: dev.id }).then(() => (page = { kind: "devices" }))}>Remove device</button>
    </div>
  </div>
{/if}

<style>
  .row {
    position: relative;
    display: block;
    width: 300px;
    height: 44px;
    border-radius: 12px;
    color: var(--text);
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .row:hover {
    background: var(--drawer-row-hover);
  }
  .row:disabled {
    opacity: 0.25 !important;
  }
  .hit {
    position: absolute;
    inset: 0;
  }
  .lead {
    position: absolute;
    left: 12px;
    top: 12px;
    pointer-events: none;
  }
  .name {
    position: absolute;
    left: 44px;
    top: 0;
    font: 500 13px/44px var(--font-ui);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    text-align: left;
    pointer-events: none;
  }
  .name.big {
    font-size: 15px;
  }
  .footer {
    opacity: 0.5;
  }
  .footer:hover {
    opacity: 1;
  }
  .info {
    position: absolute;
    left: 232px;
    top: 6px;
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    opacity: 0.6;
  }
  .info:hover {
    opacity: 1;
  }
  .state {
    position: absolute;
    left: 272px;
    top: 14px;
    width: 16px;
    height: 16px;
    pointer-events: none;
  }
  .radio {
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    border-radius: 8px;
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--panel-text) 30%, transparent);
    color: var(--surface);
  }
  .radio.on {
    background: var(--text);
    box-shadow: none;
  }
  .frames {
    position: relative;
    display: block;
  }
  .frames > span {
    position: absolute;
    inset: 0;
  }
  .f2 {
    animation: blink 800ms steps(1) infinite;
  }
  .f1 {
    animation: blink 800ms steps(1) 400ms infinite;
  }
  @keyframes blink {
    50% {
      opacity: 0;
    }
  }
  .searching {
    position: absolute;
    left: 25px;
  }
  .pin,
  .details {
    position: relative;
    width: 316px;
    color: var(--text);
  }
  .pin {
    height: 232px;
  }
  .title {
    position: absolute;
    left: 20px;
    top: 20px;
    width: 276px;
    font: 400 20px/1.2 var(--font-title);
  }
  .hint {
    position: absolute;
    left: 20px;
    top: 56px;
    font: 400 13px/1 var(--font-ui);
    opacity: 0.6;
  }
  .code {
    position: absolute;
    left: 20px;
    right: 20px;
    top: 86px;
    text-align: center;
    font: 400 39px/1 var(--font-title);
    letter-spacing: 4px;
  }
  .details {
    height: 170px;
  }
  .back {
    position: absolute;
    left: 6px;
    top: 16px;
    width: 18px;
    height: 32px;
    font: 400 24px/30px var(--font-ui);
    opacity: 0.6;
  }
  .back:hover {
    opacity: 1;
  }
  .dtitle {
    position: absolute;
    left: 26px;
    top: 19.5px;
    width: 270px;
    display: flex;
    gap: 8px;
    align-items: center;
    font: 400 20px/28px var(--font-title);
    white-space: nowrap;
    overflow: hidden;
  }
  dl {
    position: absolute;
    left: 20px;
    top: 66px;
    width: 276px;
    margin: 0;
    display: grid;
    grid-template-columns: auto 1fr;
    font: 500 13px/1 var(--font-ui);
  }
  dt {
    opacity: 0.6;
  }
  dd {
    margin: 0;
    text-align: right;
  }
  .actions {
    position: absolute;
    left: 20px;
    right: 20px;
    bottom: 20px;
    display: flex;
    gap: 8px;
  }
  .pill {
    flex: 1;
    height: 40px;
    border-radius: 100px;
    background: var(--drawer-fill);
    color: var(--text);
    font: 500 13px/40px var(--font-ui);
    text-align: center;
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .pill:hover {
    background: var(--drawer-hover);
  }
  .pill.primary {
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
