<script lang="ts">
  // The room shown while the console is "off": three photo-real pictures of the same room, made
  // in Blender (public/room/), one per wall. Drag sideways or use the arrows to turn to another
  // wall. Front: the TV (click to turn the console on) and the console. Left: the shelves with the
  // game cases (drag one into the console, or click it). Right: the file sorter (its drawers slide
  // out) with the disc maker on top (drop files on it). A quick, still click anywhere else
  // minimizes the windows (and brings them back on the next one), like a Mac's wallpaper.

  import { onMount } from "svelte";
  import { invoke, SeelenCommand } from "@seelen-ui/lib";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import FileIcon from "libs/ui/svelte/components/Icon/FileIcon.svelte";
  import { DRAWERS, type Disc, type DrawerId, home } from "../state.svelte.ts";
  import { sounds } from "../sounds.ts";
  import {
    loadDaily,
    loadRoomTheme,
    roomOfTheDay,
    ROOM_STORAGE_KEYS,
    type Point,
    type Rect,
    ROOM_IMAGE,
    AMBIENCE,
    ROOM_MAPS,
    ROOM_THEMES,
    roomFit,
    type RoomThemeId,
    type RoomView,
    saveDaily,
    saveRoomTheme,
    tvOnView,
    VIEWS,
  } from "../room-map.ts";
  import DiscFace from "./DiscFace.svelte";
  import GameCover from "./GameCover.svelte";
  import Ambience from "./Ambience.svelte";
  import { loadFlag, RoomSound, saveFlag } from "../room-sound.ts";

  interface Props {
    tvTitle: string;
    tvHint: string;
    /** zoomed into the TV (while turning on, or just before the room shows again) */
    zoomed: boolean;
    /** a game plays on the TV: how much of the monitor's width the TV takes (grows over time) */
    gameFraction?: number | null;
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
    gameFraction = null,
    discs,
    onTurnOn,
    onBackground,
    onPlayDisc,
    drawerLabel,
    burning,
    onBurnPath,
    onDiscMenu,
  }: Props = $props();

  // which look the room has (living room, jungle, ...)
  let theme = $state<RoomThemeId>(loadDaily() ? roomOfTheDay() : loadRoomTheme());
  let themeMenu = $state(false);
  // moving touches and background sound, both remembered
  let motion = $state(loadFlag("motion"));
  let sound = $state(loadFlag("sound"));
  const roomSound = new RoomSound();
  $effect(() => {
    if (sound && !zoomed) roomSound.play(theme);
    else roomSound.stop();
  });
  function toggleSound() {
    sound = !sound;
    saveFlag("sound", sound);
  }
  function toggleMotion() {
    motion = !motion;
    saveFlag("motion", motion);
  }

  // settings (another window) can change the look, sound or motion: follow it
  $effect(() => {
    const onStorage = (e: StorageEvent) => {
      if (!e.key || !ROOM_STORAGE_KEYS.some((k) => e.key!.endsWith(k))) return;
      theme = loadDaily() ? roomOfTheDay() : loadRoomTheme();
      sound = loadFlag("sound");
      motion = loadFlag("motion");
    };
    window.addEventListener("storage", onStorage);
    // with "a different room every day", switch at midnight too
    const timer = window.setInterval(() => {
      if (loadDaily() && theme !== roomOfTheDay()) theme = roomOfTheDay();
    }, 60_000);
    return () => {
      window.removeEventListener("storage", onStorage);
      clearInterval(timer);
    };
  });

  // keyboard: arrows turn, Enter turns the TV on, Escape closes a drawer
  $effect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (zoomed || e.defaultPrevented) return;
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable)) return;
      if (e.key === "Escape" && sorterDrawer) {
        closeSorter();
      } else if (sorterDrawer) {
        return;
      } else if (e.key === "ArrowLeft") {
        turnBy(-1);
      } else if (e.key === "ArrowRight") {
        turnBy(1);
      } else if (e.key === "Enter" && view === "front") {
        onTurnOn();
      } else {
        return;
      }
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // load the other walls of this look ahead of time, so turning never shows a blank wall
  $effect(() => {
    for (const w of VIEWS) {
      const img = new Image();
      img.src = `./room/${theme}-${w}.jpg`;
    }
  });

  /** where things are in the current look's pictures */
  const map = $derived(ROOM_MAPS[theme]);
  function pickTheme(id: RoomThemeId) {
    theme = id;
    saveRoomTheme(id);
    // choosing a look by hand turns "a different room every day" off
    saveDaily(false);
    themeMenu = false;
  }

  const DRAG_THRESHOLD = 6;
  /** how far a sideways drag has to go to turn to the next wall */
  const TURN_DRAG = 90;
  /** time the pictures take to change */
  const TURN_MS = 650;
  const SHELF_SIZE = 16;

  // ─── fitting the pictures to the monitor (they cover it, like a wallpaper) ──────────────────
  let width = $state(window.innerWidth);
  let height = $state(window.innerHeight);
  const fit = $derived(roomFit(width, height));

  function at([px, py]: Point) {
    return { x: fit.x + px * ROOM_IMAGE.width * fit.scale, y: fit.y + py * ROOM_IMAGE.height * fit.scale };
  }

  function box([x0, y0, x1, y1]: Rect) {
    const a = at([x0, y0]);
    const b = at([x1, y1]);
    return { left: a.x, top: a.y, width: b.x - a.x, height: b.y - a.y };
  }

  function quadBox(quad: Point[]): Rect {
    const xs = quad.map((p) => p[0]);
    const ys = quad.map((p) => p[1]);
    return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
  }

  function px(value: number) {
    return `${value}px`;
  }

  onMount(() => {
    const onResize = () => {
      width = window.innerWidth;
      height = window.innerHeight;
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  });

  // ─── turning between the walls ──────────────────────────────────────────────────────────────
  let view = $state<RoomView>("front");
  /** the wall the room turned from, still fading out */
  let leaving = $state<RoomView | null>(null);
  let turning = $state(false);

  function turnTo(next: RoomView, then?: () => void) {
    if (next === view) {
      then?.();
      return;
    }
    leaving = view;
    view = next;
    turning = true;
    sounds.move();
    setTimeout(() => {
      leaving = null;
      turning = false;
      then?.();
    }, TURN_MS);
  }

  function turnBy(step: number) {
    const next = VIEWS[VIEWS.indexOf(view) + step];
    if (next) turnTo(next);
  }

  /** -1: the wall is to the left of the one in front, 1: to the right */
  function side(of: RoomView) {
    return Math.sign(VIEWS.indexOf(of) - VIEWS.indexOf(view));
  }

  // ─── zooming into the TV when the console turns on ──────────────────────────────────────────
  const tvRect = $derived(box(quadBox(map.front.tv)));
  // the console on: the view moves up to the TV, which then shows the home menu
  const zoomTransform = $derived(
    gameFraction !== null
      ? tvOnView(width, height, gameFraction).transform
      : zoomed
        ? tvOnView(width, height).transform
        : "none",
  );

  $effect(() => {
    if (zoomed && view !== "front") {
      view = "front";
      leaving = null;
    }
  });

  function turnOn(e: MouseEvent) {
    e.stopPropagation();
    if (dragged) return;
    onTurnOn();
  }

  // ─── pressing on the room: a still click minimizes the windows, a drag turns ────────────────
  let press: { x: number; y: number; moved: boolean } | null = null;
  /** the last press was a drag, so its click is ignored */
  let dragged = false;

  function onRoomDown(e: PointerEvent) {
    if (e.button !== 0 || zoomed) return;
    // the boxes of the discs are checked by hand: they are small and easy to miss
    const hit = view === "left" ? discAt(e.clientX, e.clientY) : undefined;
    if (hit) {
      grabDisc(e, hit);
      return;
    }
    press = { x: e.clientX, y: e.clientY, moved: false };
  }

  function onRoomClick(e: MouseEvent) {
    if (dragged || zoomed || e.target !== e.currentTarget) return;
    onBackground();
  }

  function onPointerMove(e: PointerEvent) {
    if (file) {
      moveFile(e);
      return;
    }
    if (disc) {
      moveDisc(e);
      return;
    }
    if (press && !press.moved && Math.hypot(e.clientX - press.x, e.clientY - press.y) > DRAG_THRESHOLD) {
      press = { ...press, moved: true };
    }
  }

  function onPointerUp(e: PointerEvent) {
    dragged = !!press?.moved;
    if (press?.moved && !sorterDrawer) {
      const dx = e.clientX - press.x;
      // dragging the picture to the right shows what is to the left, like turning your head
      if (Math.abs(dx) > TURN_DRAG) turnBy(dx > 0 ? -1 : 1);
    }
    press = null;
    if (file) dropFile();
    if (disc) dropDisc();
  }

  function onWheel(e: WheelEvent) {
    if (zoomed || sorterDrawer || turning) return;
    const delta = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
    if (Math.abs(delta) > 30) turnBy(delta > 0 ? 1 : -1);
  }

  // ─── the shelves: 16 game cases at a time, the arrows flip to the next ones ─────────────────
  let shelfPage = $state(0);
  const shelfPages = $derived(Math.max(1, Math.ceil(discs.length / SHELF_SIZE)));
  const page = $derived(Math.min(shelfPage, shelfPages - 1));
  const shelfDiscs = $derived(discs.slice(page * SHELF_SIZE, (page + 1) * SHELF_SIZE));
  const shelfArrows = $derived.by(() => {
    const slots = map.left.slots;
    if (!slots.length) return null;
    const all = quadBox(slots.flat());
    return box([all[0], all[3] + 0.04, all[2], all[3] + 0.09]);
  });

  function flipShelf(e: MouseEvent, step: number) {
    e.stopPropagation();
    shelfPage = (page + step + shelfPages) % shelfPages;
    sounds.move();
  }

  // ─── carrying a game case to the console ────────────────────────────────────────────────────
  let disc = $state<{ disc: Disc; x: number; y: number; overConsole: boolean } | null>(null);
  let consoleEl: HTMLDivElement | undefined = $state();
  /** where the case was picked up: let go there, it is a click and the disc just goes in */
  let grabbedAt = { x: 0, y: 0 };

  /** the shelf disc whose on-screen box holds the point */
  function discAt(x: number, y: number): Disc | undefined {
    if (zoomed || sorterDrawer) return undefined;
    for (const el of Array.from(document.querySelectorAll<HTMLElement>("[data-disc-id]"))) {
      const rect = el.getBoundingClientRect();
      if (rect.width <= 0) continue;
      if (x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom) {
        return shelfDiscs.find((d) => d.id === el.dataset.discId);
      }
    }
    return undefined;
  }

  function grabDisc(e: PointerEvent, item: Disc) {
    if (e.button !== 0 || zoomed) return;
    e.stopPropagation();
    e.preventDefault();
    press = null;
    grabbedAt = { x: e.clientX, y: e.clientY };
    disc = { disc: item, x: e.clientX, y: e.clientY, overConsole: false };
    sounds.select();
  }

  function moveDisc(e: PointerEvent) {
    if (!disc) return;
    const moved = Math.hypot(e.clientX - grabbedAt.x, e.clientY - grabbedAt.y) > DRAG_THRESHOLD;
    // carrying it away from the shelf: turn to face the console
    if (moved && view === "left" && !turning) turnTo("front");
    const rect = consoleEl?.getBoundingClientRect();
    const pad = 80;
    const over = view === "front" && !turning && !!rect &&
      e.clientX > rect.left - pad &&
      e.clientX < rect.right + pad &&
      e.clientY > rect.top - pad &&
      e.clientY < rect.bottom + pad;
    disc = { ...disc, x: e.clientX, y: e.clientY, overConsole: over };
  }

  function dropDisc() {
    if (!disc) return;
    const dropped = disc;
    disc = null;
    const clicked = Math.hypot(dropped.x - grabbedAt.x, dropped.y - grabbedAt.y) < DRAG_THRESHOLD;
    if (dropped.overConsole || clicked) insertDisc(dropped.disc, dropped.x, dropped.y);
    else if (view === "front") turnTo("left");
  }

  // ─── putting a disc in: it flies to the slot, slides in with a thunk, the console lights up ──
  let inserting = $state<{ disc: Disc; x: number; y: number } | null>(null);
  let insertEl: HTMLDivElement | undefined = $state();
  /** the console just took a disc: flash of light and a little jolt of the room */
  let thunk = $state(false);

  function insertDisc(item: Disc, x: number, y: number) {
    if (inserting) return;
    inserting = { disc: item, x, y };
    turnTo("front");
  }

  $effect(() => {
    const el = insertEl;
    const ins = inserting;
    if (!el || !ins) return;
    let animation: Animation | undefined;
    let contact: ReturnType<typeof setTimeout> | undefined;
    // the room may still be turning to the console: aim once it stopped
    const start = setTimeout(
      () => {
        const rect = consoleEl?.getBoundingClientRect();
        const tx = rect ? rect.left + rect.width / 2 : window.innerWidth / 2;
        // the slot is near the top of the console
        const ty = rect ? rect.top + rect.height * 0.2 : window.innerHeight / 2;
        const dx = tx - ins.x;
        const dy = ty - ins.y;
        const to = (x: number, y: number, sx: number, sy: number, turn: number) =>
          `translate(calc(-50% + ${x}px), calc(-50% + ${y}px)) scale(${sx}, ${sy}) rotate(${turn}deg)`;
        animation = el.animate(
          [
            { transform: to(0, 0, 1, 1, 0), opacity: 1, offset: 0 },
            { transform: to(dx, dy - 50, 0.45, 0.45, 300), opacity: 1, offset: 0.55 },
            // lines up with the slot, edge on
            { transform: to(dx, dy - 10, 0.3, 0.06, 360), opacity: 1, offset: 0.8 },
            // and slides in
            { transform: to(dx, dy + 6, 0.22, 0.03, 360), opacity: 0, offset: 1 },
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
      turning ? TURN_MS : 0,
    );
    return () => {
      clearTimeout(start);
      clearTimeout(contact);
      animation?.cancel();
    };
  });

  // ─── the file sorter: a drawer slides out and its files can be flipped through ──────────────
  let sorterDrawer = $state<DrawerId | null>(null);

  function openDrawer(e: MouseEvent, drawer: DrawerId) {
    e.stopPropagation();
    if (dragged) return;
    sounds.select();
    turnTo("right");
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
  }

  /** wheel over the open drawer flips through the files */
  let folderRow: HTMLDivElement | undefined = $state();
  function flip(e: WheelEvent) {
    e.stopPropagation();
    e.preventDefault();
    folderRow?.scrollBy({ left: (e.deltaY + e.deltaX) * 1.4 });
  }

  // ─── carrying a file to the disc maker (from the sorter or from Explorer) ───────────────────
  let makerEl: HTMLDivElement | undefined = $state();
  let file = $state<{ path: string; title: string; iconPath: string | null; x: number; y: number; moved: boolean } | null>(
    null,
  );
  /** something is held over the disc maker */
  let overMaker = $state(false);

  /** whether a screen point is on the disc maker (only while its wall is in view) */
  function onMaker(x: number, y: number): boolean {
    if (view !== "right" || zoomed) return false;
    const rect = makerEl?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return false;
    const pad = 60;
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
</script>

<svelte:window onpointermove={onPointerMove} onpointerup={onPointerUp} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
  class="room"
  class:room-thunk={thunk}
  onpointerdown={onRoomDown}
  onwheel={onWheel}
>
  <div
    class="room-zoom"
    class:room-zoomed={zoomed && gameFraction === null}
    class:room-gaming={gameFraction !== null}
    style:transform={zoomTransform}
  >
    {#each VIEWS as wall (wall)}
      {#if wall === view || wall === leaving}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div
          class="wall"
          class:wall-active={wall === view}
          class:wall-from-left={wall === view && leaving !== null && VIEWS.indexOf(leaving) < VIEWS.indexOf(wall)}
          class:wall-from-right={wall === view && leaving !== null && VIEWS.indexOf(leaving) > VIEWS.indexOf(wall)}
          class:wall-leaving={wall === leaving}
          style:--leave-dir={wall === leaving ? side(wall) : 0}
          onclick={onRoomClick}
        >
          <img
            class="wall-picture"
            src={`./room/${theme}-${wall}.jpg`}
            alt=""
            draggable="false"
            style:left={px(fit.x)}
            style:top={px(fit.y)}
            style:width={px(ROOM_IMAGE.width * fit.scale)}
            style:height={px(ROOM_IMAGE.height * fit.scale)}
          />
          {#if AMBIENCE[theme][wall]}
            <div
              class="wall-ambience"
              style:left={px(fit.x)}
              style:top={px(fit.y)}
              style:width={px(ROOM_IMAGE.width * fit.scale)}
              style:height={px(ROOM_IMAGE.height * fit.scale)}
            >
              <Ambience
                effects={AMBIENCE[theme][wall] ?? []}
                width={ROOM_IMAGE.width * fit.scale}
                height={ROOM_IMAGE.height * fit.scale}
                running={motion && wall === view && !zoomed && !sorterDrawer}
              />
            </div>
          {/if}

          {#if wall === "front"}
            <!-- the TV's screen: the console's standby picture, click to turn it on -->
            <button
              class="tv-screen"
              style:left={px(tvRect.left)}
              style:top={px(tvRect.top)}
              style:width={px(tvRect.width)}
              style:height={px(tvRect.height)}
              style:--tv-size={px(tvRect.width / 30)}
              onclick={turnOn}
            >
              <span class="tv-title">{tvTitle}</span>
              <span class="tv-hint">{tvHint}</span>
            </button>
            {@const c = box(map.front.console)}
            <div
              class="console-spot"
              class:console-target={!!disc || !!inserting}
              class:console-over={disc?.overConsole}
              class:console-thunk={thunk}
              bind:this={consoleEl}
              style:left={px(c.left)}
              style:top={px(c.top)}
              style:width={px(c.width)}
              style:height={px(c.height)}
            ></div>
          {:else if wall === "left"}
            {#each map.left.slots as slot, i (i)}
              {@const item = shelfDiscs[i]}
              {#if item}
                {@const b = box(quadBox(slot))}
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <div
                  class="game-case"
                  class:case-taken={disc?.disc.id === item.id || inserting?.disc.id === item.id}
                  data-disc-id={item.id}
                  title={item.title}
                  style:left={px(b.left)}
                  style:top={px(b.top)}
                  style:width={px(b.width)}
                  style:height={px(b.height)}
                  onpointerdown={(e) => grabDisc(e, item)}
                  oncontextmenu={(e) => {
                    e.stopPropagation();
                    onDiscMenu(e, item);
                  }}
                >
                  <GameCover disc={item} showTitle={false} />
                </div>
              {/if}
            {/each}
            {#if shelfPages > 1 && shelfArrows}
              <div
                class="shelf-pager"
                style:left={px(shelfArrows.left)}
                style:top={px(shelfArrows.top)}
                style:width={px(shelfArrows.width)}
                style:height={px(shelfArrows.height)}
              >
                <button class="shelf-arrow" onclick={(e) => flipShelf(e, -1)} aria-label="Previous shelf">‹</button>
                <span class="shelf-page">{page + 1} / {shelfPages}</span>
                <button class="shelf-arrow" onclick={(e) => flipShelf(e, 1)} aria-label="Next shelf">›</button>
              </div>
            {/if}
          {:else}
            {@const m = box(map.right.maker)}
            <div
              class="maker-spot"
              class:maker-over={overMaker}
              class:maker-burning={!!burning}
              bind:this={makerEl}
              style:left={px(m.left)}
              style:top={px(m.top)}
              style:width={px(m.width)}
              style:height={px(m.height)}
            >
              <span class="maker-status">
                {burning ? `Making ${burning}…` : "Drop a file here to make a disc"}
              </span>
            </div>
            {#each DRAWERS as drawer, i (drawer)}
              {@const d = map.right.drawers[i]}
              {@const l = map.right.labels[i]}
              {#if d && l}
                {@const db = box(d)}
                {@const lb = box(l)}
                <button
                  class="drawer-spot"
                  class:drawer-open={sorterDrawer === drawer}
                  style:left={px(db.left)}
                  style:top={px(db.top)}
                  style:width={px(db.width)}
                  style:height={px(db.height)}
                  onclick={(e) => openDrawer(e, drawer)}
                  aria-label={drawerLabel(drawer)}
                ></button>
                <span
                  class="drawer-label"
                  style:left={px(lb.left)}
                  style:top={px(lb.top)}
                  style:width={px(lb.width)}
                  style:height={px(lb.height)}
                  style:font-size={px(lb.height * 0.5)}
                >
                  {drawerLabel(drawer)}
                </span>
              {/if}
            {/each}
          {/if}
        </div>
      {/if}
    {/each}
  </div>

  <!-- soft film look: darker corners -->
  <div class="vignette"></div>

  {#if !zoomed && !sorterDrawer}
    <!-- pick the room's look -->
    <div class="theme-pick">
      <button
        class="theme-button"
        onclick={(e) => {
          e.stopPropagation();
          themeMenu = !themeMenu;
        }}
      >{ROOM_THEMES.find((t) => t.id === theme)?.name ?? "Room"}</button>
      <button
        class="theme-button theme-toggle"
        class:theme-toggle-off={!sound}
        onclick={(e) => {
          e.stopPropagation();
          toggleSound();
        }}
      >{sound ? "Sound on" : "Sound off"}</button>
      <button
        class="theme-button theme-toggle"
        class:theme-toggle-off={!motion}
        onclick={(e) => {
          e.stopPropagation();
          toggleMotion();
        }}
      >{motion ? "Motion on" : "Motion off"}</button>
      {#if themeMenu}
        <div class="theme-menu">
          {#each ROOM_THEMES as t (t.id)}
            <button
              class="theme-item"
              class:theme-item-on={t.id === theme}
              onclick={(e) => {
                e.stopPropagation();
                pickTheme(t.id);
              }}
            >
              <img src={`./room/${t.id}-front.jpg`} alt="" draggable="false" />
              <span>{t.name}</span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
    {#if VIEWS.indexOf(view) > 0}
      <button
        class="turn turn-left"
        onclick={(e) => {
          e.stopPropagation();
          turnBy(-1);
        }}
        aria-label="Turn left"
      >‹</button>
    {/if}
    {#if VIEWS.indexOf(view) < VIEWS.length - 1}
      <button
        class="turn turn-right"
        onclick={(e) => {
          e.stopPropagation();
          turnBy(1);
        }}
        aria-label="Turn right"
      >›</button>
    {/if}
  {/if}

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
  {#if disc && Math.hypot(disc.x - grabbedAt.x, disc.y - grabbedAt.y) > DRAG_THRESHOLD}
    <div class="carried-disc" class:carried-over={disc.overConsole} style:left={disc.x + "px"} style:top={disc.y + "px"}>
      <DiscFace cover={disc.disc.cover} iconPath={disc.disc.iconPath} iconUmid={disc.disc.iconUmid} spinning />
      <span class="carried-title">{disc.disc.title}</span>
    </div>
  {/if}
</div>

<style>
  /* the widget's reset makes every element inline: the room's pieces are blocks */
  .room,
  .room-zoom,
  .wall,
  .wall-picture,
  .tv-screen,
  .console-spot,
  .game-case,
  .maker-spot,
  .drawer-spot,
  .vignette,
  .turn {
    display: block;
  }

  .room {
    position: absolute;
    inset: 0;
    overflow: hidden;
    background: #07080b;
  }

  .room-zoom {
    position: absolute;
    inset: 0;
    transform-origin: 0 0;
    transition: transform 0.65s cubic-bezier(0.65, 0, 0.35, 1);
  }

  .wall {
    position: absolute;
    inset: 0;
    animation: wall-in 0.65s cubic-bezier(0.4, 0, 0.2, 1);
  }

  .wall-from-left {
    --from: 7%;
  }

  .wall-from-right {
    --from: -7%;
  }

  .wall-leaving {
    pointer-events: none;
    animation: wall-out 0.65s cubic-bezier(0.4, 0, 0.2, 1) forwards;
  }

  @keyframes wall-in {
    from {
      opacity: 0;
      transform: translateX(var(--from, 0)) scale(1.04);
      filter: blur(6px);
    }
  }

  @keyframes wall-out {
    to {
      opacity: 0;
      transform: translateX(calc(var(--leave-dir) * -7%)) scale(1.04);
      filter: blur(6px);
    }
  }

  /* the console on: the room around the TV goes soft and dim, like a camera focused on the screen */
  .room-zoomed .wall-picture {
    filter: blur(2.5px) brightness(0.6);
  }

  .wall-picture {
    transition: filter 0.65s ease;
    position: absolute;
    max-width: none;
    max-height: none;
    user-select: none;
    pointer-events: none;
  }

  /* ─── front wall ─── */
  .tv-screen {
    position: absolute;
    border: none;
    padding: 0;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: calc(var(--tv-size) * 0.8);
    background:
      radial-gradient(120% 90% at 50% 40%, rgb(40 70 140 / 0.55), transparent 70%),
      linear-gradient(180deg, #0b1630 0%, #060a18 100%);
    box-shadow:
      0 0 calc(var(--tv-size) * 4) rgb(80 130 255 / 0.25),
      inset 0 0 calc(var(--tv-size) * 3) rgb(0 0 0 / 0.6);
    transition:
      box-shadow 0.3s ease,
      filter 0.3s ease;
  }

  .tv-screen:hover {
    filter: brightness(1.25);
    box-shadow:
      0 0 calc(var(--tv-size) * 6) rgb(110 160 255 / 0.45),
      inset 0 0 calc(var(--tv-size) * 3) rgb(0 0 0 / 0.5);
  }

  .tv-title {
    display: block;
    font-size: calc(var(--tv-size) * 1.6);
    font-weight: 300;
    letter-spacing: 0.4em;
    color: rgb(220 230 255 / 0.85);
    text-shadow: 0 0 calc(var(--tv-size) * 1.2) rgb(120 160 255 / 0.6);
  }

  .tv-hint {
    display: block;
    font-size: calc(var(--tv-size) * 0.7);
    padding: calc(var(--tv-size) * 0.25) calc(var(--tv-size) * 0.8);
    border-radius: 999px;
    color: rgb(200 210 235 / 0.75);
    background: rgb(255 255 255 / 0.07);
    animation: hint-breathe 2.6s ease-in-out infinite alternate;
  }

  @keyframes hint-breathe {
    from {
      opacity: 0.55;
    }
    to {
      opacity: 1;
    }
  }

  .console-spot {
    position: absolute;
    pointer-events: none;
    border-radius: 12%;
    transition: box-shadow 0.25s ease;
  }

  .console-target {
    box-shadow: 0 0 40px 6px rgb(110 160 255 / 0.45);
  }

  .console-over {
    box-shadow: 0 0 70px 14px rgb(140 190 255 / 0.85);
  }

  .console-thunk {
    animation: console-flash 0.7s ease-out;
  }

  @keyframes console-flash {
    from {
      box-shadow: 0 0 90px 24px rgb(150 200 255 / 1);
    }
  }

  /* ─── left wall: the game cases on the shelves ─── */
  .game-case {
    position: absolute;
    cursor: grab;
    border-radius: 3px;
    overflow: hidden;
    background: #111;
    box-shadow:
      0 6px 14px rgb(0 0 0 / 0.65),
      inset 0 0 0 1px rgb(255 255 255 / 0.08);
    transform-origin: 50% 100%;
    transition:
      transform 0.18s ease,
      box-shadow 0.18s ease;
  }

  /* a thin plastic spine shine, like a real case */
  .game-case::after {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(100deg, rgb(255 255 255 / 0.14) 0%, transparent 18%, transparent 80%, rgb(0 0 0 / 0.25));
    pointer-events: none;
  }

  .game-case:hover {
    transform: translateY(-6%) scale(1.06);
    box-shadow:
      0 14px 24px rgb(0 0 0 / 0.7),
      0 0 24px rgb(255 190 120 / 0.35);
  }

  .game-case :global(img),
  .game-case :global(.ch-cover-generated) {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .case-taken {
    opacity: 0.2;
  }

  .shelf-pager {
    position: absolute;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 18px;
    pointer-events: none;
  }

  .shelf-arrow {
    display: block;
    pointer-events: auto;
    border: none;
    width: 42px;
    height: 42px;
    border-radius: 50%;
    font-size: 26px;
    line-height: 1;
    color: #f4e7d6;
    background: rgb(0 0 0 / 0.45);
    cursor: pointer;
  }

  .shelf-arrow:hover {
    background: rgb(0 0 0 / 0.7);
  }

  .shelf-page {
    font-size: 15px;
    color: rgb(244 231 214 / 0.8);
    text-shadow: 0 1px 4px black;
  }

  /* ─── right wall: disc maker and file sorter ─── */
  .maker-spot {
    position: absolute;
    border-radius: 10px;
    transition: box-shadow 0.25s ease;
  }

  .maker-over {
    box-shadow:
      0 0 60px 12px rgb(130 180 255 / 0.7),
      inset 0 0 40px rgb(130 180 255 / 0.35);
  }

  .maker-burning {
    animation: maker-burn 0.9s ease-in-out infinite alternate;
  }

  @keyframes maker-burn {
    from {
      box-shadow: 0 0 20px 4px rgb(255 120 80 / 0.4);
    }
    to {
      box-shadow: 0 0 60px 14px rgb(130 180 255 / 0.7);
    }
  }

  .maker-status {
    position: absolute;
    left: 50%;
    top: -34px;
    transform: translateX(-50%);
    white-space: nowrap;
    font-size: 14px;
    padding: 5px 14px;
    border-radius: 999px;
    color: white;
    background: rgb(0 0 0 / 0.55);
    opacity: 0;
    transition: opacity 0.2s ease;
  }

  .maker-spot:hover .maker-status,
  .maker-over .maker-status,
  .maker-burning .maker-status {
    opacity: 1;
  }

  .drawer-spot {
    position: absolute;
    border: none;
    padding: 0;
    background: transparent;
    border-radius: 4px;
    cursor: pointer;
    transition:
      background 0.15s ease,
      box-shadow 0.15s ease;
  }

  .drawer-spot:hover,
  .drawer-open {
    background: rgb(255 220 170 / 0.08);
    box-shadow: inset 0 0 0 1px rgb(255 220 170 / 0.25);
  }

  .drawer-label {
    position: absolute;
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
    font-weight: 600;
    letter-spacing: 0.04em;
    color: #2b1d0c;
    text-transform: uppercase;
    overflow: hidden;
    white-space: nowrap;
  }

  /* ─── whole room ─── */
  .vignette {
    position: absolute;
    inset: 0;
    pointer-events: none;
    background: radial-gradient(ellipse at 50% 50%, transparent 55%, rgb(0 0 0 / 0.55) 100%);
  }

  .turn {
    position: absolute;
    top: 50%;
    width: 56px;
    height: 120px;
    transform: translateY(-50%);
    border: none;
    font-size: 44px;
    color: rgb(255 255 255 / 0.7);
    background: transparent;
    opacity: 0.35;
    cursor: pointer;
    transition:
      opacity 0.2s ease,
      background 0.2s ease;
  }

  .turn:hover {
    opacity: 1;
    background: rgb(0 0 0 / 0.3);
  }

  .turn-left {
    left: 0;
    border-radius: 0 16px 16px 0;
  }

  .turn-right {
    right: 0;
    border-radius: 16px 0 0 16px;
  }

  .carried-title {
    display: block;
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

  @keyframes maker-spin {
    to {
      transform: rotate(360deg);
    }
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
    background: rgb(42 30 20 / 0.94);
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
    background: #6b4a31;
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
      linear-gradient(180deg, #140e09 0%, #24180f 100%);
    border: 10px solid #4a3322;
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

  .theme-pick {
    display: flex;
    gap: 8px;
    position: absolute;
    left: 24px;
    bottom: 24px;
    z-index: 30;
  }
  .theme-button {
    display: block;
    padding: 8px 16px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.25);
    background: rgba(10, 12, 16, 0.45);
    backdrop-filter: blur(12px);
    color: #fff;
    font-size: 13px;
    letter-spacing: 0.04em;
    cursor: pointer;
  }
  .theme-toggle-off {
    color: rgba(255, 255, 255, 0.55);
  }
  .theme-button:hover {
    background: rgba(255, 255, 255, 0.18);
  }
  .theme-menu {
    display: flex;
    flex-wrap: wrap;
    width: 616px;
    gap: 12px;
    position: absolute;
    left: 0;
    bottom: 48px;
    padding: 12px;
    border-radius: 16px;
    background: rgba(10, 12, 16, 0.6);
    backdrop-filter: blur(16px);
    border: 1px solid rgba(255, 255, 255, 0.15);
  }
  .theme-item {
    display: flex;
    flex: none;
    width: 184px;
    flex-direction: column;
    gap: 6px;
    padding: 0;
    background: none;
    border: 2px solid transparent;
    border-radius: 10px;
    color: #fff;
    font-size: 12px;
    cursor: pointer;
    overflow: hidden;
  }
  .theme-item img {
    display: block;
    width: 100%;
    height: 101px;
    object-fit: cover;
  }
  .theme-item span {
    display: block;
    padding: 0 8px 6px;
    text-align: left;
  }
  .theme-item-on {
    border-color: #fff;
  }
  .wall-ambience {
    display: block;
    position: absolute;
    pointer-events: none;
  }
  /* a game plays on the TV: the room stays sharp around it and follows each step slowly */
  .room-gaming {
    /* moved about 20 times a second, in step with the game's picture */
    transition: none;
  }
  .room-gaming .wall-picture {
    filter: brightness(0.8);
  }
</style>
