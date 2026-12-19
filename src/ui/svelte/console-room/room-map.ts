// Where things are in the rendered room pictures (made in Blender, see public/room/). Every point
// is a fraction of the picture: [0, 0] is its top left corner and [1, 1] its bottom right one.
// Rects are [left, top, right, bottom]; quads are four corners, clockwise from the top left.

export type Point = [number, number];
export type Rect = [number, number, number, number];

/** size of the rendered pictures, in pixels */
export const ROOM_IMAGE = { width: 2560, height: 1440 };

export const VIEWS = ["left", "front", "right"] as const;
export type RoomView = (typeof VIEWS)[number];

export const ROOM_MAP = {
  front: {
    /** the TV's screen */
    tv: [
      [0.33346, 0.18481],
      [0.66654, 0.18481],
      [0.66595, 0.52257],
      [0.33405, 0.52257],
    ] as Point[],
    /** the console standing on the TV stand */
    console: [0.6086, 0.51312, 0.64744, 0.66505] as Rect,
  },
  left: {
    /** the 16 places on the two shelves where the game cases stand, top shelf first */
    slots: [
      [
        [0.18019, 0.20309],
        [0.22699, 0.20309],
        [0.22736, 0.31426],
        [0.18062, 0.31426],
      ],
      [
        [0.26488, 0.20309],
        [0.31168, 0.20309],
        [0.31193, 0.31426],
        [0.26519, 0.31426],
      ],
      [
        [0.34957, 0.20309],
        [0.39637, 0.20309],
        [0.39651, 0.31426],
        [0.34977, 0.31426],
      ],
      [
        [0.43426, 0.20309],
        [0.48106, 0.20309],
        [0.48108, 0.31426],
        [0.43434, 0.31426],
      ],
      [
        [0.51894, 0.20309],
        [0.56574, 0.20309],
        [0.56566, 0.31426],
        [0.51892, 0.31426],
      ],
      [
        [0.60363, 0.20309],
        [0.65043, 0.20309],
        [0.65023, 0.31426],
        [0.60349, 0.31426],
      ],
      [
        [0.68832, 0.20309],
        [0.73512, 0.20309],
        [0.73481, 0.31426],
        [0.68807, 0.31426],
      ],
      [
        [0.77301, 0.20309],
        [0.81981, 0.20309],
        [0.81938, 0.31426],
        [0.77264, 0.31426],
      ],
      [
        [0.18126, 0.48046],
        [0.2279, 0.48046],
        [0.22826, 0.59088],
        [0.18168, 0.59088],
      ],
      [
        [0.26566, 0.48046],
        [0.31231, 0.48046],
        [0.31256, 0.59088],
        [0.26597, 0.59088],
      ],
      [
        [0.35007, 0.48046],
        [0.39671, 0.48046],
        [0.39685, 0.59088],
        [0.35027, 0.59088],
      ],
      [
        [0.43447, 0.48046],
        [0.48112, 0.48046],
        [0.48114, 0.59088],
        [0.43456, 0.59088],
      ],
      [
        [0.51888, 0.48046],
        [0.56553, 0.48046],
        [0.56544, 0.59088],
        [0.51886, 0.59088],
      ],
      [
        [0.60329, 0.48046],
        [0.64993, 0.48046],
        [0.64973, 0.59088],
        [0.60315, 0.59088],
      ],
      [
        [0.68769, 0.48046],
        [0.73434, 0.48046],
        [0.73403, 0.59088],
        [0.68744, 0.59088],
      ],
      [
        [0.7721, 0.48046],
        [0.81874, 0.48046],
        [0.81832, 0.59088],
        [0.77174, 0.59088],
      ],
    ] as Point[][],
  },
  right: {
    /** the disc maker on top of the file sorter */
    maker: [0.43184, 0.30008, 0.56816, 0.39564] as Rect,
    /** the sorter's 8 drawers as seen, rows top to bottom, left to right (the order of the drawers list) */
    drawers: [
      [0.32406, 0.4081, 0.49822, 0.52121],
      [0.50178, 0.4081, 0.67594, 0.52121],
      [0.32643, 0.52575, 0.49824, 0.63682],
      [0.50176, 0.52575, 0.67357, 0.63682],
      [0.32873, 0.64029, 0.49826, 0.7494],
      [0.50174, 0.64029, 0.67127, 0.7494],
      [0.33098, 0.75185, 0.49829, 0.85906],
      [0.50171, 0.75185, 0.66902, 0.85906],
    ] as Rect[],
    /** the brass label holder on each drawer */
    labels: [
      [0.38696, 0.43203, 0.43573, 0.45634],
      [0.56427, 0.43203, 0.61304, 0.45634],
      [0.38848, 0.55001, 0.43659, 0.57387],
      [0.56341, 0.55001, 0.61152, 0.57387],
      [0.38996, 0.66487, 0.43743, 0.68828],
      [0.56257, 0.66487, 0.61004, 0.68828],
      [0.3914, 0.77671, 0.43825, 0.79971],
      [0.56175, 0.77671, 0.6086, 0.79971],
    ] as Rect[],
  },
};

