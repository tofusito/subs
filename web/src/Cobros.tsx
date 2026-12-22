import { useState, type CSSProperties } from "react";
import type { Ev, Overview, Paid, Sub } from "./api";
import { Badge, Cross, Dialog, Price, Total } from "./bits";
import { asText, cents, dayNum, eur, inkFor, longDate, MES, missing, ym } from "./lib";

/** The question about an expected charge whose day has come. */
export function Ask({ s, e, today, onOpen, onAnswer }: { s: Sub; e: Ev; today: string; onOpen?: () => void; onAnswer: (paid: boolean) => void }) {
  const when = e.day === today ? "hoy" : `el ${longDate(e.day, today)}`, text = <><small>{when[0].toUpperCase() + when.slice(1)}{e.cents > 0 ? <>, <span className="n"><Price full={e.full_cents} mine={e.cents} /></span></> : ", sin importe"}</small></>;
  return (
    <div className="ask">
      {onOpen ? <button onClick={onOpen}><Badge s={s} /><span>{s.name}{text}</span></button> : <span>¿Te lo han cobrado?{text}</span>}
      <button className="btn sml" aria-label={`No, ${s.name} no se cobró ${when}`} onClick={() => onAnswer(false)}>No</button>
      <button className="btn sml pri" aria-label={`Sí, ${s.name} se cobró ${when}`} onClick={() => onAnswer(true)}>Sí</button>
    </div>
  );
}

/** A subscription's charges: the surrounding months with their day, what you have paid and the list. */
export function History({ data, sub, onRemove, onPay }: { data: Overview; sub: Sub; onRemove: (p: Paid) => void; onPay: () => void }) {
  const [all, setAll] = useState(false);
  const paid = data.paid.filter(p => p.subscription_id === sub.id), now = ym(data.today);
  const events = data.events.filter(e => e.subscription_id === sub.id && e.status !== "skipped");
  const months = Array.from({ length: 12 }, (_, i) => { const m = now - 8 + i, own = events.filter(e => ym(e.day) === m); return { m, e: own.find(e => e.status === "charged" || e.status === "review") ?? own[0] }; });
  const list = paid.map((p, i) => ({ p, up: i ? p.full_cents - paid[i - 1].full_cents : 0 })).reverse();
  return (
    <section className="hist">
      <div className="bar"><h3>Cobros</h3><button className="link" onClick={onPay}>Apuntar uno</button></div>
      <div className="mon" aria-hidden="true">{months.map(({ m, e }) => <span key={m} className={m === now ? "cur" : ""}>
        <i className={!e ? "no" : e.status === "charged" || e.status === "review" ? "paid" : e.day <= data.today ? "hold" : "next"} style={{ "--k": sub.color, "--ki": inkFor(sub.color) } as CSSProperties}>{e && dayNum(e.day)}</i>{MES[m % 12].slice(0, 3)}</span>)}</div>
      <p>{paid.length ? <>Llevas pagados <b className="n"><Total of={paid} /></b> desde {MES[ym(paid[0].day) % 12]}{paid[0].day.slice(0, 4) !== data.today.slice(0, 4) && ` de ${paid[0].day.slice(0, 4)}`}</> : "Aún no has confirmado ninguno"}</p>
      {paid.length > 0 && <button className="link" aria-expanded={all} onClick={() => setAll(!all)}>{all ? "Ocultar la lista" : paid.length === 1 ? "Ver el cobro" : `Ver los ${paid.length} cobros`}</button>}
      {all && <ul>{list.map(({ p, up }) => <li key={p.day + p.full_cents}><span>{longDate(p.day, data.today)}{up !== 0 && <small>{up > 0 ? "Subió" : "Bajó"} <span className="n">{eur(Math.abs(up))}</span></small>}</span>
        <span className="n"><b><Price full={p.full_cents} mine={p.cents} /></b></span>
        {p.by_hand && <button className="x" aria-label={`Quitar el cobro del ${longDate(p.day, data.today)}`} onClick={() => onRemove(p)}><Cross /></button>}</li>)}</ul>}
    </section>
  );
}

/** Record a charge with another day or amount. */
export function Pay({ data, sub, day, onClose, onSave }: { data: Overview; sub: Sub; day: string; onClose: () => void; onSave: (day: string, eurCents: number) => Promise<void> }) {
  const [on, setOn] = useState(day), [amount, setAmount] = useState(missing(sub) ? "" : asText(sub.eur_cents));
  const [error, setError] = useState(""), [busy, setBusy] = useState(false);
  const save = async () => {
    const c = cents(amount);
    if (!c) return setError("Escribe el importe, como 12,99");
    if (!on || on > data.today) return setError("Elige un día que ya haya pasado");
    setBusy(true); setError("");
    try { await onSave(on, c); } catch (e) { setError((e as Error).message); setBusy(false); }
  };
  return (
    <Dialog title={`Cobro de ${sub.name}`} onClose={onClose} head={<Badge s={sub} />}>
      <form noValidate onSubmit={e => { e.preventDefault(); save(); }}>
        <label>Día<input type="date" value={on} max={data.today} onChange={e => setOn(e.target.value)} /></label>
        <label>Importe en euros<input inputMode="decimal" autoComplete="off" value={amount} onChange={e => setAmount(e.target.value)} /></label>
        {sub.share_bp < 10000 && <p className="wide mut">Pon el cobro entero. A ti te cuenta el {(sub.share_bp / 100).toLocaleString("es-ES")} %</p>}
        <div className="foot wide">{error && <p className="danger" role="alert">{error}</p>}<div className="act"><button type="button" className="btn" onClick={onClose}>Cancelar</button><button className="btn pri" disabled={busy}>Guardar</button></div></div>
      </form>
    </Dialog>
  );
}
