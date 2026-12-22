import { useState, type CSSProperties } from "react";
import { pendingOf, type Ev, type Overview, type Sub } from "./api";
import { Ask } from "./Cobros";
import { Badge, Line } from "./bits";
import { cap, eur, MES, sum, ym } from "./lib";

/** What has already left the account, on a single sheet: one row per subscription, one column per month. Expected charges do not count until confirmed. */
export function Gastado({ data, onOpen, onAnswer }: { data: Overview; onOpen: (s: Sub) => void; onAnswer: (s: Sub, e: Ev, paid: boolean) => void }) {
  const now = +data.today.slice(0, 4), of = (d: string) => +d.slice(0, 4);
  const [year, setYear] = useState(now), [month, setMonth] = useState<number | null>(null), [sector, setSector] = useState(""), [turn, setTurn] = useState(0);
  const first = Math.min(now, ...data.paid.map(p => of(p.day)));
  const paid = data.paid.filter(p => of(p.day) === year), total = sum(paid, p => p.cents);
  const pending = pendingOf(data), waiting = pending.filter(e => of(e.day) === year);
  const ask = pending[turn % (pending.length || 1)], asked = ask && data.subscriptions.find(s => s.id === ask.subscription_id);

  // A year in progress is compared with the previous one up to the same day, and only if that one is recorded from January.
  const before = (data.paid[0]?.day ?? "") <= `${year - 1}-01-31` ? data.paid.filter(p => of(p.day) === year - 1) : [], until = year === now ? data.today.slice(5) : "12-31";
  const diff = total - sum(before.filter(p => p.day.slice(5) <= until), p => p.cents);

  const kind = new Map(data.sectors.map(k => [k.id, k]));
  const rows = data.subscriptions.map(s => {
    const mine = paid.filter(p => p.subscription_id === s.id), due = waiting.filter(e => e.subscription_id === s.id);
    const cells = Array.from({ length: 12 }, (_, i) => { const m = year * 12 + i, w = due.filter(e => ym(e.day) === m); return { m, v: sum(mine.filter(p => ym(p.day) === m), p => p.cents), w: sum(w, e => e.cents), wait: w.length > 0, asked: w.includes(ask) }; });
    return { s, k: kind.get(s.sector_id)!, cells, year: sum(mine, p => p.cents), v: sum(cells.filter(c => month === null || c.m === month), c => c.v), w: sum(cells.filter(c => month === null || c.m === month), c => c.w), due: sum(due, e => e.cents), blank: cells.some(c => c.wait && !c.w && (month === null || c.m === month)), some: mine.length + due.length > 0 };
  }).filter(r => r.some).sort((a, b) => b.year - a.year || b.due - a.due);
  const seen = rows.filter(r => !sector || r.k.id === sector), scope = sum(seen, r => r.v), whole = sum(rows, r => r.v);
  const groups = data.sectors.map(k => ({ ...k, v: sum(rows.filter(r => r.k.id === k.id), r => r.v), has: rows.some(r => r.k.id === k.id && r.year > 0) })).filter(k => k.has).sort((a, b) => b.v - a.v);
  const months = Array.from({ length: 12 }, (_, i) => ({ m: year * 12 + i, v: sum(seen, r => r.cells[i].v), w: sum(seen, r => r.cells[i].w) }));
  const top = Math.max(...rows[0]?.cells.map((_, i) => sum(rows, r => r.cells[i].v + r.cells[i].w)) ?? [], 1);
  const share = (v: number) => `${Math.round((v / (whole || 1)) * 100)} %`;
  const tall = (v: number) => ({ "--h": Math.max(2, (v / top) * 100) + "%" });
  const go = (y: number) => { setYear(y); setMonth(null); setSector(""); };
  const picked = [sector && kind.get(sector)!.name, month !== null && MES[month % 12]].filter(Boolean).join(" en ");

  return (
    <section className="led" aria-label="Gastado">
      {ask && asked && <div className="due"><h2>¿Te lo han cobrado?</h2><Ask s={asked} e={ask} today={data.today} onOpen={() => onOpen(asked)} onAnswer={yes => onAnswer(asked, ask, yes)} />
        {pending.length > 1 && <button className="skip" aria-label="Preguntar por el siguiente" onClick={() => setTurn((turn + 1) % pending.length)}><span className="n">{(turn % pending.length) + 1} de {pending.length}</span><Line d="M9 5l7 7-7 7" /></button>}</div>}
      <div className="cols head">
        <div className="sum">
          <h1><span className="n">{eur(total)}</span> en {year}</h1>
          {first < now && <div className="yrs"><button className="nav" aria-label="Año anterior" disabled={year <= first} onClick={() => go(year - 1)}><Line d="M15 5l-7 7 7 7" /></button><button className="nav" aria-label="Año siguiente" disabled={year >= now} onClick={() => go(year + 1)}><Line d="M9 5l7 7-7 7" /></button></div>}
          <p aria-live="polite">{picked ? <><b>{cap(picked)}, <span className="n">{eur(scope)}</span></b> <button className="link" onClick={() => { setMonth(null); setSector(""); }}>Ver todo</button></>
            : !paid.length ? "Aquí se suma cada cobro que confirmes" : before.length > 0 ? <>{diff === 0 ? "Lo mismo" : <><span className="n">{eur(Math.abs(diff))}</span> {diff > 0 ? "más" : "menos"}</>} que en {year - 1}{year === now && " a estas alturas"}</> : "Solo tu parte de cada cobro"}</p>
        </div>
        {rows.length > 0 && <div className="mon">{months.map(({ m, v, w }, i) => <button key={m} aria-pressed={m === month} disabled={!v && !w} aria-label={`${cap(MES[i])}, ${eur(v)}${w ? `, y ${eur(w)} sin confirmar` : ""}`} onClick={() => setMonth(m === month ? null : m)}>
          <span className="pile">{seen.map(r => r.cells[i].v > 0 && <i key={r.s.id} style={{ "--k": r.k.color, ...tall(r.cells[i].v) } as CSSProperties} />)}{w > 0 && <i className="hold" style={tall(w) as CSSProperties} />}<em className="n">{v ? eur(v, 0) : ""}</em></span>{MES[i].slice(0, 3)}</button>)}</div>}
      </div>
      <ul>{rows.map(({ s, k, cells, v, w, blank }) => <li key={s.id} className={sector && k.id !== sector ? "faint" : ""}><button className="cols" aria-label={`${s.name}, ${!v && w ? `${eur(w)} sin confirmar` : !v && blank ? "falta el importe" : `${eur(v)}, ${share(v)}`}`} onClick={() => onOpen(s)}>
        <span className="who"><Badge s={s} /><span>{s.name}<small>{k.name}</small></span></span>
        <span className="mon">{cells.map(c => <i key={c.m} className={`${c.v ? "paid" : c.wait ? "hold" : c.m > ym(data.today) ? "" : "no"}${c.asked ? " asked" : ""}${month !== null && c.m !== month ? " faint" : ""}`} style={{ "--k": k.color, "--ki": k.ink } as CSSProperties}><span>{c.v || c.w ? eur(c.v || c.w).slice(0, -2) : c.wait ? "?" : ""}</span></i>)}</span>
        <span className="tot">{!v && w ? <><b className="n off-sum">{eur(w)}</b><small>Sin confirmar</small></> : !v && blank ? <b className="off-sum">Falta el importe</b> : <><b className="n">{eur(v)}</b><small className="n">{share(v)}</small></>}</span></button></li>)}</ul>
      {rows.length > 0 && <div className="by">
        {whole > 0 && <div className="strip" aria-hidden="true">{groups.filter(k => k.v > 0).map(k => <i key={k.id} className={sector && k.id !== sector ? "faint" : ""} style={{ "--k": k.color, flexGrow: k.v } as CSSProperties} />)}</div>}
        <div className="keys">{groups.map(k => <button key={k.id} aria-pressed={k.id === sector} onClick={() => setSector(k.id === sector ? "" : k.id)}><i style={{ "--k": k.color } as CSSProperties} /><span>{k.name}</span><b className="n">{eur(k.v)}</b><small className="n">{share(k.v)}</small></button>)}
          {waiting.length > 0 && <p><i className="hold" /><span>Sin confirmar, no suma</span><b className="n">{eur(sum(waiting, e => e.cents))}</b></p>}</div>
      </div>}
    </section>
  );
}
