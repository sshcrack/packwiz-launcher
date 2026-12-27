import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Look = {
  layout: string;
  style?: string;
  pictures: string[];
  video: string[];
  lettering: string;
  font: string;
  accent: string;
  button: string;
  text: string;
  ground: string;
  note: string;
};

/** The size main.rs gives the window. While it is hidden it cannot be asked. */
const [WIDTH, HEIGHT] = [960, 560];
const FADE = 1800;
const STAY = 9000;
/** Nothing of a pack's art may hold up the installer for longer than this. */
const PATIENCE = 4000;

const load = (name: string) => invoke<ArrayBuffer>("art", { name });
const blob = async (name: string, type = "") => URL.createObjectURL(new Blob([await load(name)], { type }));

function soon<T>(promise: Promise<T>): Promise<T> {
  return Promise.race([promise, new Promise<T>((_, no) => setTimeout(() => no(new Error("too slow")), PATIENCE))]);
}

async function image(name: string) {
  const image = new Image();
  image.src = await blob(name);
  await image.decode();
  return image;
}

/** Decoded once and cut to what the window can show, so that moving it costs nothing but moving it. */
async function picture(name: string) {
  const from = await image(name);
  const scale = Math.min(1, devicePixelRatio * 1.1 * Math.max(WIDTH / from.naturalWidth, HEIGHT / from.naturalHeight));
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(from.naturalWidth * scale));
  canvas.height = Math.max(1, Math.round(from.naturalHeight * scale));
  const context = canvas.getContext("2d")!;
  context.imageSmoothingQuality = "high";
  context.drawImage(from, 0, 0, canvas.width, canvas.height);
  URL.revokeObjectURL(from.src);
  return canvas;
}

async function film(names: string[]) {
  for (const name of names) {
    const video = document.createElement("video");
    const type = /\.webm\b/i.test(name) ? "video/webm" : "video/mp4";
    if (!video.canPlayType(type)) continue;
    video.muted = video.loop = video.playsInline = true;
    try {
      video.src = await blob(name, type);
      await soon(video.play());
      // Some systems play a video they cannot decode: without a picture.
      if (video.videoWidth > 0) return video;
    } catch {}
    video.removeAttribute("src");
  }
}

/** Shows the pack's art on `stage`. What cannot be loaded or played is left out. */
export class Show {
  private scenes = 0;
  private minimised = false;
  private video?: HTMLVideoElement;
  private still = matchMedia("(prefers-reduced-motion: reduce)");
  private pictures: string[];

  constructor(
    private stage: HTMLElement,
    private look: Look,
  ) {
    this.pictures = [...look.pictures];
    document.addEventListener("visibilitychange", this.rest);
    // Windows does not count a minimised window as hidden.
    void listen<boolean>("minimised", ({ payload }) => {
      this.minimised = payload;
      this.rest();
    });
    this.still.addEventListener("change", this.rest);
  }

  /** Puts up the first picture. */
  async start() {
    const first = await this.next();
    if (first) this.put(first);
  }

  /** Lets it move, once the window is open. */
  async go() {
    // Motion that nobody wants is not even loaded.
    if (this.still.matches) return new Promise<void>((go) => this.still.addEventListener("change", () => go(this.go()), { once: true }));
    this.video = await film(this.look.video);
    if (this.video) this.put(this.video);
    else await this.turn();
  }

  /** While something is being installed the pictures take turns. */
  leaveVideo() {
    if (!this.video) return;
    this.video = undefined;
    void this.turn();
  }

  private async turn() {
    const next = await this.next();
    if (!next || this.video) return;
    if (this.stage.childElementCount) await this.wait();
    if (this.video) return;
    this.put(next);
    if (this.pictures.length > 1) void this.turn();
  }

  /** The time a picture stays; it stands still together with the picture. */
  private async wait() {
    if (this.stage.lastElementChild instanceof HTMLVideoElement) return;
    const timer = this.stage.animate([], { duration: STAY });
    this.rest();
    await timer.finished;
  }

  private async next() {
    while (this.pictures.length) {
      const name = this.pictures.shift()!;
      try {
        const next = await soon(picture(name));
        this.pictures.push(name);
        return next;
      } catch (e) {
        console.warn(name, e);
      }
    }
  }

