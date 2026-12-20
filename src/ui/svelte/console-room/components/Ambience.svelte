<!--
  Moving touches over a rendered wall picture: falling snow in a window, a flickering fire,
  rain, rising bubbles, twinkling stars, fireflies or dust in the light. Drawn on one canvas that
  covers the picture; it only runs while its wall is the one being looked at.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import type { AmbienceEffect } from "../room-map.ts";

  interface Props {
    effects: AmbienceEffect[];
    /** the picture's size on screen, in pixels */
    width: number;
    height: number;
    running: boolean;
  }

  let { effects, width, height, running }: Props = $props();

  let canvas: HTMLCanvasElement | undefined = $state();

  interface Particle {
    x: number;
    y: number;
    vx: number;
    vy: number;
    size: number;
    phase: number;
    life: number;
  }

  interface Layer {
    effect: AmbienceEffect;
    particles: Particle[];
  }

  /** particles per million screen pixels of the effect's area */
  const DENSITY: Record<AmbienceEffect["kind"], number> = {
    snow: 260,
    stars: 160,
    bubbles: 70,
    rain: 220,
    fire: 0,
    fireflies: 22,
    dust: 40,
    petals: 45,
  };

  function rnd(a: number, b: number) {
    return a + Math.random() * (b - a);
  }

  function area(e: AmbienceEffect) {
    const [l, t, r, b] = e.rect;
    return { x: l * width, y: t * height, w: (r - l) * width, h: (b - t) * height };
  }

  function spawn(e: AmbienceEffect, fresh: boolean): Particle {
    const a = area(e);
    const x = rnd(a.x, a.x + a.w);
    const y = fresh ? rnd(a.y, a.y + a.h) : a.y - 10;
    const s = Math.max(width / 1920, 0.5);
    switch (e.kind) {
      case "snow":
        return { x, y, vx: rnd(-8, 8) * s, vy: rnd(18, 45) * s, size: rnd(0.8, 2.4) * s, phase: rnd(0, 6.3), life: 0 };
      case "petals":
        return { x, y, vx: rnd(-15, 15) * s, vy: rnd(20, 40) * s, size: rnd(4, 7) * s, phase: rnd(0, 6.3), life: 0 };
      case "rain":
        return { x, y, vx: -40 * s, vy: rnd(700, 1000) * s, size: rnd(10, 22) * s, phase: 0, life: 0 };
      case "bubbles":
        return {
          x,
          y: fresh ? rnd(a.y, a.y + a.h) : a.y + a.h + 10,
          vx: 0,
          vy: -rnd(25, 70) * s,
          size: rnd(1.5, 5) * s,
          phase: rnd(0, 6.3),
          life: 0,
        };
      case "stars":
        return { x, y: rnd(a.y, a.y + a.h), vx: 0, vy: 0, size: rnd(0.6, 1.6) * s, phase: rnd(0, 6.3), life: rnd(0.5, 2.5) };
      case "fireflies":
        return {
          x,
          y: rnd(a.y + a.h * 0.25, a.y + a.h),
          vx: rnd(-12, 12) * s,
          vy: rnd(-8, 8) * s,
          size: rnd(1.5, 3) * s,
          phase: rnd(0, 6.3),
          life: rnd(0.3, 1),
        };
      default:
        return {
          x,
          y: rnd(a.y, a.y + a.h),
          vx: rnd(-4, 4) * s,
          vy: rnd(-3, 3) * s,
          size: rnd(0.6, 1.6) * s,
          phase: rnd(0, 6.3),
          life: rnd(0.2, 0.6),
        };
    }
  }

  let layers: Layer[] = [];

  function build() {
    layers = effects.map((effect) => {
      const a = area(effect);
      const count = Math.min(600, Math.round(((a.w * a.h) / 1e6) * DENSITY[effect.kind]));
      return { effect, particles: Array.from({ length: count }, () => spawn(effect, true)) };
    });
  }

  $effect(() => {
    // rebuilt when the look, the wall or the screen size changes
    void effects;
    void width;
    void height;
    build();
  });

  function clipTo(ctx: CanvasRenderingContext2D, e: AmbienceEffect) {
    const a = area(e);
    ctx.beginPath();
    if (e.round) {
      ctx.ellipse(a.x + a.w / 2, a.y + a.h / 2, a.w / 2, a.h / 2, 0, 0, Math.PI * 2);
    } else {
      ctx.rect(a.x, a.y, a.w, a.h);
    }
    ctx.clip();
  }

  function drawFire(ctx: CanvasRenderingContext2D, e: AmbienceEffect, t: number) {
    const a = area(e);
    const baseY = a.y + a.h * 0.82;
    ctx.globalCompositeOperation = "lighter";
    // the glow on the stones around it
    const flick = 0.75 + 0.15 * Math.sin(t * 7.3) + 0.1 * Math.sin(t * 13.1);
    const glow = ctx.createRadialGradient(a.x + a.w / 2, baseY, 0, a.x + a.w / 2, baseY, a.w * 1.3);
    glow.addColorStop(0, `rgba(255,140,40,${0.35 * flick})`);
    glow.addColorStop(1, "rgba(255,90,20,0)");
    ctx.fillStyle = glow;
    ctx.fillRect(a.x - a.w, a.y - a.h * 0.5, a.w * 3, a.h * 1.8);
    // tongues of flame, soft-edged
    ctx.filter = `blur(${Math.max(2, a.w * 0.018)}px)`;
    for (let i = 0; i < 11; i++) {
      const fx = a.x + a.w * (0.42 + (i / 10) * 0.42) + Math.sin(t * 3 + i * 1.7) * a.w * 0.025;
      const h = a.h * (0.5 + 0.25 * Math.abs(Math.sin(t * (2.2 + (i % 3) * 0.7) + i * 2.1)));
      const w = a.w * (0.06 + 0.02 * Math.sin(t * 4 + i));
      const grad = ctx.createRadialGradient(fx, baseY - h * 0.25, 0, fx, baseY - h * 0.25, h * 0.75);
      grad.addColorStop(0, "rgba(255,235,180,0.6)");
      grad.addColorStop(0.3, "rgba(255,160,55,0.45)");
      grad.addColorStop(0.7, "rgba(230,80,20,0.25)");
      grad.addColorStop(1, "rgba(200,40,10,0)");
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.ellipse(fx, baseY - h * 0.4, w, h * 0.6, Math.sin(t * 2 + i) * 0.08, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.filter = "none";
    ctx.globalCompositeOperation = "source-over";
  }

  function step(dt: number, t: number) {
    const ctx = canvas?.getContext("2d");
    if (!ctx) return;
    ctx.clearRect(0, 0, width, height);
    for (const layer of layers) {
      const e = layer.effect;
      const a = area(e);
      ctx.save();
      clipTo(ctx, e);
      if (e.kind === "fire") {
        drawFire(ctx, e, t);
        ctx.restore();
        continue;
      }
      for (let i = 0; i < layer.particles.length; i++) {
        const p = layer.particles[i]!;
        p.x += p.vx * dt;
        p.y += p.vy * dt;
        switch (e.kind) {
          case "snow": {
            p.x += Math.sin(t * 1.3 + p.phase) * 6 * dt;
            if (p.y > a.y + a.h + 5) layer.particles[i] = spawn(e, false);
            ctx.fillStyle = "rgba(235,242,255,0.85)";
            ctx.beginPath();
            ctx.arc(p.x, p.y, p.size, 0, Math.PI * 2);
            ctx.fill();
            break;
          }
          case "petals": {
            p.x += Math.sin(t * 1.1 + p.phase) * 18 * dt;
            if (p.y > a.y + a.h + 8) layer.particles[i] = spawn(e, false);
            ctx.save();
            ctx.translate(p.x, p.y);
            ctx.rotate(t * 1.5 + p.phase);
            ctx.fillStyle = "rgba(255,175,200,0.85)";
            ctx.beginPath();
            ctx.ellipse(0, 0, p.size, p.size * 0.55, 0, 0, Math.PI * 2);
            ctx.fill();
            ctx.restore();
            break;
          }
          case "rain": {
            if (p.y > a.y + a.h + 20) layer.particles[i] = spawn(e, false);
            ctx.strokeStyle = "rgba(190,205,255,0.22)";
            ctx.lineWidth = 1;
            ctx.beginPath();
            ctx.moveTo(p.x, p.y);
            ctx.lineTo(p.x + p.vx * 0.02, p.y - p.size);
            ctx.stroke();
            break;
          }
          case "bubbles": {
            p.x += Math.sin(t * 2 + p.phase) * 10 * dt;
            if (p.y < a.y - 10) layer.particles[i] = spawn(e, false);
            ctx.strokeStyle = "rgba(200,245,255,0.55)";
            ctx.lineWidth = 1;
            ctx.beginPath();
            ctx.arc(p.x, p.y, p.size, 0, Math.PI * 2);
            ctx.stroke();
            ctx.fillStyle = "rgba(220,250,255,0.5)";
            ctx.beginPath();
            ctx.arc(p.x - p.size * 0.35, p.y - p.size * 0.35, p.size * 0.25, 0, Math.PI * 2);
            ctx.fill();
            break;
          }
          case "stars": {
            const alpha = 0.25 + 0.75 * Math.max(0, Math.sin(t * p.life + p.phase));
            ctx.fillStyle = `rgba(255,255,255,${alpha * 0.9})`;
            ctx.beginPath();
            ctx.arc(p.x, p.y, p.size, 0, Math.PI * 2);
            ctx.fill();
            break;
          }
          case "fireflies": {
            p.vx += rnd(-20, 20) * dt;
            p.vy += rnd(-20, 20) * dt;
            p.vx *= 0.98;
            p.vy *= 0.98;
            if (p.x < a.x || p.x > a.x + a.w || p.y < a.y || p.y > a.y + a.h) layer.particles[i] = spawn(e, true);
            const glow = Math.max(0, Math.sin(t * 1.6 * p.life + p.phase));
            const g = ctx.createRadialGradient(p.x, p.y, 0, p.x, p.y, p.size * 6);
            g.addColorStop(0, `rgba(230,255,140,${0.9 * glow})`);
            g.addColorStop(1, "rgba(180,255,90,0)");
            ctx.fillStyle = g;
            ctx.fillRect(p.x - p.size * 6, p.y - p.size * 6, p.size * 12, p.size * 12);
            break;
          }
          case "dust": {
            if (p.x < a.x || p.x > a.x + a.w || p.y < a.y || p.y > a.y + a.h) layer.particles[i] = spawn(e, true);
            const alpha = p.life * (0.5 + 0.5 * Math.sin(t * 0.8 + p.phase));
            ctx.fillStyle = `rgba(255,240,220,${alpha * 0.5})`;
            ctx.beginPath();
            ctx.arc(p.x, p.y, p.size, 0, Math.PI * 2);
            ctx.fill();
            break;
          }
        }
      }
      ctx.restore();
    }
  }

  onMount(() => {
    let frame = 0;
    let last = performance.now();
    const tick = (now: number) => {
      frame = requestAnimationFrame(tick);
      const dt = Math.min(0.05, (now - last) / 1000);
      // about 30 frames a second is plenty for these, and keeps the desktop light
      if (dt < 1 / 32) return;
      last = now;
      if (running && !document.hidden) step(dt, now / 1000);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  });

  $effect(() => {
    if (!running) canvas?.getContext("2d")?.clearRect(0, 0, width, height);
  });
</script>

<canvas class="ambience" bind:this={canvas} width={Math.round(width)} height={Math.round(height)}></canvas>

<style>
  .ambience {
    display: block;
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }
</style>
