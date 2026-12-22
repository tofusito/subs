import { useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import type { Overview, Sub } from "./api";
import { Glyph, Price, Total, useSaved } from "./bits";
import { type Box, both, cadence, dayNum, eur, MES, missing, squarify, sum, ym } from "./lib";

type Share = { id: string; name: string; color: string; ink: string; v: number };
const sectorShares = (data: Overview, on: Sub[]): Share[] =>
  data.sectors.map(k => ({ ...k, v: sum(on.filter(s => s.sector_id === k.id), s => s.year_cents) })).filter(k => k.v).sort((a, b) => b.v - a.v);

/* Cómo se escribe una pieza según el hueco que le toca. "corta" es la que no puede enseñar el nombre entero, o las dos cifras si va a medias. */
const face = (s: Sub, w: number, h: number) => {
  const wide = (t: string) => t.length * 7.4, price = s.share_bp < 10000 ? wide(both(...yearly(s))) : 0;
  const text = Math.max(wide(s.name), price), word = Math.max(...s.name.split(" ").map(wide), price);
  return w >= 150 && h >= 140 ? "t" : h >= 80 && w >= text + 20 ? "t sm" : h >= 40 && w >= text + 62 ? "t row" : h >= 60 && w >= word + 62 ? "t row wrap" : h >= 24 && w >= wide(s.name) + Math.max(120, price + 62) ? "t row line" : "corta";
};
/** Un año entero de cargo y tu parte. */
const yearly = (s: Sub): [number, number] => [s.share_bp < 10000 ? (s.eur_cents * 12) / s.every_months : s.year_cents, s.year_cents];
type Item = { s: Sub; k: Share; v: number };
const cut = (tiles: Box<Item>[]) => tiles.filter(t => face(t.s, t.w - 4, t.h - 4) === "corta").length;
/* De tres repartos del sector, gana el que deja más nombres enteros; a igualdad, el más cuadrado. */
const arrange = (subs: Item[], x: number, y: number, w: number, h: number) => {
  const all = sum(subs, i => i.v), sorted = [...subs].sort((a, b) => b.v - a.v);
  const strip = (down: boolean) => { let at = 0; return sorted.map(i => { const p = i.v / all, from = at; at += p; return down ? { ...i, x, y: y + from * h, w, h: p * h } : { ...i, x: x + from * w, y, w: p * w, h }; }); };
  return [squarify(subs, x, y, w, h), strip(true), strip(false)].reduce((best, t) => (cut(t) < cut(best) ? t : best));
};

export function Mosaico({ data, on, onOpen }: { data: Overview; on: Sub[]; onOpen: (s: Sub) => void }) {
  const [period, setPeriod] = useSaved("subs.periodo", ["mes", "año"]), monthly = period === "mes";
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  useLayoutEffect(() => {
    const el = box.current!, read = () => setSize({ w: el.clientWidth, h: el.clientHeight });
    read(); const o = new ResizeObserver(read); o.observe(el); return () => o.disconnect();
  }, []);
  const shares = sectorShares(data, on), total = sum(on, s => s.year_cents), div = monthly ? 12 : 1, low = shares[shares.length - 1];
  const now = ym(data.today), ids = new Set(on.map(s => s.id));
  const charged = data.events.filter(e => ym(e.day) === now && ids.has(e.subscription_id));
  // El área sigue al gasto, con un mínimo para que la más barata también se pueda leer y pulsar. El importe escrito es siempre el real.
  const paid = on.filter(s => s.year_cents), px = size.w < 600 ? 10500 : 12000;
  const base = (total * px) / (size.w * size.h || 1), cap = total / (paid.length * 2 || 1);
  const plan = (grow: number) => {
    const floor = Math.min(base * grow, cap);
    const groups = shares.map(k => { const subs = paid.filter(s => s.sector_id === k.id).map(s => ({ s, k, v: Math.max(s.year_cents, floor) })); return { subs, v: sum(subs, i => i.v) }; });
    return squarify(groups, 0, 0, size.w, size.h).flatMap(g => arrange(g.subs, g.x, g.y, g.w, g.h));
  };
  // Si algún nombre no cabe, prueba con mínimos algo distintos antes de cortarlo.
  const tiles = [1, 1.15, 1.3, 1.5, 0.85, 0.7].map(plan).reduce((best, t) => (cut(t) < cut(best) ? t : best));
  tiles.sort((a, b) => a.s.id - b.s.id);
  const lost = on.filter(s => missing(s) && !s.free);
  return (
    <>
      <div className="top">
        <h1>{eur(total / div)} al {period}</h1>
        <div className="seg" role="group" aria-label="Periodo"><button aria-pressed={monthly} onClick={() => setPeriod("mes")}>Mes</button><button aria-pressed={!monthly} onClick={() => setPeriod("año")}>Año</button></div>
        <p>{!shares.length ? "Aún no hay importes que sumar" : monthly ? <>Las que no son mensuales van repartidas. En {MES[now % 12]} se cobran <span className="n"><Total of={charged} /></span></>
          : shares.length === 1 ? `Todo en ${low.name}` : <>Donde más, {shares[0].name} con <span className="n">{eur(shares[0].v)}</span>. Donde menos, {low.name} con <span className="n">{eur(low.v)}</span></>}
          {lost.length > 0 && `. Falta el importe de ${lost.map(s => s.name).join(", ")}`}</p>
      </div>
      <div className="map" ref={box}>
        {tiles.map(({ s, k, x, y, w, h }) => {
          const v = s.year_cents / div, full = yearly(s)[0] / div, fits = face(s, w - 4, h - 4), big = fits === "t", look = fits === "corta" ? (h < 80 ? "t row" : "t sm") : fits;
          const style = { "--k": k.color, "--ki": k.ink, left: x + 2, top: y + 2, width: w - 4, height: h - 4, "--g": Math.max(22, Math.min(60, Math.min(w, h) * 0.26)) + "px", "--z": Math.max(15, Math.min(60, w * 0.15, h * 0.2)) + "px" } as CSSProperties;
          return (
            <button key={s.id} style={style} className={look} onClick={() => onOpen(s)} aria-label={`${s.name}, ${eur(full)} al ${period}${full === v ? "" : `, tu parte ${eur(v)}`}`}>
              <Glyph {...s} />
              <div><span>{s.name}</span><b><Price full={full} mine={v} d={full >= 10000 ? 0 : 2} /></b>
                {big && s.every_months > 1 && <em>{monthly ? `${both(s.eur_cents, s.mine_cents)} ${cadence(s.every_months)}` : s.next_on && `el ${dayNum(s.next_on)} de ${MES[ym(s.next_on) % 12]}`}</em>}</div>
            </button>
          );
        })}
      </div>
      <ul className="key" aria-label="Por sector">{shares.map(k => <li key={k.id}><i style={{ "--k": k.color } as CSSProperties} /><span>{k.name}</span><b className="n">{eur(k.v / div)}</b><small className="n">{Math.round((k.v / total) * 100)} %</small></li>)}</ul>
    </>
  );
}
