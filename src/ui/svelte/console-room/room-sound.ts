// Quiet background sound for each room look, made live with the Web Audio API (no sound files):
// a crackling fire, rain, waves, a space hum... Off until the user turns it on.

import type { RoomThemeId } from "./room-map.ts";

type Stop = () => void;

export class RoomSound {
  private ctx: AudioContext | null = null;
  private master: GainNode | null = null;
  private stops: Stop[] = [];
  private timers: number[] = [];

  /** starts (or switches to) the sound of a look */
  play(theme: RoomThemeId) {
    if (!this.ctx) {
      this.ctx = new AudioContext();
      this.master = this.ctx.createGain();
      this.master.gain.value = 0.5;
      this.master.connect(this.ctx.destination);
    }
    void this.ctx.resume();
    if (this.ctx.state === "suspended") {
      // sound can only start after a click or key press
      const wake = () => void this.ctx?.resume();
      window.addEventListener("pointerdown", wake, { once: true });
      window.addEventListener("keydown", wake, { once: true });
    }
    this.clear();
    const build = SCENES[theme];
    build(this);
  }

  stop() {
    this.clear();
    void this.ctx?.suspend();
  }

  private clear() {
    for (const stop of this.stops) stop();
    for (const t of this.timers) clearTimeout(t);
    this.stops = [];
    this.timers = [];
  }

  // ---- building blocks ----

  /** looping filtered noise; returns its gain to modulate */
  noise(
    type: BiquadFilterType,
    freq: number,
    volume: number,
    q = 0.7,
  ): GainNode {
    const ctx = this.ctx!;
    const buffer = ctx.createBuffer(1, ctx.sampleRate * 2, ctx.sampleRate);
    const data = buffer.getChannelData(0);
    let brown = 0;
    for (let i = 0; i < data.length; i++) {
      const white = Math.random() * 2 - 1;
      brown = (brown + 0.02 * white) / 1.02;
      data[i] = type === "highpass" ? white * 0.5 : brown * 3.5;
    }
    const src = ctx.createBufferSource();
    src.buffer = buffer;
    src.loop = true;
    const filter = ctx.createBiquadFilter();
    filter.type = type;
    filter.frequency.value = freq;
    filter.Q.value = q;
    const gain = ctx.createGain();
    gain.gain.value = volume;
    src.connect(filter).connect(gain).connect(this.master!);
    src.start();
    this.stops.push(() => {
      src.stop();
      gain.disconnect();
    });
    return gain;
  }

  /** a steady low tone */
  drone(freq: number, volume: number, type: OscillatorType = "sine") {
    const ctx = this.ctx!;
    const osc = ctx.createOscillator();
    osc.type = type;
    osc.frequency.value = freq;
    const gain = ctx.createGain();
    gain.gain.value = volume;
    osc.connect(gain).connect(this.master!);
    osc.start();
    this.stops.push(() => {
      osc.stop();
      gain.disconnect();
    });
  }

  /** slowly swells a gain up and down, like waves or wind */
  swell(gain: GainNode, low: number, high: number, seconds: number) {
    const ctx = this.ctx!;
    const lfo = ctx.createOscillator();
    lfo.frequency.value = 1 / seconds;
    const depth = ctx.createGain();
    depth.gain.value = (high - low) / 2;
    gain.gain.value = (high + low) / 2;
    lfo.connect(depth).connect(gain.gain);
    lfo.start();
    this.stops.push(() => lfo.stop());
  }

  /** a short sound now and then, at random */
  every(minMs: number, maxMs: number, fn: () => void) {
    const next = () => {
      const t = window.setTimeout(
        () => {
          fn();
          next();
        },
        minMs + Math.random() * (maxMs - minMs),
      );
      this.timers.push(t);
    };
    next();
  }