  private put(scene: HTMLElement) {
    const old = [...this.stage.children];
    this.stage.append(scene);
    if (old.length) scene.animate([{ opacity: 0 }, { opacity: 1 }], FADE).finished.then(() => old.forEach((scene) => scene.remove()));
    if (scene instanceof HTMLCanvasElement) {
      const [near, far] = ["scale(1.09) translateX(1.5%)", "scale(1.01)"];
      const way = this.scenes++ % 2 ? [near, far] : [far, near];
      scene.animate({ transform: way }, { duration: STAY + 3 * FADE, fill: "both", easing: "linear", iterations: Infinity, direction: "alternate" });
    }
    this.rest();
  }

  /** Nothing moves in a hidden window or for somebody who asked for less motion. */
  private rest = () => {
    const rest = document.hidden || this.minimised || this.still.matches;
    for (const animation of document.getAnimations()) {
      if (animation instanceof CSSTransition) continue;
      if (rest) animation.pause();
      else if (animation.playState === "paused") animation.play();
    }
    if (this.video) void (rest ? this.video.pause() : this.video.play().catch(() => {}));
  };
}

/** The pack's name as a picture. A small one counts as pixel art and grows by whole steps of the screen's own dots. */
export async function lettering(name: string, room: number) {
  const from = await soon(image(name));
  if (from.naturalWidth > 256) return { src: from.src, width: Math.min(from.naturalWidth, room), pixels: false };
  const steps = Math.max(1, Math.floor((room * devicePixelRatio) / from.naturalWidth));
  return { src: from.src, width: (from.naturalWidth * steps) / devicePixelRatio, pixels: true };
}

export async function font(name: string) {
  document.fonts.add(await new FontFace("pack", await soon(load(name)), { weight: "100 900" }).load());
}

type Rgb = [number, number, number];

function rgb(color: string): Rgb | undefined {
  if (!color || !CSS.supports("color", color)) return;
  const context = document.createElement("canvas").getContext("2d")!;
  context.fillStyle = color;
  context.fillRect(0, 0, 1, 1);
  return [...context.getImageData(0, 0, 1, 1).data.slice(0, 3)] as Rgb;
}

function contrast(a: Rgb, b: Rgb) {
  const light = (color: Rgb) => {
    const [r, g, b] = color.map((c) => (c /= 255) && (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)) as Rgb;
    return 0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05;
  };
  return Math.max(light(a), light(b)) / Math.min(light(a), light(b));
}

/** How much of the ground lies between text and art */
const SHADE = 0.8;
const WHITE: Rgb = [255, 255, 255];
const BLACK: Rgb = [0, 0, 0];

/** The pack's colours as CSS variables. A text colour that could not be read on every picture gives way to black or white. */
export function colours(look: Look): Record<string, string> {
  const ground = rgb(look.ground) ?? [16, 17, 20];
  const mix = (a: Rgb, b: Rgb, part: number) => a.map((c, i) => Math.round(c * part + b[i] * (1 - part))) as Rgb;
  const under = (art: Rgb) => mix(ground, art, SHADE);
  const worst = (text: Rgb) => Math.min(contrast(text, under(WHITE)), contrast(text, under(BLACK)));
  const better = (a: Rgb, b: Rgb, measure: (color: Rgb) => number) => (measure(a) >= measure(b) ? a : b);
  const readable = (text: Rgb | undefined, measure: (color: Rgb) => number) => (text && measure(text) >= 4.5 ? text : better(WHITE, BLACK, measure));
  const text = readable(rgb(look.text), worst);
  const accent = rgb(look.accent) ?? text;
  const button = rgb(look.button) ?? accent;
  const on = readable(better(ground, text, (color) => contrast(color, button)), (color) => contrast(color, button));
  const css = (color: Rgb) => `rgb(${color.join(" ")})`;
  return {
    "--ground": css(ground),
    "--half": `rgb(${ground.join(" ")} / ${SHADE})`,
    "--panel": `rgb(${ground.join(" ")} / 0.88)`,
    "--none": `rgb(${ground.join(" ")} / 0)`,
    "--text": css(text),
    "--quiet": css(mix(text, ground, 0.88)),
    "--button": css(mix(text, ground, 0.16)),
    "--track": css(mix(text, ground, 0.24)),
    "--accent": css(accent),
    "--main": css(button),
    "--main-edge": css(mix(button, BLACK, 0.62)),
    "--on-main": css(on),
    "--error": css(better([255, 170, 158], [150, 20, 10], worst)),
  };
}
