import { useState } from "react";
import { pendingOf, type Ev, type Overview, type Paid, type Sub } from "./api";
import { Ask, History } from "./Cobros";
import { Dialog, Glyph, Price } from "./bits";
import { cadence, cap, dayNum, days, eur, inkFor, longDate, MES, missing, sum, weekday, ym } from "./lib";

/** "today", "tomorrow", "in 12 days", "in 5 months". */
const until = (d: string, today: string) => { const n = days(today, d), m = Math.round(n / 30.4); return n <= 0 ? "hoy" : n === 1 ? "mañana" : n < 60 ? `en ${n} días` : m < 24 ? `en ${m} meses` : `en ${Math.round(m / 12)} años`; };

/** A subscription's card: what it costs, when it is due and what you have paid. Edit or delete it from here. */
export function Detail({ data, sub, onClose, onEdit, onActive, onDelete, onAnswer, onRemove, onPay }: {
  data: Overview; sub: Sub; onClose: () => void; onEdit: () => void; onActive: (active: boolean) => void; onDelete: (withCharges: boolean) => Promise<void>;
  onAnswer: (e: Ev, paid: boolean) => void; onRemove: (p: Paid) => void; onPay: () => void;
}) {
  const [sure, setSure] = useState(false), [error, setError] = useState(""), [busy, setBusy] = useState(false);
  const asked = pendingOf(data).find(e => e.subscription_id === sub.id);
  const priced = !missing(sub), shared = sub.share_bp < 10000, year = (sub.eur_cents * 12) / sub.every_months, counts = sub.active && priced && !sub.free;
  const total = sum(data.subscriptions.filter(s => s.active), s => s.year_cents), sector = data.sectors.find(k => k.id === sub.sector_id);
  const paid = data.paid.filter(p => p.subscription_id === sub.id).length, kept = paid > 0 || data.decisions.some(d => d.subscription_id === sub.id);
  // An announced price rise: the first expected charge that differs from today's price.
  const change = counts ? data.events.find(e => e.subscription_id === sub.id && e.status === "expected" && e.full_cents !== sub.eur_cents) : undefined;
  const day = sub.free ? sub.anchor : sub.active ? sub.next_on : null, price = <Price full={sub.eur_cents} mine={sub.mine_cents} />;
  const remove = async () => { setBusy(true); setError(""); try { await onDelete(kept); } catch (e) { setError((e as Error).message); setBusy(false); } };
  const cover = <p className="cost">{sub.free ? <><b>Gratis</b> por ahora</> : priced ? <><b className="n">{price}</b> <em className="n">{cadence(sub.every_months)}</em></> : <b>Falta el importe</b>}
    {sub.currency !== "EUR" && priced && !sub.free && <span className="n">Son {eur(sub.amount_cents).replace("€", sub.currency)}</span>}</p>;
  return (
    <Dialog title={sub.name} onClose={onClose} head={<Glyph {...sub} />} cover={{ color: sub.color, ink: inkFor(sub.color), body: cover }}>
      {asked && <Ask s={sub} e={asked} today={data.today} onAnswer={yes => onAnswer(asked, yes)} />}
      {day && <div className="when">
        <div className="tear" aria-hidden="true"><b>{dayNum(day)}</b>{MES[ym(day) % 12].slice(0, 3)}</div>
        <p><b>{sub.free ? "Se acaba" : "Se cobra"} {until(day, data.today)}</b><span>{cap(weekday(day))}, {longDate(day, data.today)}{sub.estimated && ", por confirmar"}</span>
          {sub.free && priced && <span className="n">Después, {price} {cadence(sub.every_months)}</span>}
          {change && <span className="n">{change.full_cents > sub.eur_cents ? "Sube" : "Baja"} a <Price full={change.full_cents} mine={change.cents} />{change.day !== day && ` el ${longDate(change.day, data.today)}`}</span>}</p>
      </div>}
      {!sub.active && <div className="when"><p><b>Ya no la pagas</b>{sub.ended_on && <span>Contó hasta el {longDate(sub.ended_on, data.today)}</span>}</p><button className="btn sml" onClick={() => onActive(true)}>Vuelvo a pagarla</button></div>}
      {counts && <dl className="figs">
        {sub.every_months > 1 && <div><dt>Sale al mes</dt><dd className="n"><Price full={shared ? year / 12 : sub.month_cents} mine={sub.month_cents} /></dd></div>}
        {sub.every_months !== 12 && <div><dt>Al año</dt><dd className="n"><Price full={shared ? year : sub.year_cents} mine={sub.year_cents} /></dd></div>}
        <div><dt>De tu gasto</dt><dd className="n">{sub.year_cents / total < 0.01 ? "< 1" : Math.round((sub.year_cents / total) * 100)} %</dd></div>
      </dl>}
      <History data={data} sub={sub} onRemove={onRemove} onPay={onPay} />
      <dl className="facts">
        <dt>Sector</dt><dd><i style={{ background: sector?.color }} />{sector?.name}</dd>
        {shared && <><dt>Tu parte</dt><dd className="n">{(sub.share_bp / 100).toLocaleString("es-ES")} %</dd></>}
        {sub.account && <><dt>Cuenta</dt><dd>{sub.account}</dd></>}
        {sub.note && <><dt>Nota</dt><dd>{sub.note}</dd></>}
      </dl>
      <div className="foot">
        {error && <p className="danger" role="alert">{error}</p>}
        {!sure ? <div className="act" key="act"><button className="btn danger" onClick={() => setSure(true)}>Borrar</button><button className="btn pri" onClick={onEdit}>Editar</button></div>
          : <div className="sure" key="sure" role="group" aria-labelledby="sure">
            <p id="sure"><b>¿Borrar {sub.name}?</b>{counts && <span>Si también la cancelas, te ahorras <span className="n">{eur(sub.year_cents)}</span> al año</span>}{!kept && <span>No se puede deshacer</span>}</p>
            {kept && sub.active && <button className="btn" disabled={busy} onClick={() => onActive(false)}>Dejar de contarla<small>Lo que ya pagaste se queda en Gastado</small></button>}
            {kept && <button className="btn danger" disabled={busy} onClick={remove}>Borrarla con sus cobros<small>{paid > 1 ? `Se pierden los ${paid} cobros` : "Se pierde su cobro"} y no se puede deshacer</small></button>}
            <div className="act"><button className="btn" autoFocus onClick={() => { setSure(false); setError(""); }}>Cancelar</button>{!kept && <button className="btn del" disabled={busy} onClick={remove}>Borrar</button>}</div>
          </div>}
      </div>
    </Dialog>
  );
}