  /** a short tone with a quick fade, optionally sliding in pitch */
  blip(
    freq: number,
    toFreq: number,
    seconds: number,
    volume: number,
    type: OscillatorType = "sine",
  ) {
    const ctx = this.ctx!;
    const now = ctx.currentTime;
    const osc = ctx.createOscillator();
    osc.type = type;
    osc.frequency.setValueAtTime(freq, now);
    osc.frequency.exponentialRampToValueAtTime(
      Math.max(toFreq, 1),
      now + seconds,
    );
    const gain = ctx.createGain();
    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.exponentialRampToValueAtTime(volume, now + 0.01);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + seconds);
    osc.connect(gain).connect(this.master!);
    osc.start(now);
    osc.stop(now + seconds + 0.05);
  }

  /** a tiny burst of noise: a crackle or a click */
  crackle(volume: number) {
    const ctx = this.ctx!;
    const len = Math.floor(ctx.sampleRate * (0.005 + Math.random() * 0.02));
    const buffer = ctx.createBuffer(1, len, ctx.sampleRate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < len; i++)
      data[i] = (Math.random() * 2 - 1) * (1 - i / len);
    const src = ctx.createBufferSource();
    src.buffer = buffer;
    const gain = ctx.createGain();
    gain.gain.value = volume;
    const filter = ctx.createBiquadFilter();
    filter.type = "bandpass";
    filter.frequency.value = 1500 + Math.random() * 3000;
    src.connect(filter).connect(gain).connect(this.master!);
    src.start();
  }
}

const SCENES: Record<RoomThemeId, (s: RoomSound) => void> = {
  room: (s) => {
    s.noise("lowpass", 300, 0.05);
  },
  jungle: (s) => {
    s.noise("lowpass", 900, 0.06);
    s.every(1500, 5000, () => {
      const f = 2500 + Math.random() * 2000;
      for (let i = 0; i < 3; i++)
        setTimeout(() => s.blip(f, f * 1.3, 0.08, 0.03), i * 110);
    });
  },
  space: (s) => {
    s.drone(55, 0.05);
    s.drone(55.6, 0.05);
    s.drone(110, 0.015, "triangle");
    s.noise("lowpass", 200, 0.04);
  },
  cabin: (s) => {
    s.noise("lowpass", 350, 0.07);
    s.swell(s.noise("bandpass", 700, 0.03, 0.6), 0.005, 0.04, 9);
    s.every(60, 400, () => s.crackle(0.15 + Math.random() * 0.2));
  },
  cyber: (s) => {
    s.noise("highpass", 2500, 0.05);
    s.noise("lowpass", 250, 0.05);
    s.drone(60, 0.012, "sawtooth");
  },
  under: (s) => {
    s.noise("lowpass", 160, 0.12);
    s.every(400, 2500, () =>
      s.blip(300 + Math.random() * 300, 900 + Math.random() * 600, 0.12, 0.04),
    );
  },
  beach: (s) => {
    s.swell(s.noise("lowpass", 700, 0.1), 0.02, 0.16, 8);
    s.every(6000, 14000, () => s.blip(1800, 1400, 0.35, 0.02, "triangle"));
  },
  zen: (s) => {
    s.noise("lowpass", 250, 0.03);
    s.every(3000, 9000, () => {
      const notes = [523, 587, 659, 784, 880];
      const f = notes[Math.floor(Math.random() * notes.length)]!;
      s.blip(f, f, 2.5, 0.04);
      s.blip(f * 2.01, f * 2.01, 1.5, 0.015);
    });
  },
  arcade: (s) => {
    s.noise("lowpass", 220, 0.04);
    s.every(2500, 7000, () => {
      const base = [262, 330, 392, 523][Math.floor(Math.random() * 4)]!;
      [1, 1.25, 1.5, 2].forEach((m, i) =>
        setTimeout(
          () => s.blip(base * m, base * m, 0.09, 0.025, "square"),
          i * 90,
        ),
      );
    });
  },
};

const SOUND_KEY = "new-ui.room-sound";
const MOTION_KEY = "new-ui.room-motion";

export function loadFlag(key: "sound" | "motion"): boolean {
  try {
    const v = localStorage.getItem(key === "sound" ? SOUND_KEY : MOTION_KEY);
    return v === null ? key === "motion" : v === "1";
  } catch {
    return key === "motion";
  }
}

export function saveFlag(key: "sound" | "motion", on: boolean) {
  try {
    localStorage.setItem(
      key === "sound" ? SOUND_KEY : MOTION_KEY,
      on ? "1" : "0",
    );
  } catch {}
}
