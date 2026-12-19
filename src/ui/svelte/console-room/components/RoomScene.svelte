<script lang="ts">
  // The room shown while the console is "off": drawn with CSS 3D on a 1920x1080 stage that is
  // scaled to cover the monitor. Drag to look around and scroll to walk. The shelf on the left
  // wall holds the game discs: drag one into the console to play it. Clicking the TV turns the
  // console on: the view zooms into the TV and the home menu opens. A quick, still click anywhere
  // else minimizes the windows (and brings them back on the next one), like a Mac's wallpaper.

  import { onMount } from "svelte";
  import { invoke, SeelenCommand } from "@seelen-ui/lib";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import FileIcon from "libs/ui/svelte/components/Icon/FileIcon.svelte";
  import { DRAWERS, type Disc, type DrawerId, home } from "../state.svelte.ts";
  import { sounds } from "../sounds.ts";
  import DiscFace from "./DiscFace.svelte";

  interface Props {
    tvTitle: string;
    tvHint: string;
    /** zoomed into the TV (while turning on, or just before the room shows again) */
    zoomed: boolean;
    /** games for the shelf */
    discs: Disc[];
    onTurnOn: () => void;
    onBackground: () => void;
    /** a disc was dropped in the console */
    onPlayDisc: (disc: Disc) => void;
    drawerLabel: (drawer: DrawerId) => string;
    /** title of what the disc maker is making */
    burning: string | null;
    /** a file was dropped on the disc maker */
    onBurnPath: (path: string) => void;
    /** right click on a disc of the shelf */
    onDiscMenu: (e: MouseEvent, disc: Disc) => void;
  }

  let {
    tvTitle,
    tvHint,
    zoomed,
    discs,
    onTurnOn,
    onBackground,
    onPlayDisc,
    drawerLabel,
    burning,
    onBurnPath,
    onDiscMenu,
  }: Props = $props();

  // ─── file sorter: a drawer slides out and its files can be flipped through ──
  let sorterDrawer = $state<DrawerId | null>(null);
  /** where the camera was before turning to the sorter, to go back there on close */
  let beforeSorter: { yaw: number; pitch: number; x: number; z: number } | null = null;
  /** turned to the right wall, so the disc maker is in view above the open drawer */
  const SORTER_VIEW = { yaw: 62, pitch: -6, x: 250, z: 120 };

  function openDrawer(e: MouseEvent, drawer: DrawerId) {
    e.stopPropagation();
    if (dragged) return;
    sounds.select();
    if (!sorterDrawer) {
      beforeSorter = { yaw, pitch, x: cameraX, z: cameraZ };
      moveCamera(SORTER_VIEW);
    }
    sorterDrawer = drawer;
    folderStack = [];
    home.loadDrawer(drawer);
  }

  // folders open inside the drawer; `folderStack` is the way down from the drawer
  type SorterItem = { id: string; title: string; iconPath: string | null; iconUmid: string | null; isDir: boolean };
  let folderStack = $state<{ path: string; title: string; items: SorterItem[] }[]>([]);
  /** folders among the drawer's own files (the drawer only lists paths) */
  let rootFolders = $state<Set<string>>(new Set());

  $effect(() => {
    const entries = home.drawerEntries;
    if (!sorterDrawer || sorterDrawer === "apps" || entries.length === 0) {
      rootFolders = new Set();
      return;
    }
    // the drawer's files come from a few folders: their listings tell which entries are folders
    const parents = [...new Set(entries.map((entry) => parentOf(entry.id)).filter(Boolean))].slice(0, 6);
    let cancelled = false;
    Promise.all(parents.map((path) => invoke(SeelenCommand.GetFolderContent, { path }).catch(() => [])))
      .then((lists) => {
        if (cancelled) return;
        rootFolders = new Set(lists.flat().filter(([, isDir]) => isDir).map(([path]) => path.toLowerCase()));
      })
      .catch(console.error);
    return () => {
      cancelled = true;
    };
  });

  const sorterItems = $derived.by((): SorterItem[] => {
    const open = folderStack[folderStack.length - 1];
    if (open) return open.items;
    return home.drawerEntries.map((entry) => ({ ...entry, isDir: rootFolders.has(entry.id.toLowerCase()) }));
  });

  function parentOf(path: string): string {
    const index = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
    return index > 0 ? path.slice(0, index) : "";
  }

  function baseName(path: string): string {
    return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
  }

  async function openFolder(item: SorterItem) {
    sounds.select();
    const content = await invoke(SeelenCommand.GetFolderContent, { path: item.id }).catch(() => []);
    folderStack = [
      ...folderStack,
      {
        path: item.id,
        title: item.title,
        items: content.map(([path, isDir]) => ({
          id: path,
          title: baseName(path).replace(/\.lnk$/i, ""),
          iconPath: path,
          iconUmid: null,
          isDir,
        })),
      },
    ];
    folderRow?.scrollTo({ left: 0 });
  }

  function folderBack() {
    sounds.back();
    folderStack = folderStack.slice(0, -1);
  }

  function openItem(item: SorterItem) {
    if (item.isDir) openFolder(item);
    else {
      const original = folderStack.length === 0 ? home.drawerEntries.find((e) => e.id === item.id) : undefined;
      home.openEntry(original ?? { ...item, launch: { type: "file", path: item.id } });
    }
  }

  function closeSorter() {
    sorterDrawer = null;
    sounds.back();
    if (beforeSorter) moveCamera(beforeSorter);
    beforeSorter = null;
  }

  function moveCamera(to: { yaw: number; pitch: number; x: number; z: number }) {
    returning = true;
    yaw = to.yaw;
    pitch = to.pitch;
    cameraX = to.x;
    cameraZ = to.z;
    setTimeout(() => (returning = false), 520);
  }

  /** wheel over the open drawer flips through the files */
  let folderRow: HTMLDivElement | undefined = $state();
  function flip(e: WheelEvent) {
    e.stopPropagation();
    e.preventDefault();
    folderRow?.scrollBy({ left: (e.deltaY + e.deltaX) * 1.4 });
  }

  // ─── carrying a file from the sorter to the disc maker ─────────────────────
  let makerEl: HTMLButtonElement | undefined = $state();
  let file = $state<{ path: string; title: string; iconPath: string | null; x: number; y: number; moved: boolean } | null>(
    null,
  );
  /** something (a file from the sorter or from Explorer) is held over the disc maker */
  let overMaker = $state(false);

  /** whether a screen point is on the disc maker (only while it is in view) */
  function onMaker(x: number, y: number): boolean {
    const rect = makerEl?.getBoundingClientRect();
    if (!rect || rect.width <= 0 || rect.width > window.innerWidth) return false;
    if (rect.right < 0 || rect.left > window.innerWidth || rect.bottom < 0 || rect.top > window.innerHeight) {
      return false;
    }
    const pad = 50;
    return x > rect.left - pad && x < rect.right + pad && y > rect.top - pad && y < rect.bottom + pad;
  }

  function grabFile(e: PointerEvent, entry: { id: string; title: string; iconPath: string | null }) {
    if (e.button !== 0) return;
    e.stopPropagation();
    file = { path: entry.id, title: entry.title, iconPath: entry.iconPath, x: e.clientX, y: e.clientY, moved: false };
  }

  function moveFile(e: PointerEvent) {
    if (!file) return;
    const moved = file.moved || Math.hypot(e.clientX - file.x, e.clientY - file.y) > DRAG_THRESHOLD;
    file = { ...file, x: e.clientX, y: e.clientY, moved };
    overMaker = moved && onMaker(e.clientX, e.clientY);
  }

  function dropFile() {
    const held = file;
    file = null;
    if (held?.moved && overMaker) {
      // the drawer's own entries (like apps) keep the way they are started
      const original = folderStack.length === 0 ? home.drawerEntries.find((e) => e.id === held.path) : undefined;
      if (original) home.burn(original);
      else onBurnPath(held.path);
    }
    overMaker = false;
  }

  // files dragged in from Explorer: dropped on the disc maker, they become discs
  onMount(() => {
    let stop: (() => void) | undefined;
    let disposed = false;
    try {
      getCurrentWebview()
        .onDragDropEvent((event) => {
          const payload = event.payload;
          if (payload.type === "leave") {
            overMaker = false;
            return;
          }
          const ratio = window.devicePixelRatio || 1;
          const x = payload.position.x / ratio;
          const y = payload.position.y / ratio;
          if (payload.type === "over" || payload.type === "enter") {
            overMaker = onMaker(x, y);
          } else if (payload.type === "drop") {
            const hit = onMaker(x, y);
            overMaker = false;
            if (hit) payload.paths.forEach((path) => onBurnPath(path));
          }
        })
        .then((unlisten) => (disposed ? unlisten() : (stop = unlisten)))
        .catch(console.error);
    } catch (e) {
      console.error(e);
    }
    // the app's own drop target (the built-in one misses widgets made while hidden)
    let stopOwn: (() => void) | undefined;
    getCurrentWebviewWindow()
      .listen<{ kind: "over" | "drop" | "leave"; paths: string[]; x: number; y: number }>(
        "edited://file-drop",
        ({ payload }) => {
          const ratio = window.devicePixelRatio || 1;
          const hit = onMaker(payload.x / ratio, payload.y / ratio);
          if (payload.kind === "over") overMaker = hit;
          else if (payload.kind === "leave") overMaker = false;
          else {
            overMaker = false;
            if (hit) payload.paths.forEach((path) => onBurnPath(path));
          }
        },
      )
      .then((unlisten) => (disposed ? unlisten() : (stopOwn = unlisten)))
      .catch(console.error);
    // the webview makes its windows after it is shown: register the drop target a few times
    const register = () => invoke(SeelenCommand.AcceptFileDrops).catch(console.error);
    const timers = [300, 2000, 6000].map((ms) => setTimeout(register, ms));
    return () => {
      disposed = true;
      stop?.();
      stopOwn?.();
      timers.forEach(clearTimeout);
    };
  });

  let pressAt: { x: number; y: number; t: number } | null = null;

  // ─── camera: drag to look, scroll to walk ──────────────────────────────────
  const MAX_PITCH = 30;
  const WALK_LIMIT_X = 1050;
  const WALK_LIMIT_Z_BACK = -950;
  const WALK_LIMIT_Z_FRONT = 1150;
  /** movement before a press counts as a drag (and not as a click) */
  const DRAG_THRESHOLD = 6;
  const SHELF_SIZE = 16;

  let yaw = $state(0);
  let pitch = $state(0);
  let cameraX = $state(0);
  // starts where the room was designed to be seen from
  let cameraZ = $state(900);
  /** going back to the start position before zooming into the TV */
  let returning = $state(false);
  let looking = $state<{ x: number; y: number; moved: boolean } | null>(null);

  /** the shelf shows 16 discs at a time; the arrows flip to the next ones */
  let shelfPage = $state(0);
  const shelfPages = $derived(Math.max(1, Math.ceil(discs.length / SHELF_SIZE)));
  const page = $derived(Math.min(shelfPage, shelfPages - 1));
  const shelfDiscs = $derived(discs.slice(page * SHELF_SIZE, (page + 1) * SHELF_SIZE));

  function flipShelf(e: MouseEvent, step: number) {
    e.stopPropagation();
    if (dragged) return;
    shelfPage = (page + step + shelfPages) % shelfPages;
    sounds.move();
  }

  function clamp(value: number, min: number, max: number) {
    return Math.min(Math.max(value, min), max);
  }

  function onLookMove(e: PointerEvent) {
    if (file) {
      moveFile(e);
      return;
    }
    if (disc) {
      moveDisc(e);
      return;
    }
    if (!looking || zoomed) return;
    const dx = e.clientX - looking.x;
    const dy = e.clientY - looking.y;
    if (!looking.moved && Math.hypot(dx, dy) < DRAG_THRESHOLD) return;
    looking = { x: e.clientX, y: e.clientY, moved: true };
    // grabbing the room: dragging right turns the view left
    yaw -= dx * 0.12;
    pitch = clamp(pitch + dy * 0.1, -MAX_PITCH, MAX_PITCH);
  }

  function onWheel(e: WheelEvent) {
    if (zoomed || returning || sorterDrawer) return;
    e.preventDefault();
    const step = -e.deltaY * 1.2;
    const radians = (yaw * Math.PI) / 180;
    cameraX = clamp(cameraX + Math.sin(radians) * step, -WALK_LIMIT_X, WALK_LIMIT_X);
    cameraZ = clamp(cameraZ - Math.cos(radians) * step, WALK_LIMIT_Z_BACK, WALK_LIMIT_Z_FRONT);
  }

  /** Walks back to the start position (facing the TV and console), then calls `then`. */
  function returnToStart(then?: () => void) {
    const moved = yaw !== 0 || pitch !== 0 || cameraX !== 0 || cameraZ !== CAMERA_Z;
    if (!moved) {
      then?.();
      return;
    }
    returning = true;
    yaw = 0;
    pitch = 0;
    cameraX = 0;
    cameraZ = CAMERA_Z;
    setTimeout(() => {
      returning = false;
      then?.();
    }, 520);
  }

  /** the zoom into the TV is made for the start position, so walk back there first */
  function turnOn() {
    returnToStart(onTurnOn);
  }

  // ─── dragging a disc from the shelf into the console ───────────────────────
  let disc = $state<{ disc: Disc; x: number; y: number; overConsole: boolean } | null>(null);
  let consoleEl: HTMLDivElement | undefined = $state();

  /** the shelf disc whose on-screen box holds the point (only discs that are in view) */
  function discAt(x: number, y: number): Disc | undefined {
    if (zoomed || sorterDrawer) return undefined;
    for (const el of Array.from(document.querySelectorAll<HTMLElement>("[data-disc-id]"))) {
      const rect = el.getBoundingClientRect();
      if (rect.width <= 0 || rect.width > window.innerWidth / 3) continue;
      if (x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom) {
        return shelfDiscs.find((d) => d.id === el.dataset.discId);
      }
    }
    return undefined;
  }

  /** where the disc was picked up: let go there, it is a click and the disc just goes in */
  let grabbedAt = { x: 0, y: 0 };

  function grabDisc(e: PointerEvent, item: Disc) {
    if (e.button !== 0 || zoomed) return;
    e.stopPropagation();
    e.preventDefault();
    pressAt = null;
    looking = null;
    grabbedAt = { x: e.clientX, y: e.clientY };
    disc = { disc: item, x: e.clientX, y: e.clientY, overConsole: false };
    // turn to face the console, so the disc can be carried to it
    returnToStart();
  }

  function moveDisc(e: PointerEvent) {
    if (!disc) return;
    const rect = consoleEl?.getBoundingClientRect();
    // a console behind the camera gets a huge, meaningless box: only a visible one counts
    const visible = !!rect &&
      rect.width > 0 &&
      rect.width < window.innerWidth / 2 &&
      rect.right > 0 &&
      rect.left < window.innerWidth &&
      rect.bottom > 0 &&
      rect.top < window.innerHeight;
    // generous target: the console is small from across the room
    const pad = 70;
    const over = visible && !!rect &&
      e.clientX > rect.left - pad &&
      e.clientX < rect.right + pad &&
      e.clientY > rect.top - pad &&
      e.clientY < rect.bottom + pad;
    disc = { ...disc, x: e.clientX, y: e.clientY, overConsole: over };
  }

  /** the last press was a drag to look around, so its click is ignored */
  let dragged = false;

  function onPointerUp() {
    dragged = !!looking?.moved;
    looking = null;
    if (file) dropFile();
    if (!disc) return;
    const dropped = disc;
    disc = null;
    const clicked = Math.hypot(dropped.x - grabbedAt.x, dropped.y - grabbedAt.y) < DRAG_THRESHOLD;
    if (dropped.overConsole || clicked) insertDisc(dropped.disc, dropped.x, dropped.y);
  }

  // ─── putting a disc in: it flies to the slot, slides in with a thunk, the console lights up ──
  let inserting = $state<{ disc: Disc; x: number; y: number } | null>(null);
  let insertEl: HTMLDivElement | undefined = $state();
  /** the console just took a disc: flash of light and a little jolt of the room */
  let thunk = $state(false);

  function insertDisc(item: Disc, x: number, y: number) {
    if (inserting) return;
    inserting = { disc: item, x, y };
  }

  $effect(() => {
    const el = insertEl;
    const ins = inserting;
    if (!el || !ins) return;
    let animation: Animation | undefined;
    let contact: ReturnType<typeof setTimeout> | undefined;
    // the camera may still be turning to the console: aim once it stopped
    const start = setTimeout(
      () => {
        const rect = consoleEl?.getBoundingClientRect();
        const tx = rect ? rect.left + rect.width / 2 : window.innerWidth / 2;
        // the slot is near the top of the console
        const ty = rect ? rect.top + rect.height * 0.24 : window.innerHeight / 2;
        const dx = tx - ins.x;
        const dy = ty - ins.y;
        const at = (x: number, y: number, sx: number, sy: number, turn: number) =>
          `translate(calc(-50% + ${x}px), calc(-50% + ${y}px)) scale(${sx}, ${sy}) rotate(${turn}deg)`;
        animation = el.animate(
          [
            { transform: at(0, 0, 1, 1, 0), opacity: 1, offset: 0 },
            { transform: at(dx, dy - 50, 0.5, 0.5, 300), opacity: 1, offset: 0.55 },
            // lines up with the slot, edge on
            { transform: at(dx, dy - 14, 0.42, 0.08, 360), opacity: 1, offset: 0.8 },
            // and slides in
            { transform: at(dx, dy + 6, 0.3, 0.04, 360), opacity: 0, offset: 1 },
          ],
          { duration: 820, easing: "cubic-bezier(0.3, 0.7, 0.4, 1)", fill: "forwards" },
        );
        contact = setTimeout(() => sounds.insert(), 600);
        animation.onfinish = () => {
          thunk = true;
          setTimeout(() => (thunk = false), 700);
          inserting = null;
          onPlayDisc(ins.disc);
        };
      },
      returning ? 560 : 0,
    );
    return () => {
      clearTimeout(start);
      clearTimeout(contact);
      animation?.cancel();
    };
  });

  /** TV center in the stage, from its 3D position (camera at z 900, perspective 960) */
  const TV_SCREEN_Y = -59;
  /** zoom that makes the TV fill the screen */
  const TV_ZOOM = 4.6;

  const STAGE_WIDTH = 1920;
  const STAGE_HEIGHT = 1080;
  const PERSPECTIVE = STAGE_WIDTH / 2;

  // room in CSS px: +x right, +y down, +z towards the viewer; camera at z = 900 looking at -z
  const HALF_WIDTH = 1400;
  const BACK_Z = -1400;
  const FRONT_Z = 1400;
  const FLOOR_Y = 460;
  const CEILING_Y = -700;
  const CAMERA_Z = 900;
  const WALL_HEIGHT = FLOOR_Y - CEILING_Y;
  const WALL_CENTER_Y = (FLOOR_Y + CEILING_Y) / 2;
  const ROOM_DEPTH = FRONT_Z - BACK_Z;
  const STAND_TOP = 210;
  const STAND_FRONT_Z = BACK_Z + 300;
  /** the table top: on the front's thick edge, which sits on top of the cabinet */
  const LIP = 22;
  const TABLE_Y = STAND_TOP - LIP;
  const CONSOLE_X = 590;
  const CONSOLE_W = 250;
  const CONSOLE_H = 380;

  const DISC_COLORS = [
    "#e5484d",
    "#3e63dd",
    "#30a46c",
    "#f76b15",
    "#0090ff",
    "#8e4ec6",
    "#ffc53d",
    "#12a594",
    "#d6409f",
    "#6e56cf",
    "#e54666",
    "#46a758",
    "#ab4aba",
    "#ffb224",
    "#00a2c7",
    "#978365",
  ];

  let container: HTMLDivElement | undefined = $state();
  let scale = $state(1);

  $effect(() => {
    if (!container) return;
    const observer = new ResizeObserver(([entry]) => {
      const { width, height } = entry!.contentRect;
      scale = Math.max(width / STAGE_WIDTH, height / STAGE_HEIGHT);
    });
    observer.observe(container);
    return () => observer.disconnect();
  });

  /** Chrome drops big 3D layers that reach behind the camera, so surfaces are split in tiles. */
  const TILE = 400;
  function tiles(width: number, height: number) {
    const columns = Math.ceil(width / TILE);
    const rows = Math.ceil(height / TILE);
    const list: { key: string; x: number; y: number; w: number; h: number }[] = [];
    for (let row = 0; row < rows; row++) {
      for (let col = 0; col < columns; col++) {
        list.push({
          key: `${col}-${row}`,
          x: (col * width) / columns,
          y: (row * height) / rows,
          w: width / columns,
          h: height / rows,
        });
      }
    }
    return list;
  }

  const surfaces = [
    { name: "back", width: HALF_WIDTH * 2, height: WALL_HEIGHT, transform: `translate3d(0px, ${WALL_CENTER_Y}px, ${BACK_Z}px)` },
    { name: "left", width: ROOM_DEPTH, height: WALL_HEIGHT, transform: `translate3d(${-HALF_WIDTH}px, ${WALL_CENTER_Y}px, 0px) rotateY(90deg)` },
    { name: "right", width: ROOM_DEPTH, height: WALL_HEIGHT, transform: `translate3d(${HALF_WIDTH}px, ${WALL_CENTER_Y}px, 0px) rotateY(-90deg)` },
    { name: "floor", width: HALF_WIDTH * 2, height: ROOM_DEPTH, transform: `translate3d(0px, ${FLOOR_Y}px, 0px) rotateX(90deg)` },
    { name: "ceiling", width: HALF_WIDTH * 2, height: ROOM_DEPTH, transform: `translate3d(0px, ${CEILING_Y}px, 0px) rotateX(-90deg)` },
  ];

  /** On a wall, in the wall's own coordinates; `offset` is towards the room. */
  function onWall(x: number, y: number, offset: number) {
    return `translate3d(${x}px, ${y}px, ${offset}px) translate(-50%, -50%)`;
  }

  function place(x: number, y: number, z: number, rotation = "") {
    return `translate3d(${x}px, ${y}px, ${z}px) ${rotation} translate(-50%, -50%)`;
  }
