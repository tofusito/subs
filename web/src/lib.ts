import type { Sub } from "./api";
export const MES = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
const DIA = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];
// National holidays with a fixed date (Spain).
const FEST = ["01-01", "01-06", "05-01", "08-15", "10-12", "11-01", "12-06", "12-08", "12-25"];
export const eur = (cents: number, d = 2) =>
  (cents / 100).toLocaleString("es-ES", { minimumFractionDigits: d, maximumFractionDigits: d, useGrouping: "always" } as Intl.NumberFormatOptions) + " €";
/** The full charge and, when it is split, your share in brackets: "20,00 € (10,00 €)". */
export const both = (full: number, mine: number, d = 2) => eur(full, d) + (full === mine ? "" : ` (${eur(mine, d)})`);
export const cap = (s: string) => s[0].toUpperCase() + s.slice(1);
export const sum = <T,>(a: T[], f: (x: T) => number) => a.reduce((t, x) => t + f(x), 0);

/** Months are numbered in sequence (year × 12 + month) so they can be added and compared without dates. */
export const ym = (iso: string) => +iso.slice(0, 4) * 12 + +iso.slice(5, 7) - 1;
export const iso = (m: number, d: number) => `${Math.floor(m / 12)}-${String((m % 12) + 1).padStart(2, "0")}-${String(d).padStart(2, "0")}`;
export const dayNum = (s: string) => +s.slice(8);
const utc = (s: string) => new Date(s + "T00:00:00Z");
export const weekday = (s: string) => DIA[utc(s).getUTCDay()];
export const lastDay = (m: number) => new Date(Date.UTC(Math.floor(m / 12), (m % 12) + 1, 0)).getUTCDate();
export const firstColumn = (m: number) => (utc(iso(m, 1)).getUTCDay() + 6) % 7;
export const isRed = (s: string) => utc(s).getUTCDay() === 0 || FEST.includes(s.slice(5));
export const longDate = (s: string, today: string) => `${dayNum(s)} de ${MES[ym(s) % 12]}${s.slice(0, 4) === today.slice(0, 4) ? "" : " de " + s.slice(0, 4)}`;
export const days = (from: string, to: string) => Math.round((+utc(to) - +utc(from)) / 864e5);
/** Adds days without leaving the calendar's limits. */
export const addDays = (d: string, n: number, min: string, max: string) => {
  const to = new Date(+utc(d) + n * 864e5).toISOString().slice(0, 10);
  return to < min ? min : to > max ? max : to;
};
/** An upcoming date the way you would say it: "tomorrow", "Wednesday 23", "10 January". */
export const soon = (d: string, today: string) => {
  const n = days(today, d);
  return n === 0 ? "hoy" : n === 1 ? "mañana" : n > 1 && n < 7 ? `el ${weekday(d)} ${dayNum(d)}` : `el ${n > 0 && n < 330 ? `${dayNum(d)} de ${MES[ym(d) % 12]}` : longDate(d, today)}`;
};
export const cadence = (n: number) => (n === 1 ? "cada mes" : n === 12 ? "cada año" : n % 12 === 0 ? `cada ${n / 12} años` : `cada ${n} meses`);

/** "12,99", "1.234,5" or "12.99" to cents. Null when it is not an amount. */
export function cents(text: string): number | null {
  let t = text.replace(/[\s€]/g, "");
  if (t.includes(",")) t = t.replace(/\./g, "").replace(",", ".");
  return /^\d{1,6}(\.\d{1,2})?$/.test(t) ? Math.round(+t * 100) : null;
}
export const asText = (c: number) => (c / 100).toFixed(2).replace(".", ",");
/** Light or dark ink, whichever has more contrast. */
export function inkFor(hex: string) {
  const [r, g, b] = [1, 3, 5].map(i => { const v = parseInt(hex.slice(i, i + 2), 16) / 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.3 ? "#16233B" : "#FFFFFF";
}
export const missing = (s: Sub) => s.eur_cents === 0;

export type Box<T> = T & { x: number; y: number; w: number; h: number };
/** Splits an area into rectangles as square as possible, each proportional to its value. */
export function squarify<T extends { v: number }>(items: T[], x: number, y: number, w: number, h: number): Box<T>[] {
  const out: Box<T>[] = [], total = sum(items, i => i.v);
  if (total <= 0 || w <= 0 || h <= 0) return out;
  const k = (w * h) / total;
  let rest = items.filter(i => i.v > 0).map(item => ({ item, a: item.v * k })).sort((p, q) => q.a - p.a);
  while (rest.length) {
    const side = Math.min(w, h);
    const worst = (n: number) => { const r = rest.slice(0, n), t = sum(r, i => i.a); return Math.max(...r.map(i => Math.max((side * side * i.a) / (t * t), (t * t) / (side * side * i.a)))); };
    let n = 1;
    while (n < rest.length && worst(n + 1) <= worst(n)) n++;
    const row = rest.slice(0, n), depth = sum(row, i => i.a) / side;
    let o = 0;
    for (const i of row) {
      const len = i.a / depth;
      out.push(w >= h ? { ...i.item, x, y: y + o, w: depth, h: len } : { ...i.item, x: x + o, y, w: len, h: depth });
      o += len;
    }
    if (w >= h) { x += depth; w -= depth; } else { y += depth; h -= depth; }
    rest = rest.slice(n);
  }
  return out;
}
