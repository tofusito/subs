import { inkFor } from "./lib";

/** Side of the final icon. The largest on screen is 60 px, 180 at triple density. */
const SIDE = 192, WORK = 512, MAX_CHARS = 32000, DARK = "#16233B";
type Rgb = [number, number, number];
export type Picture = {
  art: HTMLCanvasElement; box: { x: number; y: number; w: number; h: number };
  /** Space it takes when fitted: a logo gets breathing room, a photo reaches the edge. */
  size: number; fill: boolean; ground: string; grounds: string[];
};

const hex = (c: Rgb) => "#" + c.map(v => Math.round(v).toString(16).padStart(2, "0")).join("").toUpperCase();
const apart = (a: ArrayLike<number>, b: ArrayLike<number>) => Math.max(Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1]), Math.abs(a[2] - b[2]));

function read(file: File) {
  return new Promise<HTMLImageElement>((ok, no) => {
    const bad = () => no(new Error("Este navegador no puede abrir esa imagen. Prueba con un PNG o un JPG"));
    const r = new FileReader(), img = new Image();
    r.onerror = bad;
    r.onload = () => { img.onload = () => ok(img); img.onerror = bad; img.src = String(r.result); };
    r.readAsDataURL(file);
  });
}

/** Reads the image, trims its margins and decides how it looks best in a square. */
export async function open(file: File): Promise<Picture> {
  if (!file.type.startsWith("image/")) throw new Error("Eso no es una imagen");
  if (file.size > 20e6) throw new Error("La imagen pasa de 20 MB");
  const img = await read(file), nw = img.naturalWidth || WORK, nh = img.naturalHeight || WORK;
  const k = file.type === "image/svg+xml" ? WORK / Math.max(nw, nh) : Math.min(1, WORK / Math.max(nw, nh));
  const art = document.createElement("canvas"), w = (art.width = Math.max(1, Math.round(nw * k))), h = (art.height = Math.max(1, Math.round(nh * k)));
  const g = art.getContext("2d", { willReadFrequently: true })!;
  g.imageSmoothingQuality = "high";
  g.drawImage(img, 0, 0, w, h);
  const d = g.getImageData(0, 0, w, h).data, at = (x: number, y: number) => d.subarray((y * w + x) * 4, (y * w + x) * 4 + 4);

  const corners = [at(0, 0), at(w - 1, 0), at(0, h - 1), at(w - 1, h - 1)];
  const clear = corners.filter(c => c[3] < 128).length > 1;
  const plain = !clear && corners.every(c => apart(c, corners[0]) < 24);
  const ink = (p: Uint8ClampedArray) => (clear ? p[3] > 24 : apart(p, corners[0]) > 24);
  let x0 = w, y0 = h, x1 = -1, y1 = -1, n = 0;
  const total: Rgb = [0, 0, 0];
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const p = at(x, y);
    if ((clear || plain) && !ink(p)) continue;
    x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); n++;
    for (const i of [0, 1, 2]) total[i] += p[i];
  }
  if (!n) { if (clear) throw new Error("La imagen está vacía"); x0 = y0 = 0; x1 = w - 1; y1 = h - 1; }
  const box = { x: x0, y: y0, w: x1 - x0 + 1, h: y1 - y0 + 1 }, own = n ? hex(total.map(v => v / n) as Rgb) : hex([...corners[0]].slice(0, 3) as Rgb);
  const base = { art, box, grounds: [] as string[] };
  if (plain && n) return { ...base, size: 0.72, fill: false, ground: hex([...corners[0]].slice(0, 3) as Rgb) };
  if (!clear) return { ...base, size: 1, fill: true, ground: own };
  // An app icon already has its background and only lacks the corners: fill them with its edge color.
  const ratio = box.w / box.h;
  if (n / (box.w * box.h) > 0.85 && ratio > 0.95 && ratio < 1.05) {
    const e = at(x0 + (box.w >> 1), y0 + Math.min(4, box.h >> 1));
    return { ...base, size: 1, fill: true, ground: hex([e[0], e[1], e[2]]) };
  }
  // A bare logo goes on white, or on dark if it is very light. The third background is a soft version of its color.
  const pale = lum(own) > 0.6, soft = hex((total.map(v => 255 - (255 - v / n) * 0.2)) as Rgb);
  return { ...base, size: 0.72, fill: false, ground: pale ? DARK : "#FFFFFF", grounds: [...new Set(["#FFFFFF", pale ? own : soft, DARK, "#24406E"])] };
}
const lum = (c: string) => (inkFor(c) === "#FFFFFF" ? 0 : [1, 3, 5].reduce((t, i, n) => t + (parseInt(c.slice(i, i + 2), 16) / 255) * [0.2126, 0.7152, 0.0722][n], 0));

/** The icon ready to save: square, with its background and only a few KB. */
export function render({ art, box, size, fill, ground }: Picture): string {
  const c = document.createElement("canvas"), g = c.getContext("2d")!;
  c.width = c.height = SIDE;
  g.fillStyle = ground;
  g.fillRect(0, 0, SIDE, SIDE);
  const k = fill ? SIDE / Math.min(box.w, box.h) : (SIDE * size) / Math.max(box.w, box.h), w = box.w * k, h = box.h * k;
  g.imageSmoothingQuality = "high";
  g.drawImage(art, box.x, box.y, box.w, box.h, (SIDE - w) / 2, (SIDE - h) / 2, w, h);
  // Safari cannot save WebP and returns something else: use JPEG there.
  const kind = c.toDataURL("image/webp").startsWith("data:image/webp") ? "image/webp" : "image/jpeg";
  let out = "";
  for (const q of [0.9, 0.75, 0.6, 0.4, 0.2]) if ((out = c.toDataURL(kind, q)).length <= MAX_CHARS) break;
  return out;
}