/** how much of the monitor's width the TV takes while the console is on: big enough to use like
 * a monitor, with the room still showing around it */
export const TV_ON_WIDTH = 0.84;

/** where the room's pictures sit on a monitor of this size (they cover it, like a wallpaper) */
export function roomFit(width: number, height: number) {
  const scale = Math.max(width / ROOM_IMAGE.width, height / ROOM_IMAGE.height);
  return {
    scale,
    x: (width - ROOM_IMAGE.width * scale) / 2,
    y: (height - ROOM_IMAGE.height * scale) / 2,
  };
}

/**
 * The view moved up to the TV while the console is on: `transform` for the room (with its origin
 * at the top left) and the TV screen's box on the monitor after it.
 */
export function tvOnView(width: number, height: number) {
  const fit = roomFit(width, height);
  const xs = ROOM_MAP.front.tv.map((p) => p[0]);
  const ys = ROOM_MAP.front.tv.map((p) => p[1]);
  const left = fit.x + Math.min(...xs) * ROOM_IMAGE.width * fit.scale;
  const right = fit.x + Math.max(...xs) * ROOM_IMAGE.width * fit.scale;
  const top = fit.y + Math.min(...ys) * ROOM_IMAGE.height * fit.scale;
  const bottom = fit.y + Math.max(...ys) * ROOM_IMAGE.height * fit.scale;
  const w = right - left;
  const h = bottom - top;
  // as wide as asked, unless that makes it too tall for the monitor
  const zoom = Math.min((width * TV_ON_WIDTH) / w, (height * 0.9) / h);
  // the TV a little above the middle, so the top of the stand shows below it
  const tx = width / 2 - (left + w / 2) * zoom;
  const ty = height * 0.48 - (top + h / 2) * zoom;
  return {
    transform: `translate(${tx}px, ${ty}px) scale(${zoom})`,
    screen: { left: left * zoom + tx, top: top * zoom + ty, width: w * zoom, height: h * zoom },
  };
}

/** Room looks. Each one is three Blender pictures in ./room/<id>-<wall>.jpg, all made from the same cameras, so ROOM_MAP fits every look. */
export const ROOM_THEMES = [
  { id: "room", name: "Living room" },
  { id: "jungle", name: "Jungle" },
] as const;
export type RoomThemeId = (typeof ROOM_THEMES)[number]["id"];
const THEME_KEY = "new-ui.room-theme";
export function loadRoomTheme(): RoomThemeId {
  try {
    const v = localStorage.getItem(THEME_KEY);
    if (ROOM_THEMES.some((t) => t.id === v)) return v as RoomThemeId;
  } catch {}
  return "room";
}
export function saveRoomTheme(id: RoomThemeId) {
  try {
    localStorage.setItem(THEME_KEY, id);
  } catch {}
}
