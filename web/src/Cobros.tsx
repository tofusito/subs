import { useState } from "react";
import type { Ev, Overview, Paid, Sub } from "./api";
import { Badge, Cross, Dialog } from "./bits";
import { asText, cents, eur, longDate, MES, missing, sum, ym } from "./lib";

/** La pregunta de un cobro previsto que ya ha llegado. */
export function Ask({ s, e, today, onOpen, onAnswer }: { s: Sub; e: Ev; today: string; onOpen?: () => void; onAnswer: (paid: boolean) => void }) {
  const when = e.day === today ? "hoy" : `el ${longDate(e.day, today)}`, text = <><small>{when[0].toUpperCase() + when.slice(1)}{e.cents > 0 ? <>, <span className="n">{eur(e.cents)}</span></> : ", sin importe"}</small></>;
  return (
    <div className="ask">
      {onOpen ? <button onClick={onOpen}><Badge s={s} /><span>{s.name}{text}</span></button> : <span>¿Te lo han cobrado?{text}</span>}
      <button className="btn sml" aria-label={`No, ${s.name} no se cobró ${when}`} onClick={() => onAnswer(false)}>No</button>
      <button className="btn sml pri" aria-label={`Sí, ${s.name} se cobró ${when}`} onClick={() => onAnswer(true)}>Sí</button>
    </div>
  );
}

/** Lo que llevas pagado de una suscripción, cobro a cobro. */
export function History({ data, sub, onRemove }: { data: Overview; sub: Sub; onRemove: (p: Paid) => void }) {
  const [all, setAll] = useState(false);
  const paid = data.paid.filter(p => p.subscription_id === sub.id);
  if (!paid.length) return null;
  const from = paid[0].day, list = paid.map((p, i) => ({ p, up: i ? p.full_cents - paid[i - 1].full_cents : 0 })).reverse();
  return (
    <section className="hist">
      <p>Llevas pagados <b className="n">{eur(sum(paid, p => p.cents))}</b> desde {MES[ym(from) % 12]}{from.slice(0, 4) !== data.today.slice(0, 4) && ` de ${from.slice(0, 4)}`}</p>
      <ul>{(all ? list : list.slice(0, 3)).map(({ p, up }) => <li key={p.day + p.full_cents}><span>{longDate(p.day, data.today)}{up !== 0 && <small>{up > 0 ? "Subió" : "Bajó"} <span className="n">{eur(Math.abs(up))}</span></small>}</span>
        <span className="n"><b>{eur(p.cents)}</b>{p.cents !== p.full_cents && <small>de {eur(p.full_cents)}</small>}</span>
        {p.by_hand && <button className="x" aria-label={`Quitar el cobro del ${longDate(p.day, data.today)}`} onClick={() => onRemove(p)}><Cross /></button>}</li>)}</ul>
      {!all && list.length > 3 && <button className="link" onClick={() => setAll(true)}>Ver los {list.length} cobros</button>}
    </section>
  );
}

/** Apuntar un cobro con otro día u otro importe. */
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