</script>

<svelte:window onpointermove={onLookMove} onpointerup={onPointerUp} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
  class="room-wallpaper"
  class:room-looking={!!looking?.moved}
  class:room-thunk={thunk}
  bind:this={container}
  onwheel={onWheel}
  onpointerdown={(e) => {
    pressAt = e.button === 0 && e.isTrusted ? { x: e.clientX, y: e.clientY, t: e.timeStamp } : null;
    if (e.button !== 0) return;
    // the 3D hit test can miss the discs on some PCs: look for one under the pointer by its box
    const hit = discAt(e.clientX, e.clientY);
    if (hit) {
      grabDisc(e, hit);
      return;
    }
    looking = { x: e.clientX, y: e.clientY, moved: false };
  }}
  onclick={(e) => {
    // only a real, quick, still click: not a drag, a double click or a synthetic click
    const press = pressAt;
    pressAt = null;
    if (!press || !e.isTrusted || e.detail !== 1) return;
    if (Math.hypot(e.clientX - press.x, e.clientY - press.y) > 6 || e.timeStamp - press.t > 600) return;
    onBackground();
  }}
>
  <div
    class="zoom"
    class:zoomed
    style:transform-origin={`50% calc(50% + ${TV_SCREEN_Y * scale}px)`}
    style:--tv-zoom={TV_ZOOM}
  >
  <div
    class="stage"
    style:width={STAGE_WIDTH + "px"}
    style:height={STAGE_HEIGHT + "px"}
    style:transform={`translate(-50%, -50%) scale(${scale})`}
    style:perspective={PERSPECTIVE + "px"}
  >
    <div
      class="world"
      class:world-returning={returning}
      style:transform={`translateZ(${PERSPECTIVE}px) rotateX(${pitch}deg) rotateY(${yaw}deg) translate3d(${-cameraX}px, 0px, ${-cameraZ}px)`}
    >
      {#each surfaces as surface (surface.name)}
        <div class="surface" style:transform={surface.transform}>
          {#each tiles(surface.width, surface.height) as tile (tile.key)}
            <div
              class="plane tile {surface.name}"
              style:width={tile.w + 1 + "px"}
              style:height={tile.h + 1 + "px"}
              style:transform={`translate3d(${tile.x - surface.width / 2}px, ${tile.y - surface.height / 2}px, 0px)`}
              style:background-size={`${surface.width}px ${surface.height}px`}
              style:background-position={`${-tile.x}px ${-tile.y}px`}
            ></div>
          {/each}
          {#if surface.name === "back"}
            <button
              class="plane tv"
              style:transform={onWall(0, -140 - WALL_CENTER_Y, 20)}
              onclick={(e) => {
                e.stopPropagation();
                turnOn();
              }}
            >
              <div class="tv-screen">
                <span class="tv-title">{tvTitle}</span>
                <span class="tv-hint">{tvHint}</span>
              </div>
            </button>
          {:else if surface.name === "left"}
            <div class="plane shelf" style:transform={onWall(150, -80 - WALL_CENTER_Y, 30)}>
              <div class="panel-title shelf-title">
                {#if shelfPages > 1}
                  <button class="shelf-arrow" onclick={(e) => flipShelf(e, -1)} aria-label="Previous shelf">‹</button>
                {/if}
                <span>Game Shelf</span>
                {#if shelfPages > 1}
                  <span class="shelf-page">{page + 1} / {shelfPages}</span>
                  <button class="shelf-arrow" onclick={(e) => flipShelf(e, 1)} aria-label="Next shelf">›</button>
                {/if}
              </div>
              <div class="shelf-grid">
                <!-- the real games first (drag one into the console), empty slots after -->
                {#each shelfDiscs as item (item.id)}
                  <div
                    class="disc disc-real"
                    class:disc-taken={disc?.disc.id === item.id}
                    role="button"
                    tabindex="-1"
                    aria-label={item.title}
                    data-disc-id={item.id}
                    onpointerdown={(e) => grabDisc(e, item)}
                    oncontextmenu={(e) => {
                      e.stopPropagation();
                      onDiscMenu(e, item);
                    }}
                  >
                    <DiscFace cover={item.cover} iconPath={item.iconPath} iconUmid={item.iconUmid} />
                  </div>
                {/each}
                {#each DISC_COLORS.slice(shelfDiscs.length) as color, i (i)}
                  <div class="disc">
                    <div class="disc-label" style:background={color}></div>
                    <div class="disc-hole"></div>
                  </div>
                {/each}
              </div>
            </div>
          {:else if surface.name === "right"}
            <button
              class="plane maker"
              class:maker-over={overMaker}
              class:maker-burning={!!burning}
              bind:this={makerEl}
              style:transform={onWall(-820, -20 - WALL_CENTER_Y, 30)}
              onclick={(e) => e.stopPropagation()}
            >
              <div class="maker-top">
                <span class="maker-name">DISC MAKER</span>
                <span class="maker-leds">
                  <i class="led led-power"></i>
                  <i class="led led-busy"></i>
                </span>
              </div>
              <div class="maker-window">
                <div class="maker-platter">
                  <div class="maker-blank"></div>
                  <div class="maker-hub"></div>
                </div>
                <div class="maker-arm"><div class="maker-laser"></div></div>
                <div class="maker-glass"></div>
              </div>
              <div class="maker-progress"><div class="maker-progress-fill"></div></div>
              <div class="maker-status">{burning ? `Making ${burning}…` : "Drop a file here to make a disc"}</div>
              <div class="maker-slot"></div>
            </button>
            <div class="plane sorter" class:sorter-open={!!sorterDrawer} style:transform={onWall(250, -60 - WALL_CENTER_Y, 30)}>
              <div class="panel-title">File Sorter</div>
              <div class="sorter-drawers">
                {#each DRAWERS as drawer (drawer)}
                  <button
                    class="drawer"
                    class:drawer-out={sorterDrawer === drawer}
                    onclick={(e) => openDrawer(e, drawer)}
                  >
                    <span class="drawer-label">{drawerLabel(drawer)}</span>
                    <span class="handle"></span>
                  </button>
                {/each}
              </div>
            </div>
          {/if}
        </div>
      {/each}

      <!-- TV stand (a walnut media console) and the console -->
      <div
        class="plane stand-glow"
        style:transform={place(0, FLOOR_Y - 1, STAND_FRONT_Z - 120, "rotateX(90deg)")}
      ></div>
      <div
        class="plane stand-front"
        style:height={FLOOR_Y - STAND_TOP + "px"}
        style:transform={place(0, (FLOOR_Y + STAND_TOP) / 2, STAND_FRONT_Z)}
      >
        <div class="stand-door">
          <span class="stand-handle"></span>
        </div>
        <div class="stand-open">
          <div class="stand-shelf"></div>
          <div class="stand-led"></div>
        </div>
        <div class="stand-door">
          <span class="stand-handle"></span>
        </div>
        <!-- the table top's thick front edge -->
        <div class="stand-lip"></div>
        <!-- the ends fold back from the front's edges, so they always meet it -->
        <div class="stand-end stand-end-left"></div>
        <div class="stand-end stand-end-right"></div>
      </div>
      <div class="plane stand-top" style:transform={place(0, TABLE_Y, STAND_FRONT_Z - 150, "rotateX(90deg)")}>
        <div class="console-reflection"></div>
      </div>
      <div
        class="plane console"
        class:console-thunk={thunk}
        class:console-target={!!disc || !!inserting}
        class:console-over={disc?.overConsole}
        bind:this={consoleEl}
        style:transform={place(CONSOLE_X, TABLE_Y - CONSOLE_H / 2, STAND_FRONT_Z - 60)}
      >
        <svg viewBox="0 0 180 400" width={CONSOLE_W} height={CONSOLE_H} preserveAspectRatio="none" aria-hidden="true">
          <!-- no gradients or filters by id: those references don't resolve in the widget -->
          <!-- black core -->
          <rect x="60" y="30" width="60" height="358" rx="10" fill="#14161c" />
          <rect x="60" y="30" width="60" height="120" rx="10" fill="#262a34" opacity="0.6" />
          <!-- white wings that curve out at the top -->
          <path d="M64 4 C 34 12 10 52 6 118 L 4 360 C 4 380 12 392 30 392 L 64 392 Z" fill="#eef1f5" />
          <path d="M116 4 C 146 12 170 52 174 118 L 176 360 C 176 380 168 392 150 392 L 116 392 Z" fill="#f7f8fa" />
          <path d="M64 4 C 34 12 10 52 6 118" stroke="#ffffff" stroke-width="1.5" fill="none" />
          <!-- the blue light along both sides of the core (a glow made of wider, fainter strips) -->
          <g class="console-lights">
            <rect x="61" y="46" width="12" height="328" rx="6" opacity="0.18" />
            <rect x="107" y="46" width="12" height="328" rx="6" opacity="0.18" />
            <rect x="63.5" y="48" width="7" height="324" rx="3.5" opacity="0.35" />
            <rect x="109.5" y="48" width="7" height="324" rx="3.5" opacity="0.35" />
            <rect x="66" y="50" width="2" height="320" rx="1" />
            <rect x="112" y="50" width="2" height="320" rx="1" />
          </g>
          <!-- disc slot, buttons and ports on the core -->
          <rect class="console-slot" x="72" y="96" width="36" height="3" rx="1.5" />
          <circle cx="90" cy="76" r="2.4" fill="#2c3040" />
          <circle cx="90" cy="112" r="2.4" fill="#2c3040" />
          <rect x="80" y="300" width="9" height="5" rx="1" fill="#000" />
          <rect x="92" y="300" width="9" height="5" rx="1" fill="#000" />
          <!-- stand -->
          <ellipse cx="90" cy="396" rx="40" ry="4" fill="#0b0c10" />
        </svg>
      </div>

    </div>
  </div>
</div>

  <!-- the open drawer of the file sorter -->
  {#if sorterDrawer}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div
      class="sorter-pullout"
      onpointerdown={(e) => e.stopPropagation()}
      onclick={(e) => e.stopPropagation()}
      onwheel={flip}
    >
      <div class="pullout-tabs">
        {#each DRAWERS as drawer (drawer)}
          <button
            class="pullout-tab"
            class:pullout-tab-active={sorterDrawer === drawer}
            onclick={(e) => openDrawer(e, drawer)}
          >
            {drawerLabel(drawer)}
          </button>
        {/each}
        {#if folderStack.length > 0}
          <button class="pullout-tab pullout-back" onclick={folderBack}>‹ Back</button>
          <span class="pullout-path">{folderStack.map((f) => f.title).join(" › ")}</span>
        {/if}
        <span class="pullout-help">Scroll to flip · drag a file onto the Disc Maker · double-click to open</span>
        <button class="pullout-close" onclick={closeSorter} aria-label="Close drawer">✕</button>
      </div>
      <div class="pullout-box">
        <div class="folder-row" bind:this={folderRow}>
          {#each sorterItems as entry, i (entry.id)}
            <div
              class="folder"
              class:folder-dir={entry.isDir}
              class:folder-held={file?.moved && file.path === entry.id}
              style:--tab-offset={(i % 4) * 22 + "%"}
              role="button"
              tabindex="-1"
              title={entry.title}
              onpointerdown={(e) => grabFile(e, entry)}
              ondblclick={() => openItem(entry)}
            >
              <div class="folder-tab">{entry.isDir ? "📁 " : ""}{entry.title}</div>
              <div class="folder-body">
                <FileIcon class="folder-icon" path={entry.iconPath} umid={entry.iconUmid} draggable="false" />
                <span class="folder-name">{entry.title}</span>
              </div>
            </div>
          {:else}
            <div class="folder-empty">This drawer is empty</div>
          {/each}
        </div>
      </div>
    </div>
  {/if}

  <!-- a file being carried to the disc maker -->
  {#if file?.moved}
    <div class="carried-file" class:carried-over={overMaker} style:left={file.x + "px"} style:top={file.y + "px"}>
      <FileIcon class="carried-file-icon" path={file.iconPath} umid={null} draggable="false" />
      <span class="carried-title">{file.title}</span>
    </div>
  {/if}

  <!-- the disc going into the console -->
  {#if inserting}
    <div class="inserting-disc" bind:this={insertEl} style:left={inserting.x + "px"} style:top={inserting.y + "px"}>
      <DiscFace
        cover={inserting.disc.cover}
        iconPath={inserting.disc.iconPath}
        iconUmid={inserting.disc.iconUmid}
        spinning
      />
    </div>
  {/if}

  <!-- the disc being carried to the console -->
  {#if disc}
    <div class="carried-disc" class:carried-over={disc.overConsole} style:left={disc.x + "px"} style:top={disc.y + "px"}>
      <DiscFace cover={disc.disc.cover} iconPath={disc.disc.iconPath} iconUmid={disc.disc.iconUmid} spinning />
      <span class="carried-title">{disc.disc.title}</span>
    </div>
  {/if}
</div>

<style>
  .room-wallpaper {
    position: absolute;
    inset: 0;
    overflow: hidden;
    /* matches the ceiling, so tiles Chrome skips right above the camera don't show as holes */
    background: linear-gradient(180deg, #232733 0%, #13151b 45%, #2a2219 100%);
  }

  .room-looking {
    cursor: grabbing;
  }

  .world-returning {
    transition: transform 0.5s cubic-bezier(0.65, 0, 0.35, 1);
  }

  .disc-real {
    background: none;
    cursor: grab;
    transition: transform 0.15s ease;
  }

  .disc-real:hover {
    transform: translateZ(20px) scale(1.06);
  }

  .disc-taken {
    opacity: 0.25;
  }

  .disc-real :global(.cr-disc-face) {
    width: 100%;
    height: 100%;
  }

  /* the console glows while a disc is carried, brighter when it would go in */
  .console-target {
    filter: drop-shadow(0 0 30px rgb(120 170 255 / 0.55));
  }

  .console-over {
    filter: drop-shadow(0 0 60px rgb(150 200 255 / 0.95));
  }

  .carried-disc {
    position: fixed;
    z-index: 20;
    width: 130px;
    height: 130px;
    transform: translate(-50%, -50%);
    pointer-events: none;
    transition: transform 0.15s ease;
  }

  .inserting-disc {
    position: fixed;
    z-index: 21;
    width: 130px;
    height: 130px;
    pointer-events: none;
    transform: translate(-50%, -50%);
    filter: drop-shadow(0 10px 18px rgb(0 0 0 / 0.5));
  }

  .inserting-disc :global(.cr-disc-face) {
    width: 100%;
    height: 100%;
  }

  /* the room gives a little jolt when the disc clicks in */
  .room-thunk {
    animation: room-thunk 0.32s ease-out;
  }

  @keyframes room-thunk {
    20% {
      transform: translate(0, 3px);
    }
    45% {
      transform: translate(0, -2px);
    }
    70% {
      transform: translate(0, 1px);
    }
  }

  .console-thunk .console-lights {
    animation: console-flash 0.7s ease-out;
  }

  .console-thunk {
    filter: drop-shadow(0 18px 24px rgb(0 0 0 / 0.55)) drop-shadow(0 0 30px rgb(110 170 255 / 0.9));
  }

  @keyframes console-flash {
    0% {
      opacity: 1;
      filter: brightness(2.5);
    }
    100% {
      opacity: 0.8;
      filter: brightness(1);
    }
  }

  .carried-disc :global(.cr-disc-face) {
    width: 100%;
    height: 100%;
  }

  .carried-over {
    transform: translate(-50%, -50%) scale(0.75);
  }

  .carried-title {
    position: absolute;
    left: 50%;
    top: 100%;
    margin-top: 8px;
    transform: translateX(-50%);
    white-space: nowrap;
    font-size: 15px;
    font-weight: 600;
    color: #fff;
    text-shadow: 0 2px 8px rgb(0 0 0 / 0.8);
  }

  .zoom {
    position: absolute;
    inset: 0;
    transition: transform 0.7s cubic-bezier(0.65, 0, 0.35, 1);
  }

  .zoom.zoomed {
    transform: scale(var(--tv-zoom));
  }

  .stage {
    position: absolute;
    left: 50%;
    top: 50%;
    transform-origin: center;
  }

  .world {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 0;
    height: 0;
    transform-style: preserve-3d;
  }

  /* the widget's reset makes every element inline, and transforms do nothing on inline boxes:
     that hid the table top and the console */
  .plane {
    display: block;
    position: absolute;
    left: 0;
    top: 0;
  }

  .surface {
    position: absolute;
    left: 0;
    top: 0;
    transform-style: preserve-3d;
  }

  .tile {
    background-repeat: no-repeat;
  }

  .left,
  .right {
    background-image: radial-gradient(ellipse at 50% 35%, #3a4152 0%, #232733 60%, #161922 100%);
  }

  .back {
    background-image: radial-gradient(ellipse at 50% 40%, #46506a 0%, #262b39 55%, #171a23 100%);
  }

  .floor {
    background-image:
      repeating-linear-gradient(90deg, rgb(255 255 255 / 0.04) 0 2px, transparent 2px 200px),
      repeating-linear-gradient(0deg, rgb(255 255 255 / 0.04) 0 2px, transparent 2px 200px),
      radial-gradient(ellipse at 50% 30%, #5a4a3b 0%, #3a3027 55%, #241e19 100%);
  }

  .ceiling {
    background-image: radial-gradient(ellipse at 50% 50%, #2a2e3a 0%, #13151b 100%);
  }

  .tv {
    width: 1000px;
    height: 580px;
    padding: 20px;
    border: none;
    border-radius: 18px;
    background: #07080b;
    box-shadow: 0 30px 80px rgb(0 0 0 / 0.6);
    cursor: pointer;
    font: inherit;
    color: inherit;
    transition: box-shadow 0.2s ease;
  }

  .tv:hover {
    box-shadow:
      0 30px 80px rgb(0 0 0 / 0.6),
      0 0 60px rgb(120 160 255 / 0.35);
  }

  .tv-screen {
    width: 100%;
    height: 100%;
    border-radius: 6px;
    background: radial-gradient(ellipse at 50% 50%, #16203a 0%, #070a12 100%);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 24px;
  }

  .tv-title {
    font-size: 46px;
    font-weight: 300;
    letter-spacing: 0.3em;
    text-transform: uppercase;
    color: rgb(255 255 255 / 0.35);
  }

  .tv-hint {
    animation: tv-breathe 2.4s ease-in-out infinite alternate;
    font-size: 26px;
    padding: 8px 22px;
    border-radius: 999px;
    color: rgb(255 255 255 / 0.7);
    background: rgb(255 255 255 / 0.08);
  }

  /* walnut media console */
  .stand-front {
    transform-style: preserve-3d;
    width: 1500px;
    display: grid;
    grid-template-columns: 1fr 1.1fr 1fr;
    gap: 6px;
    padding: 12px 12px 26px;
    border-radius: 6px 6px 2px 2px;
    background:
      repeating-linear-gradient(
        92deg,
        rgb(255 255 255 / 0.025) 0 2px,
        transparent 2px 11px,
        rgb(0 0 0 / 0.06) 11px 13px,
        transparent 13px 23px
      ),
      linear-gradient(180deg, #6b4a31 0%, #533824 55%, #3d2819 100%);
    box-shadow:
      inset 0 3px 0 rgb(255 220 180 / 0.18),
      inset 0 -26px 0 #1a120c,
      0 30px 60px rgb(0 0 0 / 0.5);
  }

  .stand-door {
    position: relative;
    border-radius: 4px;
    /* fluted wood slats */
    background:
      repeating-linear-gradient(
        90deg,
        rgb(255 255 255 / 0.07) 0 3px,
        rgb(0 0 0 / 0) 3px 15px,
        rgb(0 0 0 / 0.28) 15px 18px
      ),
      linear-gradient(180deg, #7a5638 0%, #5c3f28 100%);
    box-shadow:
      inset 0 0 0 1px rgb(0 0 0 / 0.35),
      inset 0 2px 0 rgb(255 230 200 / 0.15);
  }

  .stand-handle {
    display: block;
    position: absolute;
    top: 50%;
    width: 8px;
    height: 70px;
    border-radius: 4px;
    transform: translateY(-50%);
    background: linear-gradient(90deg, #8c6a2f, #f2d38c 45%, #a07a35);
    box-shadow: 0 2px 6px rgb(0 0 0 / 0.5);
  }

  .stand-door:first-child .stand-handle {
    right: 18px;
  }

  .stand-door:last-child .stand-handle {
    left: 18px;
  }

  .stand-open {
    position: relative;
    border-radius: 4px;
    overflow: hidden;
    background: linear-gradient(180deg, #120c08 0%, #20160f 100%);
    box-shadow: inset 0 14px 30px rgb(0 0 0 / 0.75);
  }

  .stand-shelf {
    display: block;
    position: absolute;
    left: 0;
    right: 0;
    top: 50%;
    height: 8px;
    background: linear-gradient(180deg, #6b4a31, #3d2819);
    box-shadow: 0 6px 12px rgb(0 0 0 / 0.6);
  }

  .stand-led {
    display: block;
    position: absolute;
    left: 8%;
    right: 8%;
    top: 0;
    height: 3px;
    border-radius: 2px;
    background: var(--system-accent-color, #4c8dff);
    box-shadow:
      0 0 14px 4px color-mix(in srgb, var(--system-accent-color, #4c8dff) 70%, transparent),
      0 30px 60px 20px color-mix(in srgb, var(--system-accent-color, #4c8dff) 18%, transparent);
  }

  /* rotated planes: turned around their own top-left corner, so place() centers them where asked */
  .stand-top,
  .stand-glow,
  .stand-lip {
    display: block;
    position: absolute;
    left: -14px;
    right: -14px;
    top: -22px;
    height: 22px;
    border-radius: 6px 6px 2px 2px;
    background:
      linear-gradient(180deg, rgb(255 230 200 / 0.35) 0, transparent 4px),
      repeating-linear-gradient(90deg, rgb(255 255 255 / 0.04) 0 3px, transparent 3px 19px),
      linear-gradient(180deg, #8a6444 0%, #6b4a31 100%);
    box-shadow: 0 4px 8px rgb(0 0 0 / 0.45);
  }

  .stand-end {
    display: block;
    position: absolute;
    top: 0;
    width: 300px;
    height: 100%;
    background: linear-gradient(90deg, #4f3522 0%, #3d2819 100%);
    box-shadow: inset 0 -26px 0 #150e09;
    backface-visibility: visible;
  }

  .stand-end-left {
    left: 0;
    transform-origin: left center;
    transform: rotateY(90deg);
  }

  .stand-end-right {
    right: 0;
    transform-origin: right center;
    transform: rotateY(-90deg);
  }

  .stand-top {
    width: 1528px;
    height: 300px;
    border-radius: 6px;
    background:
      repeating-linear-gradient(
        3deg,
        rgb(255 255 255 / 0.03) 0 2px,
        transparent 2px 14px,
        rgb(0 0 0 / 0.05) 14px 16px,
        transparent 16px 30px
      ),
      linear-gradient(0deg, #7a5638 0%, #5f412a 100%);
    box-shadow:
      inset 0 -4px 0 rgb(255 225 190 / 0.35),
      inset 0 0 40px rgb(0 0 0 / 0.35);
  }

  /* the console's light on the table top */
  .console-reflection {
    display: block;
    position: absolute;
    left: calc(50% + 590px - 150px);
    bottom: 40px;
    width: 300px;
    height: 120px;
    border-radius: 50%;
    background: radial-gradient(closest-side, rgb(255 255 255 / 0.22), rgb(120 170 255 / 0.12) 50%, transparent);
  }

  /* glow on the floor under the floating console */
  .stand-glow {
    width: 1700px;
    height: 420px;
    border-radius: 50%;
    background: radial-gradient(
      closest-side,
      color-mix(in srgb, var(--system-accent-color, #4c8dff) 22%, transparent),
      transparent
    );
    pointer-events: none;
  }

  .console {
    filter: drop-shadow(0 18px 24px rgb(0 0 0 / 0.55));
  }

  .console svg {
    display: block;
    /* the reset stretches every svg to its parent's width */
    width: 250px;
    height: 380px;
    overflow: visible;
  }

  .console-lights {
    fill: var(--system-accent-color, #4c8dff);
    animation: console-breathe 3s ease-in-out infinite alternate;
  }

  .console-target .console-lights,
  .console-over .console-lights {
    animation-duration: 0.6s;
  }

  @keyframes console-breathe {
    from {
      opacity: 0.55;
    }
    to {
      opacity: 1;
    }
  }

  .console-slot {
    fill: #000;
  }

  .panel-title {
    font-size: 34px;
    font-weight: 600;
    color: #e9ecf3;
    text-align: center;
    margin-bottom: 20px;
  }

  .shelf-title {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 24px;
  }

  .shelf-page {
    font-size: 24px;
    opacity: 0.7;
  }

  .shelf-arrow {
    border: none;
    font: inherit;
    font-size: 48px;
    line-height: 1;
    width: 72px;
    height: 72px;
    border-radius: 50%;
    background: rgb(255 255 255 / 0.12);
    color: #f1e6d8;
    cursor: pointer;
    transition:
      background 0.15s ease,
      transform 0.15s ease;
  }

  .shelf-arrow:hover {
    background: rgb(255 255 255 / 0.28);
    transform: translateZ(16px) scale(1.08);
  }

  .panel-title.dark {
    color: #1a1d24;
  }

  .shelf {
    width: 1560px;
    padding: 30px 40px;
    border-radius: 20px;
    background: linear-gradient(180deg, #3b3027 0%, #2a221c 100%);
  }

  .shelf-grid {
    display: grid;
    grid-template-columns: repeat(8, 1fr);
    gap: 24px 10px;
  }

  .disc {
    position: relative;
    width: 150px;
    height: 150px;
    margin: 0 auto;
    border-radius: 50%;
    background: conic-gradient(from 20deg, #cfd4dc, #a6d8ff, #ecd9ff, #cfd4dc, #ffe2bd, #bfffe8, #cfd4dc);
    box-shadow: 0 6px 18px rgb(0 0 0 / 0.45);
  }

  .disc-label {
    position: absolute;
    inset: 22%;
    border-radius: 50%;
  }

  .disc-hole {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 11%;
    height: 11%;
    transform: translate(-50%, -50%);
    border-radius: 50%;
    background: #05060a;
  }

  .maker,
  .drawer {
    border: none;
    font: inherit;
    cursor: pointer;
    transition:
      transform 0.15s ease,
      filter 0.15s ease;
  }

  .maker {
    cursor: default;
  }

  .maker-over {
    filter: brightness(1.12) drop-shadow(0 0 70px rgb(150 200 255 / 0.95));
  }

  @keyframes maker-spin {
    to {
      transform: rotate(360deg);
    }
  }

  .drawer-out {
    transform: translateZ(60px);
    filter: brightness(1.35);
  }

  .sorter-pullout {
    position: absolute;
    left: 50%;
    bottom: 0;
    width: min(1500px, 92vw);
    height: 46vh;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    animation: pullout 0.35s cubic-bezier(0.2, 0.9, 0.3, 1.1);
    z-index: 5;
  }

  @keyframes pullout {
    from {
      transform: translateX(-50%) translateY(100%);
    }
  }

  .pullout-tabs {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 18px;
  }

  .pullout-tab,
  .pullout-close {
    border: none;
    font: inherit;
    font-size: 14px;
    padding: 8px 16px;
    border-radius: 12px 12px 0 0;
    background: rgb(70 78 94 / 0.92);
    color: #dfe4ec;
    cursor: pointer;
  }

  .pullout-back {
    margin-left: 12px;
    background: #3e63dd;
    color: white;
  }

  .pullout-path {
    font-size: 13px;
    color: white;
    text-shadow: 0 1px 4px black;
    max-width: 320px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .folder-dir .folder-body {
    background: linear-gradient(180deg, #9cc3f5 0%, #6f9ee0 100%);
  }

  .folder-dir .folder-tab {
    background: #9cc3f5;
    color: #10284d;
  }

  .folder-dir .folder-name {
    color: #10284d;
    font-weight: 600;
  }

  .pullout-tab-active {
    background: #5d6577;
    color: white;
    font-weight: 600;
  }

  .pullout-help {
    margin-left: auto;
    font-size: 13px;
    color: rgb(255 255 255 / 0.75);
    text-shadow: 0 1px 4px black;
  }

  .pullout-close {
    border-radius: 12px 12px 0 0;
    background: rgb(160 60 60 / 0.9);
  }

  .pullout-box {
    flex: 1;
    min-height: 0;
    border-radius: 18px 18px 0 0;
    /* the inside of a metal drawer, seen from above */
    background:
      linear-gradient(90deg, rgb(0 0 0 / 0.45), transparent 6%, transparent 94%, rgb(0 0 0 / 0.45)),
      linear-gradient(180deg, #2b303b 0%, #3d4452 100%);
    border: 10px solid #5d6577;
    border-bottom: none;
    box-shadow:
      0 -20px 60px rgb(0 0 0 / 0.55),
      inset 0 20px 30px rgb(0 0 0 / 0.5);
    display: flex;
    overflow: hidden;
  }

  .folder-row {
    flex: 1;
    display: flex;
    align-items: flex-end;
    gap: 0;
    padding: 40px 40px 0;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: thin;
    perspective: 900px;
  }

  /* hanging folders, standing one behind the other */
  .folder {
    flex: 0 0 auto;
    width: 150px;
    height: 80%;
    margin-right: -46px;
    position: relative;
    transform: rotateX(10deg) translateY(10px);
    transform-origin: bottom;
    transition: transform 0.18s ease, margin 0.18s ease;
    cursor: grab;
    user-select: none;
  }

  .folder:hover {
    transform: rotateX(0deg) translateY(-34px);
    margin-right: 6px;
    z-index: 2;
  }

  .folder-held {
    opacity: 0.35;
  }

  .folder-tab {
    position: absolute;
    top: -22px;
    left: var(--tab-offset);
    max-width: 70%;
    padding: 3px 10px;
    border-radius: 6px 6px 0 0;
    background: #e8d39a;
    color: #3a2f12;
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .folder-body {
    height: 100%;
    border-radius: 4px 4px 0 0;
    background: linear-gradient(180deg, #f1dfa8 0%, #d9c07e 100%);
    box-shadow:
      -6px 0 14px rgb(0 0 0 / 0.35),
      inset 0 1px 0 rgb(255 255 255 / 0.6);
    display: flex;
    flex-direction: column;
    align-items: center;
    padding-top: 26px;
    gap: 10px;
  }

  .folder-body :global(.folder-icon) {
    width: 56px;
    height: 56px;
  }

  .folder-name {
    width: 86%;
    text-align: center;
    font-size: 12px;
    color: #3a2f12;
    word-break: break-word;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .folder-empty {
    margin: auto;
    color: rgb(255 255 255 / 0.6);
    font-size: 16px;
  }

  .carried-file {
    position: fixed;
    transform: translate(-50%, -50%);
    pointer-events: none;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    z-index: 10;
    transition: transform 0.12s ease;
  }

  .carried-file.carried-over {
    transform: translate(-50%, -50%) scale(1.2);
  }

  .carried-file :global(.carried-file-icon) {
    width: 64px;
    height: 64px;
    filter: drop-shadow(0 6px 14px rgb(0 0 0 / 0.6));
  }

  .drawer:hover {
    transform: translateZ(24px);
    filter: brightness(1.2);
  }

  .drawer-label {
    font-size: 30px;
    font-weight: 600;
    color: #eef1f6;
  }

  /* the disc maker: a brushed metal burner on a wall shelf */
  .maker {
    width: 520px;
    padding: 26px 30px 34px;
    border-radius: 34px;
    background:
      repeating-linear-gradient(90deg, rgb(255 255 255 / 0.05) 0 1px, transparent 1px 3px),
      linear-gradient(160deg, #f4f5f8 0%, #c9ced8 55%, #aeb4c0 100%);
    box-shadow:
      inset 0 2px 0 rgb(255 255 255 / 0.9),
      inset 0 -6px 14px rgb(0 0 0 / 0.18),
      0 40px 60px rgb(0 0 0 / 0.45);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 18px;
  }

  /* wall shelf it sits on */
  .maker::after {
    content: "";
    position: absolute;
    left: -40px;
    right: -40px;
    bottom: -30px;
    height: 22px;
    border-radius: 6px;
    background: linear-gradient(180deg, #6b4a31, #3d2819);
    box-shadow: 0 16px 24px rgb(0 0 0 / 0.5);
  }

  .maker-top {
    width: 100%;
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .maker-name {
    font-size: 24px;
    font-weight: 700;
    letter-spacing: 0.35em;
    color: rgb(30 34 44 / 0.55);
    text-shadow: 0 1px 0 rgb(255 255 255 / 0.7);
  }

  .maker-leds {
    display: flex;
    gap: 12px;
  }

  .led {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: #6b7280;
    box-shadow: inset 0 1px 2px rgb(0 0 0 / 0.5);
  }

  .led-power {
    background: #3ddc84;
    box-shadow: 0 0 10px #3ddc84;
  }

  .maker-burning .led-busy {
    background: #ff5a4f;
    box-shadow: 0 0 12px #ff5a4f;
    animation: led-blink 0.5s steps(2) infinite;
  }

  @keyframes led-blink {
    50% {
      opacity: 0.3;
    }
  }

  .maker-window {
    position: relative;
    width: 330px;
    height: 330px;
    border-radius: 50%;
    background: radial-gradient(circle, #20242d 0%, #0d0f14 70%);
    box-shadow:
      inset 0 8px 24px rgb(0 0 0 / 0.8),
      0 0 0 8px #9aa1ae,
      0 0 0 10px rgb(255 255 255 / 0.6);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }

  .maker-platter {
    position: relative;
    width: 86%;
    height: 86%;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .maker-blank {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    background:
      radial-gradient(circle, transparent 15%, rgb(0 0 0 / 0.25) 15.5%, transparent 17%),
      conic-gradient(from 20deg, #c9ced6, #f7e7ff, #c7f0ff, #fff6c9, #c9ced6, #f7e7ff, #c7f0ff, #c9ced6);
    opacity: 0.85;
    box-shadow: 0 0 0 2px rgb(255 255 255 / 0.15);
  }

  .maker-hub {
    position: absolute;
    width: 18%;
    height: 18%;
    border-radius: 50%;
    background: radial-gradient(circle, #30343e 30%, #8a909c 32%, #5b616c 100%);
  }

  .maker-arm {
    position: absolute;
    right: 18px;
    top: 24px;
    width: 14px;
    height: 150px;
    border-radius: 7px;
    background: linear-gradient(90deg, #8a909c, #e3e6ec, #8a909c);
    transform-origin: 50% 8px;
    transform: rotate(14deg);
    transition: transform 0.6s ease;
    box-shadow: 0 4px 10px rgb(0 0 0 / 0.6);
  }

  .maker-laser {
    position: absolute;
    bottom: -6px;
    left: 50%;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    transform: translateX(-50%);
    background: #ff3b30;
    opacity: 0;
  }

  .maker-glass {
    position: absolute;
    inset: 0;
    border-radius: 50%;
    background: linear-gradient(135deg, rgb(255 255 255 / 0.28) 0%, transparent 38%, transparent 70%, rgb(255 255 255 / 0.08));
    pointer-events: none;
  }

  .maker-burning .maker-blank {
    animation: maker-spin 0.6s linear infinite;
  }

  .maker-burning .maker-arm {
    transform: rotate(32deg);
  }

  .maker-burning .maker-laser {
    opacity: 1;
    box-shadow: 0 0 16px 6px rgb(255 59 48 / 0.8);
  }

  .maker-progress {
    width: 80%;
    height: 8px;
    border-radius: 4px;
    background: rgb(0 0 0 / 0.18);
    overflow: hidden;
  }

  .maker-progress-fill {
    width: 0;
    height: 100%;
    border-radius: 4px;
    background: linear-gradient(90deg, #4c8dff, #9b6bff);
  }

  .maker-burning .maker-progress-fill {
    animation: maker-fill 1.3s ease-in-out forwards;
  }

  @keyframes maker-fill {
    to {
      width: 100%;
    }
  }

  .maker-status {
    font-size: 24px;
    color: rgb(20 24 32 / 0.65);
    max-width: 90%;
    text-align: center;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .maker-slot {
    width: 60%;
    height: 8px;
    border-radius: 4px;
    background: #111318;
    box-shadow:
      inset 0 2px 3px rgb(0 0 0 / 0.9),
      0 1px 0 rgb(255 255 255 / 0.7);
  }

  .sorter {
    width: 760px;
    padding: 30px;
    border-radius: 20px;
    background: linear-gradient(180deg, #4a5160 0%, #343a46 100%);
  }

  .sorter-drawers {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
  }

  .drawer {
    height: 110px;
    border-radius: 10px;
    background: linear-gradient(180deg, #5d6577 0%, #4b5262 100%);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
  }

  .handle {
    width: 90px;
    height: 12px;
    border-radius: 6px;
    background: #c9ced8;
  }

  @keyframes tv-breathe {
    from {
      opacity: 0.55;
    }
    to {
      opacity: 1;
    }
  }
</style>
