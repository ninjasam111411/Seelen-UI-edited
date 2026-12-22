// Playing a game "on the TV": right after a game starts, its window is made borderless and full
// size once, and the room (on top, letting clicks through to the game) shows a live picture of
// it on the TV. Over the next minutes the view moves in smoothly, keeping the TV's shape, until
// the picture fills the monitor; then the game itself is shown. The game never changes size
// on the way, so it never reloads.

import { invoke, SeelenCommand } from "@seelen-ui/lib";
import { getCurrentWindow } from "@tauri-apps/api/window";

import { TV_ON_WIDTH, tvOnView } from "./room-map.ts";

const FIND_EVERY_MS = 1000;
const FIND_FOR_MS = 90_000;
/** how often the picture is moved while growing (about 20 times a second) */
const FRAME_MS = 50;
/** how often to check on the game once it fills the monitor (still open, still in front) */
const WATCH_MS = 500;

const ENABLED_KEY = "new-ui.tv-play";
const GROW_KEY = "new-ui.tv-grow";

export function tvPlayEnabled(): boolean {
  try {
    return localStorage.getItem(ENABLED_KEY) !== "0";
  } catch {
    return true;
  }
}

/** minutes until the game fills the monitor (0: it stays on the TV) */
export function tvGrowMinutes(): number {
  try {
    const v = Number(localStorage.getItem(GROW_KEY) ?? "10");
    return Number.isFinite(v) && v >= 0 ? v : 10;
  } catch {
    return 10;
  }
}

let active = $state(false);
/** how much of the monitor's width the TV takes: TV_ON_WIDTH at the start, 1 when full */
let fraction = $state(TV_ON_WIDTH);

let gameHwnd: number | null = null;
let roomHwnd: number | null = null;
let startedAt = 0;
let launchedAt = 0;
let timer: number | undefined;
let session = 0;
let clickThrough = false;

function easeInOut(t: number) {
  return t < 0.5 ? 2 * t * t : 1 - Math.pow(-2 * t + 2, 2) / 2;
}

/** the TV's screen right now, in physical pixels inside the room's window */
function pictureRect() {
  const { screen } = tvOnView(window.innerWidth, window.innerHeight, fraction);
  const dpr = window.devicePixelRatio || 1;
  return {
    left: Math.round(screen.left * dpr),
    top: Math.round(screen.top * dpr),
    right: Math.round((screen.left + screen.width) * dpr),
    bottom: Math.round((screen.top + screen.height) * dpr),
  };
}

/** height of the top bar, in physical pixels */
function barBottom() {
  return Math.round(32 * (window.devicePixelRatio || 1));
}

async function setClickThrough(on: boolean) {
  if (clickThrough === on) return;
  clickThrough = on;
  try {
    await getCurrentWindow().setIgnoreCursorEvents(on);
  } catch (e) {
    console.error(e);
  }
}

function stop() {
  session++;
  clearTimeout(timer);
  void setClickThrough(false);
  if (gameHwnd !== null && roomHwnd !== null) {
    invoke(SeelenCommand.GameTvRelease, {
      hwnd: gameHwnd,
      room: roomHwnd,
    }).catch(console.error);
  }
  gameHwnd = null;
  active = false;
  fraction = TV_ON_WIDTH;
}

async function frame(mine: number) {
  if (mine !== session || gameHwnd === null || roomHwnd === null) return;
  const minutes = tvGrowMinutes();
  const progress =
    minutes > 0
      ? Math.min(1, (Date.now() - startedAt) / (minutes * 60_000))
      : 0;
  fraction = TV_ON_WIDTH + (1 - TV_ON_WIDTH) * easeInOut(progress);

  const full = progress >= 1;
  const rect = full ? null : pictureRect();
  let alive = false;
  try {
    alive = await invoke(SeelenCommand.GameTvShow, {
      hwnd: gameHwnd,
      room: roomHwnd,
      rect,
      coverBar: rect ? rect.top <= barBottom() : true,
    });
  } catch (e) {
    console.error(e);
  }
  if (mine !== session) return;
  if (!alive) {
    stop();
    return;
  }
  // while the picture shows, clicks go through the room to the game
  await setClickThrough(!full);
  timer = window.setTimeout(() => frame(mine), full ? WATCH_MS : FRAME_MS);
}

/** call right after a game was started */
async function start() {
  if (!tvPlayEnabled()) return;
  stop();
  const mine = ++session;
  launchedAt = Date.now();
  try {
    roomHwnd = await invoke(SeelenCommand.GetSelfWindowId);
  } catch (e) {
    console.error(e);
    return;
  }
  const until = Date.now() + FIND_FOR_MS;
  while (mine === session && Date.now() < until) {
    let found: number | null = null;
    try {
      found = await invoke(SeelenCommand.GameTvFind, {
        launchedAtMs: launchedAt,
      });
    } catch (e) {
      console.error(e);
    }
    if (found !== null && found !== undefined) {
      // give the game a moment to finish opening its window
      await new Promise((r) => setTimeout(r, 1500));
      if (mine !== session) return;
      gameHwnd = found;
      startedAt = Date.now();
      fraction = TV_ON_WIDTH;
      active = true;
      void frame(mine);
      return;
    }
    await new Promise((r) => setTimeout(r, FIND_EVERY_MS));
  }
}

class TvPlay {
  get active() {
    return active;
  }
  get fraction() {
    return fraction;
  }
  start() {
    void start();
  }
  stop() {
    stop();
  }
}

export const tvPlay = new TvPlay();
