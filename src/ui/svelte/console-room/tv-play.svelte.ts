// Playing a game "on the TV": right after a game starts, its window is shown without its frame
// over the room's TV, with the room around it, and over the next minutes the view slowly moves
// in until the game fills the monitor, like leaning in towards the screen.

import { invoke, SeelenCommand } from "@seelen-ui/lib";

import { TV_ON_WIDTH, tvOnView } from "./room-map.ts";

const FIND_EVERY_MS = 1000;
const FIND_FOR_MS = 90_000;
const STEP_MS = 2000;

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
/** where the game's window was put last, to notice when the user moves it themselves */
let lastRect: {
  left: number;
  top: number;
  right: number;
  bottom: number;
} | null = null;
let timer: number | undefined;
let session = 0;

function easeInOut(t: number) {
  return t < 0.5 ? 2 * t * t : 1 - Math.pow(-2 * t + 2, 2) / 2;
}

/** where the TV's screen is right now, in screen pixels */
function screenRect() {
  const dpr = window.devicePixelRatio || 1;
  if (fraction >= 0.999) {
    // the whole monitor at the end
    const left = Math.round(window.screenX * dpr);
    const top = Math.round(window.screenY * dpr);
    return {
      left,
      top,
      right: left + Math.round(window.innerWidth * dpr),
      bottom: top + Math.round(window.innerHeight * dpr),
    };
  }
  const { screen } = tvOnView(window.innerWidth, window.innerHeight, fraction);
  const left = Math.round((window.screenX + screen.left) * dpr);
  const top = Math.round((window.screenY + screen.top) * dpr);
  return {
    left,
    top,
    right: left + Math.round(screen.width * dpr),
    bottom: top + Math.round(screen.height * dpr),
  };
}

async function place(): Promise<boolean> {
  if (gameHwnd === null || roomHwnd === null) return false;
  try {
    return await invoke(SeelenCommand.GameTvPlace, {
      hwnd: gameHwnd,
      rect: screenRect(),
      room: roomHwnd,
    });
  } catch (e) {
    console.error(e);
    return false;
  }
}

function stop() {
  session++;
  clearTimeout(timer);
  if (gameHwnd !== null && roomHwnd !== null) {
    invoke(SeelenCommand.GameTvRelease, {
      hwnd: gameHwnd,
      room: roomHwnd,
    }).catch(console.error);
  }
  gameHwnd = null;
  lastRect = null;
  active = false;
  fraction = TV_ON_WIDTH;
}

async function step(mine: number) {
  if (mine !== session) return;
  const minutes = tvGrowMinutes();
  const progress =
    minutes > 0
      ? Math.min(1, (Date.now() - startedAt) / (minutes * 60_000))
      : 0;
  fraction = TV_ON_WIDTH + (1 - TV_ON_WIDTH) * easeInOut(progress);
  // the room zooms with a transition as long as the step, the game window is placed where the
  // TV will be at the end of it
  const alive = await place();
  if (mine !== session) return;
  if (!alive) {
    stop();
    return;
  }
  timer = window.setTimeout(
    () => step(mine),
    progress >= 1 ? STEP_MS * 2 : STEP_MS,
  );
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
      step(mine);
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
  /** how long the room takes to follow one step */
  get stepMs() {
    return STEP_MS;
  }
  start() {
    void start();
  }
  stop() {
    stop();
  }
}

export const tvPlay = new TvPlay();
