import { useEffect, useRef, type CSSProperties, type KeyboardEvent } from "react";
import type { Ev, Overview, Sub } from "./api";
import { Badge, Line, Price, Total } from "./bits";
import { addDays, both, cadence, cap, dayNum, eur, firstColumn, iso, isRed, lastDay, MES, missing, soon, sum, weekday, ym } from "./lib";

const STATUS: Record<Ev["status"], string> = { charged: "Cobrado", review: "Cobrado, por decidir", passed: "Sin confirmar", skipped: "No se cobró", expected: "Previsto" };
const STEP: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 };

export function Almanaque({ data, on, day, onDay, onOpen }: { data: Overview; on: Sub[]; day: string; onDay: (d: string) => void; onOpen: (s: Sub) => void }) {
  const month = ym(day), today = ym(data.today), min = ym(data.from), max = ym(data.to);
  const subs = new Map(on.map(s => [s.id, s]));
  const events = data.events.filter(e => subs.has(e.subscription_id));
  const inMonth = (m: number) => events.filter(e => ym(e.day) === m);
  const list = inMonth(month), count = list.filter(e => e.status !== "skipped").length, picked = list.filter(e => e.day === day);
  const next = picked.length || day < data.today ? undefined : events.find(e => e.status === "expected" && e.day > day);
  const first = (m: number) => onDay(m === today ? data.today : inMonth(m)[0]?.day ?? iso(m, 1));
  const start = today + 12 * Math.floor((month - today) / 12), bars = Array.from({ length: 12 }, (_, i) => start + i);
  const totals = bars.map(m => sum(inMonth(m), e => e.cents)), top = Math.max(...totals, 1);
  const leaf = useRef<HTMLDivElement>(null), grid = useRef<HTMLDivElement>(null), shown = useRef(day), keyed = useRef(false);
  useEffect(() => {
    if (shown.current === day) return;
    shown.current = day;
    if (keyed.current) { keyed.current = false; grid.current?.querySelector<HTMLElement>("[aria-pressed=true]")?.focus(); return; }
    if (innerWidth <= 860) leaf.current?.scrollIntoView({ block: "nearest", behavior: matchMedia("(prefers-reduced-motion:reduce)").matches ? "auto" : "smooth" });
  }, [day]);
  const move = (e: KeyboardEvent) => {
    if (!STEP[e.key]) return;
    e.preventDefault();
    const to = addDays(day, STEP[e.key], data.from, data.to);
    if (to !== day) { keyed.current = true; onDay(to); }
  };
  const price = (e: Ev) => (e.status === "skipped" ? "" : missing(subs.get(e.subscription_id)!) && e.cents === 0 ? "Sin importe" : both(e.full_cents, e.cents));
  const row = (e: Ev, lead?: boolean) => { const s = subs.get(e.subscription_id)!; return (
    <button onClick={() => onOpen(s)}>{lead && <span className={isRed(e.day) ? "num red" : "num"}>{dayNum(e.day)}</span>}<Badge s={s} unsure={s.estimated && e.status === "expected"} /><span>{s.name}<small>{s.trial && e.day === s.anchor && e.status === "expected" ? "Se acaba la prueba" : s.estimated && e.status === "expected" ? "Por confirmar" : STATUS[e.status]}{s.every_months > 1 && `, ${cadence(s.every_months)}`}</small></span><b className="n">{e.cents > 0 ? <Price full={e.full_cents} mine={e.cents} /> : price(e)}</b></button>); };
  return (
    <div className="alm">
      <section>
        <div className="ch">
          <div><h1>{cap(MES[month % 12])} {Math.floor(month / 12)}</h1><p>{count ? <>Se cobran <b className="n"><Total of={list} /></b> en {count} {count === 1 ? "cobro" : "cobros"}</> : "Sin cobros"}</p></div>
          <div>{day !== data.today && <button className="btn sml" onClick={() => onDay(data.today)}>Hoy</button>}<button className="nav" aria-label="Mes anterior" disabled={month <= min} onClick={() => first(month - 1)}><Line d="M15 5l-7 7 7 7" /></button><button className="nav" aria-label="Mes siguiente" disabled={month >= max} onClick={() => first(month + 1)}><Line d="M9 5l7 7-7 7" /></button></div>
        </div>
        <div className="gr" ref={grid} onKeyDown={move}>
          {["lun", "mar", "mié", "jue", "vie", "sáb", "dom"].map(d => <div key={d} className={d === "dom" ? "wd red" : "wd"}>{d}</div>)}
          {Array.from({ length: firstColumn(month) }, (_, i) => <div key={"a" + i} className="e" />)}
          {Array.from({ length: lastDay(month) }, (_, i) => { const d = iso(month, i + 1), hits = list.filter(e => e.day === d); return (
            <button key={d} tabIndex={d === day ? 0 : -1} aria-pressed={d === day} aria-label={`${i + 1} de ${MES[month % 12]}${hits.map(e => `, ${subs.get(e.subscription_id)!.name} ${price(e)}`).join("")}`} onClick={() => onDay(d)}>
              <span className={`num${isRed(d) ? " red" : ""}${d === data.today ? " now" : ""}`}>{i + 1}</span>
              {hits.length > 0 && <span className="c">{hits.slice(0, 3).map((e, n) => { const s = subs.get(e.subscription_id)!; return <Badge key={n} s={s} unsure={s.estimated && e.status === "expected"} />; })}{sum(hits, e => e.cents) > 0 && <b className="n"><Total of={hits} d={sum(hits, e => e.full_cents) >= 10000 ? 0 : 2} /></b>}</span>}
            </button>); })}
          {Array.from({ length: (7 - ((firstColumn(month) + lastDay(month)) % 7)) % 7 }, (_, i) => <div key={"z" + i} className="e" />)}
        </div>
      </section>
      <aside>
        <div className="leaf flip" key={day} ref={leaf} aria-live="polite">
          <div className="date"><p>{cap(MES[month % 12])}</p><p className={isRed(day) ? "d red" : "d"}>{dayNum(day)}</p><p>{weekday(day)}</p></div>
          <ul className="rows">{picked.map((e, i) => <li key={i}>{row(e)}</li>)}
            {!picked.length && <li className="none">Sin cobros este día{next && <button onClick={() => onDay(next.day)}>Próximo, {subs.get(next.subscription_id)!.name} {soon(next.day, data.today)}</button>}</li>}</ul>
        </div>
        {list.length > 0 && <><h2>Todo {MES[month % 12]}</h2><ul className="rows all">{list.map((e, i) => <li key={i} className={e.day < data.today ? "past" : ""}>{row(e, true)}</li>)}</ul></>}
      </aside>
      <section className="year">
        <h2>De {MES[start % 12]} de {Math.floor(start / 12)} a {MES[(start + 11) % 12]} de {Math.floor((start + 11) / 12)} <span className="n">{eur(sum(totals, t => t))}</span></h2>
        <div className="yr">{bars.map((m, i) => <button key={m} aria-pressed={m === month} aria-label={`${MES[m % 12]} ${Math.floor(m / 12)}, ${eur(totals[i])}`} onClick={() => first(m)}><span className="n">{eur(totals[i], 0)}</span><i style={{ "--h": 4 + (totals[i] / top) * 84 + "px" } as CSSProperties} />{MES[m % 12].slice(0, 3)}</button>)}</div>
      </section>
    </div>
  );
}
