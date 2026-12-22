import { useState } from "react";
import { pendingOf, type Ev, type Overview, type Paid, type Sub } from "./api";
import { Ask, History } from "./Cobros";
import { Badge, Dialog } from "./bits";
import { cadence, eur, longDate, missing, soon } from "./lib";

export function Detail({ data, sub, out, onClose, onEdit, onToggle, onActive, onDelete, onAnswer, onRemove, onPay }: {
  data: Overview; sub: Sub; out: boolean; onClose: () => void; onEdit: () => void; onToggle: () => void; onActive: (active: boolean) => void; onDelete: () => void;
  onAnswer: (e: Ev, paid: boolean) => void; onRemove: (p: Paid) => void; onPay: () => void;
}) {
  const [sure, setSure] = useState(false);
  const asked = pendingOf(data).find(e => e.subscription_id === sub.id);
  const priced = !missing(sub), shared = sub.share_bp < 10000;
  // Una subida ya anunciada: el primer cobro previsto que no cuesta lo de ahora.
  const change = sub.active && !sub.free && priced ? data.events.find(e => e.subscription_id === sub.id && e.status === "expected" && e.cents !== sub.mine_cents) : undefined;
  return (
    <Dialog title={sub.name} onClose={onClose} head={<Badge s={sub} />}>
      {asked && <Ask s={sub} e={asked} today={data.today} onAnswer={yes => onAnswer(asked, yes)} />}
      {sub.note && <p className="note">{sub.note}</p>}
      <dl>
        <dt>{sub.free ? "Después" : "Precio"}</dt><dd className="n">{priced ? `${eur(sub.eur_cents)} ${cadence(sub.every_months)}` : sub.free ? "Sin poner" : "Falta el importe"}</dd>
        {sub.currency !== "EUR" && priced && <><dt>Precio original</dt><dd className="n">{eur(sub.amount_cents).replace("€", sub.currency)}</dd></>}
        {shared && priced && <><dt>Tu parte, {(sub.share_bp / 100).toLocaleString("es-ES")} %</dt><dd className="n">{eur(sub.mine_cents)}</dd></>}
        {sub.free && <><dt>Gratis hasta</dt><dd>{longDate(sub.anchor, data.today)}</dd></>}
        {priced && !sub.free && <>{sub.every_months > 1 && <><dt>Sale al mes</dt><dd className="n">{eur(sub.month_cents)}</dd></>}{sub.every_months !== 12 && <><dt>Al año</dt><dd className="n">{eur(sub.year_cents)}</dd></>}</>}
        {sub.active && !sub.free && sub.next_on && <><dt>Próximo cobro</dt><dd>{soon(sub.next_on, data.today).replace(/^el /, "")}{sub.estimated && ", por confirmar"}</dd></>}
        {change && <><dt>{change.cents > sub.mine_cents ? "Sube" : "Baja"} el {longDate(change.day, data.today)}</dt><dd className="n">{eur(change.cents)}</dd></>}
        <dt>Sector</dt><dd>{data.sectors.find(k => k.id === sub.sector_id)?.name}</dd>
        {sub.account && <><dt>Cuenta</dt><dd>{sub.account}</dd></>}
      </dl>
      <History data={data} sub={sub} onRemove={onRemove} />
      {sure ? (
        <div key="sure" className="act" role="alert"><p className="wide">¿Borrar {sub.name}? No se puede deshacer</p><button className="btn" autoFocus onClick={() => setSure(false)}>No, dejarla</button><button className="btn del" onClick={onDelete}>Borrar</button></div>
      ) : (
        <div className="act">
          {sub.active ? <button className="btn" onClick={onToggle}>{out ? "Volver a contarla" : "¿Y si la quito?"}</button> : <button className="btn" onClick={() => onActive(true)}>Recuperar</button>}
          <button className="btn pri" onClick={onEdit}>Editar</button>
          <button className="btn wide" onClick={onPay}>Apuntar un cobro</button>
          <div className="wide quiet">{sub.active && <button onClick={() => onActive(false)}>Dar de baja</button>}<button onClick={() => setSure(true)}>Borrar</button></div>
        </div>
      )}
    </Dialog>
  );
}
