<!-- Port of Pond's wifi/ panel (Panel, Networks, NetworkRow, Join, Connection, Details).
     Pages: networks → join (password) → status; networks → details.
     Windows-specific: SSIDs need Location access on Windows 11 24H2+; enterprise (802.1X)
     networks and "Add a network" go to Windows Settings. -->
<script lang="ts">
  import DeviceList from "./DeviceList.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import Field from "$lib/ui/Field.svelte";
  import { call } from "$lib/bridge";
  import { wifi, type WifiNetwork } from "$lib/services";
  import signal1 from "../../assets/pond/wifi/signal-1.svg";
  import signal2 from "../../assets/pond/wifi/signal-2.svg";
  import signal3 from "../../assets/pond/wifi/signal-3.svg";
  import lockIcon from "../../assets/pond/wifi/lock.svg";
  import ethernetIcon from "../../assets/pond/wifi/ethernet.svg";
  import addIcon from "../../assets/pond/wifi/add.svg";

  type Page = { kind: "networks" } | { kind: "join"; net: WifiNetwork } | { kind: "status" } | { kind: "details"; net: WifiNetwork };
  let page = $state<Page>({ kind: "networks" });
  let password = $state("");

  const w = $derived(wifi.value);
  const networks = $derived(w?.enabled ? w.networks : []);

  // Rescan while the panel is open (Windows also scans on its own every minute or so).
  $effect(() => {
    call("wifi_scan").catch(() => {});
    const t = setInterval(() => call("wifi_scan").catch(() => {}), 10_000);
    return () => clearInterval(t);
  });

  const settings = (pageName: string) => call("open_settings", { page: pageName }).catch(console.warn);

  function connect(net: WifiNetwork, pass?: string) {
    if (net.auth === "enterprise") return settings("network-wifi");
    page = { kind: "status" };
    call("wifi_connect", { ssid: net.ssid, password: pass ?? null }).catch(() => {});
  }

  function choose(net: WifiNetwork) {
    if (net.connected) page = { kind: "details", net };
    else if (net.secure && !net.known) {
      if (net.auth === "enterprise") return settings("network-wifi");
      password = "";
      page = { kind: "join", net };
    } else connect(net);
  }

  // Pond: close shortly after connecting; back to the password page after a bad password.
  let wasConnecting = false;
  $effect(() => {
    if (page.kind !== "status" || !w) return;
    if (w.phase === "connecting") wasConnecting = true;
    if (!wasConnecting) return;
    if (w.phase === "connected") {
      wasConnecting = false;
      const t = setTimeout(() => call("popup_close"), 1500);
      return () => clearTimeout(t);
    }
    if (w.phase === "failed" && w.statusText === "Incorrect password") {
      wasConnecting = false;
      const back = lastJoin;
      const t = setTimeout(() => back && (page = { kind: "join", net: back }), 1000);
      return () => clearTimeout(t);
    }
  });
  let lastJoin: WifiNetwork | null = null;
  $effect(() => {
    if (page.kind === "join") lastJoin = page.net;
  });

  const signal = (bars: number) => (bars >= 3 ? signal3 : bars === 2 ? signal2 : signal1);
  const authLabel: Record<string, string> = {
    open: "Open", psk: "WPA2 Personal", sae: "WPA3 Personal", owe: "Enhanced Open", wep: "WEP", enterprise: "Enterprise",
  };
  const emptyText = $derived(
    !w?.available ? "No Wi-Fi adapter found."
      : !w.enabled ? "Wifi is off."
      : w.locationBlocked ? "Windows only shows nearby networks to apps that have location access."
      : "Searching for networks…",
  );
</script>

