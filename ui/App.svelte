<script lang="ts">
  import { onMount } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { open } from "@tauri-apps/plugin-dialog";
  import {
    isPermissionGranted,
    requestPermission,
    sendNotification,
  } from "@tauri-apps/plugin-notification";
  import QRCode from "qrcode";
  import {
    ArrowLeftRight,
    Radio,
    History,
    SlidersHorizontal,
    Laptop,
    Smartphone,
    FolderOpen,
    Upload,
    ArrowUpRight,
    Link,
    Check,
    X,
    File,
    Download,
    Pause,
    Play,
    ShieldCheck,
    QrCode,
    ChevronRight,
  } from "lucide-svelte";
  type Peer = {
    id: string;
    name: string;
    platform: string;
    ticket: string;
    fingerprint: string;
  };
  type Local = {
    sender_id: string;
    ticket: string;
    fingerprint: string;
    directory: string;
  };
  type Row = {
    id: string;
    name: string;
    direction: string;
    status: string;
    done: number;
    total: number;
    error: string;
    path?: string;
    ticket?: string;
    speed?: number;
    stamp?: number;
  };
  type Offer = [string, string, { name: string; size: number }];
  const native = isTauri(),
    tabs = ["Transfer", "History", "Settings"],
    icons = [Radio, History, SlidersHorizontal];
  let page = "Transfer",
    device = localStorage.getItem("device") || "My device",
    theme = localStorage.getItem("theme") || "system",
    directory = localStorage.getItem("directory") || "",
    notify = localStorage.getItem("notify") === "true";
  let local: Local | null = null,
    peers: Peer[] = [],
    pending: string[] = JSON.parse(localStorage.getItem("pending") || "[]"),
    offers: Offer[] = [],
    rows: Row[] = (
      JSON.parse(localStorage.getItem("outbox") || "[]") as Row[]
    ).map((r) => ({
      ...r,
      status: r.status === "paused" ? "paused" : "interrupted",
    })),
    past: Row[] = JSON.parse(localStorage.getItem("history") || "[]");
  let notice = "",
    sheet = "",
    code = "",
    qr = "",
    selected: Peer | null = null,
    dragging = false,
    confirmed = "",
    locking = false;
  $: localStorage.setItem("pending", JSON.stringify(pending));
  function saveOutbox() {
    localStorage.setItem(
      "outbox",
      JSON.stringify(rows.filter((r) => r.path && r.ticket)),
    );
  }
  function resumeInterrupted() {
    if (local && document.visibilityState === "visible")
      for (const r of rows.filter((r) => r.status === "interrupted"))
        void send(r);
  }
  function modal(node: HTMLDialogElement) {
    node.showModal();
  }
  $: document.documentElement.dataset.theme = theme;
  const base = (s: string) => s.split(/[\\/]/).pop() || s;
  const bytes = (n: number) => {
    if (!n) return "0 B";
    const i = Math.min(4, Math.floor(Math.log(n) / Math.log(1024)));
    return (
      (n / 1024 ** i).toFixed(i ? 1 : 0) +
      " " +
      ["B", "KB", "MB", "GB", "TB"][i]
    );
  };
  function upsert(r: Row) {
    const old = rows.find((x) => x.id === r.id);
    const dt = Date.now() - (old?.stamp || Date.now());
    rows = [
      {
        ...old,
        ...r,
        speed: dt > 0 && old ? ((r.done - old.done) * 1000) / dt : 0,
        stamp: Date.now(),
      },
      ...rows.filter((x) => x.id !== r.id),
    ];
  }
  function finish(r: Row) {
    offers = offers.filter((x) => x[0] !== r.id);
    rows = rows.filter((x) => x.id !== r.id);
    saveOutbox();
    const { path, ticket, ...entry } = r;
    past = [{ ...entry, stamp: Date.now() }, ...past].slice(0, 100);
    localStorage.setItem("history", JSON.stringify(past));
    if (notify && r.status === "complete")
      sendNotification({ title: "Transfer complete", body: r.name });
  }
  async function start() {
    try {
      local = await invoke("start", {
        name: device,
        directory: directory || null,
      });
    } catch (e) {
      notice = String(e);
    }
  }
  onMount(() => {
    if (!native) {
      notice = "Open the DropLink app to discover devices and transfer files.";
      return;
    }
    const imports = async () => {
      if (mobile && document.visibilityState === "visible") {
        const paths = await invoke<string[]>("shared_files");
        const seen: string[] = JSON.parse(
          localStorage.getItem("sharedSeen") || "[]",
        );
        const fresh = paths.filter((p) => !seen.includes(p));
        if (fresh.length) {
          add(fresh);
          localStorage.setItem(
            "sharedSeen",
            JSON.stringify([...seen, ...fresh]),
          );
        }
      }
    };
    document.addEventListener("visibilitychange", resumeInterrupted);
    window.addEventListener("online", resumeInterrupted);
    document.addEventListener("visibilitychange", imports);
    void imports();
    const launches = async () => {
      const paths = await invoke<string[]>("launch_files");
      if (paths.length) add(paths);
    };
    const listeners = [
      listen("launch-files", launches),
      listen<[string, Peer | null]>("nearby", ({ payload: [id, peer] }) => {
        peers = peers.filter((x) => x.id !== id);
        if (peer) peers = [...peers, peer];
      }),
      listen<Offer>("offer", (e) => (offers = [...offers, e.payload])),
      listen<Row>("transfer", ({ payload: r }) => {
        if (r.status === "active") {
          if (
            !rows.some(
              (x) =>
                x.id === r.id &&
                ["pausing", "paused", "cancelling"].includes(x.status),
            )
          )
            upsert(r);
        } else finish(r);
      }),
      listen<string>("notice", (e) => (notice = e.payload)),
      getCurrentWebview().onDragDropEvent(({ payload }) => {
        dragging = payload.type === "enter" || payload.type === "over";
        if (payload.type === "drop") add(payload.paths);
      }),
    ];
    Promise.all(listeners)
      .then(async () => {
        await launches();
        await start();
        resumeInterrupted();
      })
      .catch((e) => (notice = String(e)));
    return () => {
      document.removeEventListener("visibilitychange", resumeInterrupted);
      window.removeEventListener("online", resumeInterrupted);
      document.removeEventListener("visibilitychange", imports);
      for (const p of listeners) p.then((f) => f());
    };
  });
  function add(paths: string[]) {
    paths = paths.map((p) =>
      p.startsWith("file://") ? decodeURIComponent(new URL(p).pathname) : p,
    );
    pending = [...new Set([...pending, ...paths])];
    page = "Transfer";
  }
  const mobile =
    /iPhone|iPad/.test(navigator.userAgent) ||
    (/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1);
  let browserHost = localStorage.getItem("browserHost") || "",
    browserCert = localStorage.getItem("browserCert") || "",
    browserKey = localStorage.getItem("browserKey") || "",
    browserLink = "";
  async function certificateFile(key: boolean) {
    try {
      const p = await open({ multiple: false });
      if (typeof p === "string") {
        if (key) {
          browserKey = p;
          localStorage.setItem("browserKey", p);
        } else {
          browserCert = p;
          localStorage.setItem("browserCert", p);
        }
      }
    } catch (e) {
      notice = String(e);
    }
  }
  async function makeLink() {
    try {
      browserLink = await invoke<string>("browser_link", {
        path: pending[0],
        certificate: browserCert,
        key: browserKey,
        hostname: browserHost,
      });
      qr = await QRCode.toDataURL(browserLink, { width: 320, margin: 2 });
      sheet = "browser";
    } catch (e) {
      notice = String(e);
    }
  }
  let senderCode = "",
    clipboardOn = false;
  async function enableClipboard() {
    try {
      await invoke("clipboard_source", {
        sender: clipboardOn ? "" : senderCode.trim(),
      });
      clipboardOn = !clipboardOn;
    } catch (e) {
      notice = String(e);
    }
  }
  async function syncClipboard() {
    if (!selected) return;
    try {
      await invoke("sync_clipboard", { ticket: selected.ticket });
      notice = "Clipboard synced.";
      sheet = "";
    } catch (e) {
      notice = String(e);
    }
  }
  let trusted = false;
  async function scanCode() {
    try {
      const scanner = await import("@tauri-apps/plugin-barcode-scanner");
      if ((await scanner.requestPermissions()) !== "granted")
        throw Error("Camera permission is required");
      code = (await scanner.scan({ formats: [scanner.Format.QRCode] })).content;
      await manual();
    } catch (e) {
      notice = String(e);
    }
  }
  async function pickFolder() {
    try {
      const d = await open({ directory: true });
      if (typeof d === "string") add([d]);
    } catch (e) {
      notice = String(e);
    }
  }
  async function photos() {
    try {
      const f = await open({
        multiple: true,
        pickerMode: "media",
        fileAccessMode: "copy",
      });
      if (f) add(Array.isArray(f) ? f : [f]);
    } catch (e) {
      notice = String(e);
    }
  }
  async function pick() {
    try {
      const files = await open({ multiple: true });
      if (files) add(Array.isArray(files) ? files : [files]);
    } catch (e) {
      notice = String(e);
    }
  }
  async function manual() {
    try {
      if (!code.trim().startsWith("droplink:"))
        code = await invoke<string>("resolve_ip", { ip: code.trim() });
      const fingerprint = await invoke<string>("inspect", { ticket: code });
      choose({
        id: code,
        ticket: code.trim(),
        name: "Connected device",
        platform: "device",
        fingerprint,
      });
    } catch (e) {
      notice = String(e);
    }
  }
  async function choose(p: Peer) {
    selected = p;
    confirmed = "";
    trusted = false;
    sheet = "verify";
    const saved = await invoke<boolean>("known", { ticket: p.ticket }).catch(
      () => false,
    );
    if (selected?.ticket === p.ticket && saved) {
      trusted = true;
      confirmed = p.fingerprint;
    }
  }
  async function toggleTrust() {
    if (!selected) return;
    try {
      await invoke("remember", { ticket: selected.ticket, trust: !trusted });
      trusted = !trusted;
      if (!trusted) confirmed = "";
    } catch (e) {
      notice = "Device trust could not be saved: " + String(e);
    }
  }
  async function send(row: Row) {
    upsert({ ...row, status: "active", error: "" });
    saveOutbox();
    try {
      await invoke("send_file", {
        id: row.id,
        ticket: row.ticket,
        path: row.path,
      });
      const current = rows.find((r) => r.id === row.id) || row;
      finish({
        ...current,
        done: current.total,
        status: "complete",
        error: "",
      });
    } catch (e) {
      const latest = rows.find((x) => x.id === row.id);
      if (latest?.status === "pausing") {
        upsert({ ...latest, status: "paused" });
        saveOutbox();
        return;
      }
      if (latest?.status === "cancelling") {
        finish({ ...row, status: "cancelled", error: "" });
        return;
      }
      if (
        /closed|lost|reset|interrupt|timed out|unreachable|broken pipe/i.test(
          String(e),
        )
      ) {
        upsert({ ...latest, ...row, status: "interrupted", error: String(e) });
        saveOutbox();
        notice = "Transfer interrupted. Resume when the receiver is available.";
        return;
      }
      finish({ ...row, status: "failed", error: String(e) });
      notice = String(e);
    }
  }
  async function dispatch() {
    if (!selected || confirmed !== selected.fingerprint) return;
    const list = pending;
    pending = [];
    sheet = "";
    for (const path of list)
      void send({
        id: crypto.randomUUID(),
        path,
        ticket: selected.ticket,
        name: base(path),
        direction: "send",
        status: "active",
        done: 0,
        total: 0,
        error: "",
      });
  }
  async function stop(r: Row, pause: boolean) {
    r.status = pause ? "pausing" : "cancelling";
    rows = [...rows];
    await invoke("stop", { id: r.id });
  }
  async function pauseReceive(r: Row) {
    try {
      const paused = r.status !== "paused";
      await invoke("pause_receive", { id: r.id, paused });
      upsert({ ...r, status: paused ? "paused" : "active" });
    } catch (e) {
      notice = String(e);
    }
  }
  async function respond(id: string, accept: boolean) {
    try {
      await invoke("answer", { id, accept });
    } catch (e) {
      notice = String(e);
    }
    offers = offers.filter((x) => x[0] !== id);
  }
  async function showCode() {
    if (local) {
      qr = await QRCode.toDataURL(local.ticket, { width: 320, margin: 2 });
      sheet = "code";
    }
  }
  async function changeDir() {
    const d = await open({ directory: true });
    if (typeof d === "string") {
      directory = d;
      localStorage.setItem("directory", d);
      notice = "Download folder saved for the next launch.";
    }
  }
  async function notifications() {
    locking = true;
    try {
      notify =
        !notify &&
        ((await isPermissionGranted()) ||
          (await requestPermission()) === "granted");
      localStorage.setItem("notify", String(notify));
    } finally {
      locking = false;
    }
  }
