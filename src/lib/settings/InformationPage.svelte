<!-- Pond settings/information/Panel.qml: numbered rows (OS, host, board, CPU, GPU,
     memory, disk) with serif values, then a footer about Vijver and its origins. -->
<script lang="ts">
  import { call } from "$lib/bridge";

  type Info = { os: string; host: string; board: string; cpu: string; gpu: string; memory: string; disk: string; version: string };
  let info = $state<Info | null>(null);
  call<Info | null>("system_info").then((i) => (info = i)).catch(() => {});

  const rows = [
    { key: "os", label: "OS" },
    { key: "host", label: "Host" },
    { key: "board", label: "Board" },
    { key: "cpu", label: "CPU" },
    { key: "gpu", label: "GPU" },
    { key: "memory", label: "Memory" },
    { key: "disk", label: "Disk" },
  ] as const;
</script>

<div class="rows">
  {#each rows as r, i (r.key)}
    <div class="row">
      <span class="n">{i + 1}</span>
      <span class="label">{r.label}</span>
      <span class="value" title={info?.[r.key] ?? ""}>{info ? info[r.key] : "…"}</span>
    </div>
  {/each}
</div>

<footer>
  <p class="name">Vijver {info?.version ?? ""}</p>
  <p>A Windows port of the Butterfly Pond shell for use with LeopardWM. Design, motion, icons and colour schemes come from pond-interface, © Butterfly Interaction Inc., BSD-3-Clause. Not affiliated with or endorsed by Butterfly.</p>
</footer>

<style>
  .rows {
    padding: 10px 30px 0;
  }
  .row {
    height: 52px;
    display: flex;
    align-items: center;
    border-bottom: 1px solid var(--outline);
  }
  .row:last-child {
    border-bottom: none;
  }
  .n {
    width: 24px;
    height: 24px;
    flex: none;
    border-radius: 12px;
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--panel-text) 15%, transparent);
    display: grid;
    place-items: center;
    font: 600 12px/1 var(--font-mono);
    letter-spacing: -0.22px;
    color: color-mix(in srgb, var(--panel-text) 50%, transparent);
  }
  .label {
    width: 76px;
    margin-left: 30px;
    flex: none;
    font-size: 15px;
    font-weight: 500;
    opacity: 0.6;
  }
  .value {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font: 400 18px/1.2 var(--font-title);
  }
  footer {
    margin: 18px 30px 0;
    padding: 18px 20px;
    border-radius: 12px;
    box-shadow: inset 0 0 0 1px var(--outline);
    font-size: 13px;
    line-height: 18px;
  }
  footer p {
    margin: 0;
    opacity: 0.6;
  }
  footer .name {
    margin-bottom: 6px;
    font: 400 20px/1.2 var(--font-title);
    opacity: 1;
  }
</style>