{#if page.kind === "networks"}
  <DeviceList title="Wifi" height={306} empty={networks.length === 0 && !w?.wired} {emptyText}>
    {#snippet header()}
      <Toggle
        checked={!!w?.enabled}
        disabled={!w?.available}
        trackAlpha={0.12}
        label="Wifi"
        onchange={(enabled) => call("wifi_set_enabled", { enabled }).catch(console.warn)}
      />
    {/snippet}
    {#snippet rows()}
      {#if w?.wired}
        <div class="row static">
          <span class="lead"><Icon src={ethernetIcon} width={20} height={20} /></span>
          <span class="name">{w.wired.name}</span>
        </div>
      {/if}
      {#each networks as net (net.ssid)}
        <div class="row">
          <button
            class="hit"
            aria-label={net.ssid}
            onclick={() => choose(net)}
            oncontextmenu={(e) => (e.preventDefault(), (net.connected || net.known) && (page = { kind: "details", net }))}
          ></button>
          <span class="lead"><Icon src={signal(net.bars)} width={17.5} height={12.8} /></span>
          <span class="name" style:width="{net.connected ? 162 : 224}px">{net.ssid}</span>
          {#if net.secure && !net.connected}
            <span class="lock"><Icon src={lockIcon} width={16} height={16} /></span>
          {/if}
          {#if net.connected}
            <button class="disconnect" onclick={() => call("wifi_disconnect").catch(console.warn)}>Disconnect</button>
          {/if}
        </div>
      {/each}
      {#if w?.locationBlocked && w.enabled}
        <button class="row link" onclick={() => settings("privacy-location")}>
          <span class="name accent">Open location settings</span>
        </button>
      {/if}
    {/snippet}
    {#snippet footer()}
      <button class="row footer" onclick={() => settings("network-wifisettings")}>
        <span class="lead"><Icon src={addIcon} width={20} height={20} /></span>
        <span class="name big">Add a network</span>
      </button>
    {/snippet}
  </DeviceList>
{:else if page.kind === "join"}
  {@const net = page.net}
  <div class="join" style:height="{password.length > 0 ? 226 : 167}px">
    <button class="back" aria-label="Back" onclick={() => (page = { kind: "networks" })}>‹</button>
    <span class="join-title">Join “{net.ssid}”</span>
    <span class="field-label">Password</span>
    <div class="field"><Field bind:value={password} password placeholder="Enter password" autofocus onenter={() => password && connect(net, password)} /></div>
    {#if password.length > 0}
      <button class="connect" onclick={() => connect(net, password)}>Connect</button>
    {/if}
  </div>
{:else if page.kind === "status"}
  <div class="status" class:failed={w?.phase === "failed"}>
    <span>{w?.statusText || "Connecting…"}</span>
    {#if w?.phase === "failed" && w.statusText !== "Incorrect password"}
      <button class="status-back" onclick={() => (page = { kind: "networks" })}>Back to networks</button>
    {/if}
  </div>
{:else if page.kind === "details"}
  {@const shown = page.net}
  {@const net = w?.networks.find((n) => n.ssid === shown.ssid) ?? shown}
  <div class="details">
    <button class="back" aria-label="Back" onclick={() => (page = { kind: "networks" })}>‹</button>
    <span class="join-title">{net.ssid}</span>
    <dl>
      <dt>Status</dt><dd>{net.connected ? (w?.internet ? "Connected" : "Connected, no internet") : net.known ? "Saved" : "Not connected"}</dd>
      <dt>Security</dt><dd>{authLabel[net.auth] ?? net.auth}</dd>
      <dt>Signal</dt><dd>{net.signal}%</dd>
    </dl>
    <div class="actions">
      {#if net.connected}
        <button class="pill" onclick={() => call("wifi_disconnect").then(() => (page = { kind: "networks" }))}>Disconnect</button>
      {/if}
      {#if net.known}
        <button class="pill" onclick={() => call("wifi_forget", { ssid: net.ssid }).then(() => (page = { kind: "networks" }))}>Forget</button>
      {/if}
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
  .row:not(.static):hover {
    background: var(--drawer-row-hover);
  }
  .hit {
    position: absolute;
    inset: 0;
  }
  .lead {
    position: absolute;
    left: 12px;
    top: 12px;
    width: 20px;
    height: 20px;
    display: grid;
    place-items: center;
    pointer-events: none;
  }
  .name {
    position: absolute;
    left: 40px;
    top: 0;
    width: 224px;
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
  .name.accent {
    left: 12px;
    color: var(--accent);
  }
  .footer {
    opacity: 0.5;
  }
  .footer:hover {
    opacity: 1;
  }
  .lock {
    position: absolute;
    left: 272px;
    top: 14px;
    pointer-events: none;
  }
  .disconnect {
    position: absolute;
    left: 208px;
    top: 2px;
    width: 90px;
    height: 40px;
    border-radius: 10px;
    font: 500 13px/40px var(--font-ui);
    text-align: center;
    color: var(--text);
    opacity: 0.8;
  }
  .disconnect:hover {
    background: var(--control-hover);
    opacity: 1;
  }
  .join,
  .details {
    position: relative;
    width: 316px;
    color: var(--text);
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
  .join-title {
    position: absolute;
    left: 24px;
    top: 19.5px;
    width: 272px;
    font: 400 20px/28px var(--font-title);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .field-label {
    position: absolute;
    left: 19.5px;
    top: 74px;
    font: 500 15px/1 var(--font-ui);
  }
  .field {
    position: absolute;
    left: 19.5px;
    top: 102.5px;
  }
  .connect {
    position: absolute;
    left: 19.5px;
    top: 162.5px;
    width: 276px;
    height: 48px;
    border-radius: 100px;
    background: var(--accent);
    color: var(--on-accent);
    font: 500 15px/48px var(--font-ui);
    text-align: center;
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .connect:hover {
    background: var(--accent);
  }
  .status {
    width: 316px;
    min-height: 112px;
    padding: 20px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    text-align: center;
    color: var(--text);
    font: 400 20px/1.25 var(--font-title);
  }
  .status.failed {
    color: var(--accent);
  }
  .status-back {
    font: 500 13px/1 var(--font-ui);
    color: var(--text);
    opacity: 0.7;
  }
  .status-back:hover {
    opacity: 1;
  }
  .details {
    height: 228px;
  }
  dl {
    position: absolute;
    left: 20px;
    top: 66px;
    width: 276px;
    margin: 0;
    display: grid;
    grid-template-columns: auto 1fr;
    row-gap: 10px;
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
</style>