</script>

<svelte:head><title>DropLink · Local file transfer</title></svelte:head>
<header>
  <div class="bar">
    <div class="brand"><i><ArrowLeftRight size={22} /></i>DropLink</div>
    <nav aria-label="Main navigation">
      {#each tabs as tab, i}<button
          class:current={page === tab}
          on:click={() => (page = tab)}
        >
          <svelte:component this={icons[i]} size={16} />{tab}
        </button>{/each}
    </nav>
    <span class="status">
      <b class:online={local}></b>{local ? "Available" : "Offline"}
    </span>
  </div>
</header>
<main>
  {#if notice}<div role="status" class="notice">
      {notice}<button aria-label="Dismiss" on:click={() => (notice = "")}>
        <X size={16} />
      </button>
    </div>{/if}
  {#each offers as [id, addr, o]}<section class="offer">
      <Download />
      <div>
        <strong>Incoming file</strong>
        <p>{o.name} · {bytes(o.size)} from {addr}</p>
      </div>
      <button on:click={() => respond(id, false)}>Decline</button><button
        class="primary"
        on:click={() => respond(id, true)}
      >
        Accept
      </button>
    </section>{/each}
  {#if page === "Transfer"}
    <div class="eyebrow"><span></span> LOCAL NETWORK</div>
    <div class="heading">
      <div>
        <h1>File transfer</h1>
        <p>Send files directly to a nearby device.</p>
      </div>
      <button class="outline" disabled={!local} on:click={showCode}>
        <QrCode size={17} />My code
      </button>
    </div>
    <div class="layout">
      <section class="drop" class:dragging>
        <div class="fileart" aria-hidden="true">
          <div class="paper back"></div>
          <div class="paper front"><span></span><span></span><span></span></div>
          <div class="arrow"><ArrowUpRight size={24} /></div>
        </div>
        <h2>
          {pending.length ? pending.length + " selected" : "Drop files here"}
        </h2>
        <p>
          {pending.length
            ? "Choose a nearby device to send."
            : "Or choose files from your device."}
        </p>
        <button class="primary" disabled={!native} on:click={pick}>
          <FolderOpen size={16} />Choose files
        </button>{#if mobile}<button disabled={!native} on:click={photos}>
            Photos
          </button>{:else}<button disabled={!native} on:click={pickFolder}>
            Choose folder
          </button>{/if}{#if pending.length}<ul>
            {#each pending as path}<li>
                {base(path)}<button
                  aria-label={"Remove " + base(path)}
                  on:click={() => (pending = pending.filter((x) => x !== path))}
                >
                  <X size={14} />
                </button>
              </li>{/each}
          </ul>
          {#if pending.length === 1 && browserCert && browserKey && browserHost}<button
              on:click={makeLink}
            >
              <QrCode size={16} />Browser download
            </button>{/if}{/if}
      </section>
      <aside>
        <div class="section-label">
          <span class="smallIcon"><Laptop size={18} /></span>This device
        </div>
        <h3>{device}</h3>
        <div class="fine">
          {local ? "Ready to receive" : "Receiver offline"}{#if native&&!local}<button on:click={start}>Start receiver</button>{/if}
        </div>
        <hr />
        <div class="section-label">
          <ShieldCheck size={17} />Connection fingerprint
        </div>
        <code>{local?.fingerprint || "Unavailable"}</code><button
          class="text"
          disabled={!native}
          on:click={() => {
            code = "";
            sheet = "manual";
          }}
        >
          Connect manually <ArrowUpRight size={14} />
        </button>
      </aside>
    </div>
    <div class="sub">
      <h2>Nearby devices <small>{peers.length}</small></h2>
      <Radio size={19} />
    </div>
    {#if peers.length}<div class="grid">
        {#each peers as p}<button class="peer" on:click={() => choose(p)}>
            <svelte:component
              this={p.platform === "ios" ? Smartphone : Laptop}
            />
            <div>
              <strong>{p.name}</strong>
              <p>{p.platform}</p>
            </div>
            <ChevronRight size={16} />
          </button>{/each}
      </div>{:else}<div class="empty">
        <Radio />
        <div>
          <strong>No devices nearby</strong>
          <p>Open DropLink on another device on this network.</p>
        </div>
      </div>{/if}
    <div class="sub">
      <h2>Active transfers <small>{rows.length}</small></h2>
    </div>
    {#if !rows.length}<div class="empty">
        <ArrowLeftRight /><span>No transfers in progress</span>
      </div>{/if}
    {#each rows as r}<div class="row">
        <File />
        <div>
          <strong>{r.name}</strong>
          <p>
            {r.status} · {bytes(r.done)} / {bytes(r.total)}{r.speed &&
            r.speed > 0
              ? " · " +
                bytes(r.speed) +
                "/s · " +
                Math.ceil((r.total - r.done) / r.speed) +
                "s remaining"
              : ""}
          </p>
          <progress value={r.done} max={r.total || 1}></progress>
        </div>
        {#if r.direction === "send"}{#if ["paused", "interrupted"].includes(r.status)}<button
              aria-label="Resume"
              on:click={() => send(r)}
            >
              <Play />
            </button><button
              aria-label="Cancel"
              on:click={() => finish({ ...r, status: "cancelled" })}
            >
              <X />
            </button>{:else}<button
              aria-label="Pause"
              on:click={() => stop(r, true)}
            >
              <Pause />
            </button><button
              aria-label="Cancel"
              on:click={() => stop(r, false)}
            >
              <X />
            </button>{/if}{:else}<button
            aria-label={r.status === "paused" ? "Resume" : "Pause"}
            on:click={() => pauseReceive(r)}
          >
            {#if r.status === "paused"}<Play />{:else}<Pause />{/if}
          </button><button aria-label="Cancel" on:click={() => stop(r, false)}>
            <X />
          </button>{/if}
      </div>{/each}
  {:else if page === "History"}<h1>Transfer history</h1>
    <p>Recent transfers on this device.</p>
    {#if past.length}{#each past as r}<div class="row">
          <svelte:component this={r.direction === "send" ? Upload : Download} />
          <div>
            <strong>{r.name}</strong>
            <p>
              {r.status} · {new Date(r.stamp || 0).toLocaleString()}
              {r.error}
            </p>
          </div>
        </div>{/each}<button
        class="outline"
        on:click={() => {
          past = [];
          localStorage.removeItem("history");
        }}
      >
        Clear history
      </button>{:else}<div class="empty">
        <History />Your transfer history is empty.
      </div>{/if}
  {:else}<h1>Settings</h1>
    {#if local}<p>Your sender fingerprint · {local.sender_id}</p>{/if}
    <div class="settings">
      <label>
        Device name<input
          bind:value={device}
          maxlength="48"
          on:change={() => {
            device = device.trim() || "My device";
            localStorage.setItem("device", device);
            notice = "Device name saved for the next launch.";
          }}
        />
      </label><label>
        Appearance<select
          bind:value={theme}
          on:change={() => localStorage.setItem("theme", theme)}
        >
          <option value="system">System</option><option value="light">
            Light
          </option><option value="dark">Dark</option>
        </select>
      </label>
      <div>
        <strong>Downloads</strong>
        <p>{directory || local?.directory || "System download folder"}</p>
        {#if !mobile}<button disabled={!native} on:click={changeDir}>
            Choose folder
          </button>{/if}
      </div>
      {#if !mobile}<div>
          <strong>Private browser downloads</strong>
          <p>
            Use a TLS certificate trusted by the receiving browser. Share one
            file with a single-use QR link.
          </p>
          <label>
            Certificate’s LAN hostname<input
              bind:value={browserHost}
              on:change={() => localStorage.setItem("browserHost", browserHost)}
            />
          </label><button
            disabled={!native}
            on:click={() => certificateFile(false)}
          >
            {browserCert ? base(browserCert) : "Choose certificate (PEM)"}
          </button><button
            disabled={!native}
            on:click={() => certificateFile(true)}
          >
            {browserKey ? base(browserKey) : "Choose private key (PEM)"}
          </button>
        </div>{/if}
      <div>
        <strong>Receive clipboard text</strong>
        <p>
          Allow a verified sender to replace your clipboard for this session.
        </p>
        <label>
          Trusted sender fingerprint<input
            bind:value={senderCode}
            disabled={clipboardOn}
            placeholder="From the sender’s Settings"
          />
        </label><button
          disabled={!local || (!clipboardOn && !senderCode.trim())}
          on:click={enableClipboard}
        >
          {clipboardOn ? "Disable clipboard sync" : "Allow this sender"}
        </button>
      </div>
      <div>
        <strong>Transfer notifications</strong><button
          disabled={!native || locking}
          on:click={notifications}
        >
          {notify ? "Turn off" : "Turn on"}
        </button>
      </div>
    </div>{/if}
</main>
{#if sheet}<dialog
    use:modal
    on:cancel={() => (sheet = "")}
    aria-modal="true"
    aria-label="Device connection"
    class="modal"
  >
    {#if notice}<p role="status">{notice}</p>{/if}
    <button class="close" aria-label="Close" on:click={() => (sheet = "")}>
      <X />
    </button>{#if sheet === "browser"}<h2>Browser download</h2>
      <p>Scan within five minutes. The link works once.</p>
      <img src={qr} alt="Single-use download QR code" /><textarea
        aria-label="Download link"
        readonly
        value={browserLink}></textarea>{:else if sheet === "code" && local}<h2>
        My connection code
      </h2>
      <p>IPv4 address · {local.ticket.split("/")[1].split(":")[0]}</p><img src={qr} alt="Connection QR code" /><label>
        Share with the sender<textarea readonly value={local.ticket}></textarea>
      </label><code>
        {local.fingerprint}
      </code>{:else if sheet === "manual"}<h2>Connect to a device</h2>
      <label>
        Receiver’s IPv4 address or connection code<textarea
          bind:value={code}
          placeholder="droplink:1/…"></textarea>
      </label><button class="primary" on:click={manual}>
        <Link size={16} />Connect
      </button>{#if mobile}<button class="outline" on:click={scanCode}>
          <QrCode size={16} />Scan code
        </button>{/if}{:else if selected}<h2>{selected.name}</h2>
      <p>Compare this fingerprint with the receiver’s screen before sending.</p>
      <code>{selected.fingerprint}</code><label class="check">
        <input
          type="checkbox"
          checked={confirmed === selected.fingerprint}
          on:change={(e) =>
            (confirmed = e.currentTarget.checked ? selected!.fingerprint : "")}
        />Fingerprints match
      </label><button class="text" disabled={!confirmed} on:click={toggleTrust}>
        {trusted ? "Forget trusted device" : "Remember verified device"}
      </button>{#if trusted}<button class="outline" on:click={syncClipboard}>
          Sync clipboard text
        </button>{/if}<button class="outline" on:click={pick}>
        Choose files
      </button><button
        class="primary"
        disabled={!pending.length || !confirmed}
        on:click={dispatch}
      >
        Send {pending.length}
        {pending.length === 1 ? "file" : "files"}
      </button>{/if}
  </dialog>{/if}
